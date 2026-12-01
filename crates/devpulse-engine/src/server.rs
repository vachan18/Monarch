//! Local HTTP API.
//!
//! | Route            | Auth | Purpose                                          |
//! | ---------------- | ---- | ------------------------------------------------ |
//! | `GET /v1/health` | no   | Liveness and schema version for adapters         |
//! | `POST /v1/events`| yes  | Submit one normalized `AgentEvent` (JSON)        |
//! | `GET /v1/ws`     | yes  | WebSocket stream of engine updates (see `ws.rs`) |
//!
//! Every request must carry a `Host` header naming the loopback address the service is bound
//! to. This blocks DNS-rebinding attacks, where a web page reaches `127.0.0.1` through a
//! hostname it controls.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use devpulse_events::{AgentEvent, SCHEMA_VERSION};
use devpulse_storage::Database;
use http_body_util::{BodyExt, LengthLimitError, Limited};
use serde::Serialize;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use crate::auth::{AuthToken, bearer_token};
use crate::processor::{EngineHandle, SubmitError, SubmitOutcome};
use crate::ws;

pub(crate) struct ServerState {
    pub handle: EngineHandle,
    pub db: Database,
    pub token: AuthToken,
    pub port: u16,
    pub max_body_bytes: usize,
    pub ws_slots: Arc<Semaphore>,
    pub ws: ws::WsLimits,
    pub shutdown: CancellationToken,
}

pub(crate) type SharedState = Arc<ServerState>;

pub(crate) fn router(state: SharedState) -> Router {
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/events", post(ingest))
        .route("/v1/ws", get(ws::upgrade))
        .fallback(not_found)
        .layer(middleware::from_fn_with_state(
            Arc::clone(&state),
            require_loopback_host,
        ))
        .with_state(state)
}

/// An error response: `{"error": {"code": "...", "message": "..."}}`.
#[derive(Debug)]
pub(crate) struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl ApiError {
    pub(crate) fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    pub(crate) fn unauthorized() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "a valid bearer token is required",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        #[derive(Serialize)]
        struct Body<'a> {
            error: Detail<'a>,
        }
        #[derive(Serialize)]
        struct Detail<'a> {
            code: &'a str,
            message: &'a str,
        }
        let mut response = json_response(
            self.status,
            &Body {
                error: Detail {
                    code: self.code,
                    message: &self.message,
                },
            },
        );
        let headers = response.headers_mut();
        if self.status == StatusCode::UNAUTHORIZED {
            headers.insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        if self.status == StatusCode::SERVICE_UNAVAILABLE {
            headers.insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
        }
        response
    }
}

fn json_response(status: StatusCode, body: &impl Serialize) -> Response {
    match serde_json::to_vec(body) {
        Ok(bytes) => (
            status,
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            )],
            bytes,
        )
            .into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Whether the request carries `Authorization: Bearer <token>` with the service token.
pub(crate) fn has_valid_bearer(state: &ServerState, headers: &HeaderMap) -> bool {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(bearer_token)
        .is_some_and(|token| state.token.verify(token))
}

async fn require_loopback_host(
    State(state): State<SharedState>,
    request: Request,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    let allowed = host.is_some_and(|host| {
        let Some((name, port)) = host.rsplit_once(':') else {
            return false;
        };
        port.parse::<u16>().ok() == Some(state.port)
            && (name == "127.0.0.1" || name.eq_ignore_ascii_case("localhost"))
    });
    if allowed {
        next.run(request).await
    } else {
        tracing::warn!("rejected a request with an unexpected Host header");
        ApiError::new(
            StatusCode::FORBIDDEN,
            "forbidden_host",
            "requests must address the loopback interface",
        )
        .into_response()
    }
}

async fn health() -> Response {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Health {
        status: &'static str,
        schema_version: u16,
    }
    json_response(
        StatusCode::OK,
        &Health {
            status: "ok",
            schema_version: SCHEMA_VERSION,
        },
    )
}

async fn not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such endpoint")
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum IngestResponse {
    Accepted { seq: i64 },
    Duplicate,
}

async fn ingest(State(state): State<SharedState>, headers: HeaderMap, body: Body) -> Response {
    match ingest_inner(&state, &headers, body).await {
        Ok(SubmitOutcome::Accepted { seq }) => {
            json_response(StatusCode::ACCEPTED, &IngestResponse::Accepted { seq })
        }
        Ok(SubmitOutcome::Duplicate) => json_response(StatusCode::OK, &IngestResponse::Duplicate),
        Err(error) => {
            tracing::warn!(
                status = error.status.as_u16(),
                code = error.code,
                "event submission rejected"
            );
            error.into_response()
        }
    }
}

async fn ingest_inner(
    state: &ServerState,
    headers: &HeaderMap,
    body: Body,
) -> Result<SubmitOutcome, ApiError> {
    // Authenticate before reading the body, so unauthenticated clients cannot make the
    // service buffer or parse anything.
    if !has_valid_bearer(state, headers) {
        return Err(ApiError::unauthorized());
    }
    if !is_json(headers) {
        return Err(ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_media_type",
            "the body must be application/json",
        ));
    }
    let too_large = || {
        ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "payload_too_large",
            format!("the body must not exceed {} bytes", state.max_body_bytes),
        )
    };
    let declared_length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if declared_length.is_some_and(|len| len > state.max_body_bytes as u64) {
        return Err(too_large());
    }
    let bytes = match Limited::new(body, state.max_body_bytes).collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(error) if error.is::<LengthLimitError>() => return Err(too_large()),
        Err(_) => {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                "unreadable_body",
                "the request body could not be read",
            ));
        }
    };
    let event: AgentEvent = serde_json::from_slice(&bytes).map_err(|error| {
        let code = if error.is_data() {
            "invalid_event"
        } else {
            "invalid_json"
        };
        ApiError::new(StatusCode::BAD_REQUEST, code, error.to_string())
    })?;

    state
        .handle
        .submit(event)
        .await
        .map_err(|error| match error {
            SubmitError::Invalid(reason) => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation_failed",
                reason.to_string(),
            ),
            SubmitError::QueueFull | SubmitError::Timeout | SubmitError::ShuttingDown => {
                ApiError::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                    error.to_string(),
                )
            }
            SubmitError::Storage => ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "storage_error",
                error.to_string(),
            ),
        })
}

fn is_json(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"))
}
