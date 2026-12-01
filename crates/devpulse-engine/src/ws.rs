//! WebSocket stream of engine updates for the desktop UI.
//!
//! **Connecting.** `GET /v1/ws?since=<seq>`. Browsers cannot set an `Authorization` header on
//! a WebSocket, so the token may instead be offered as a subprotocol: a client offers
//! `devpulse.v1` and `devpulse.token.<token>`, and the server selects `devpulse.v1`.
//! Non-browser clients may send `Authorization: Bearer <token>`. The token is never put in the
//! URL, where it could end up in logs or history.
//!
//! **Messages** (server → client, JSON text frames):
//!
//! 1. One `snapshot` right after connecting: current sessions and projects, plus events.
//!    If `since` was given and every event after it is still available, `events` holds exactly
//!    those and `reset` is `false` (append them). Otherwise `events` holds the most recent
//!    events and `reset` is `true` (replace the local history).
//! 2. Then live `event` and `session_updated` messages (see [`EngineUpdate`]).
//!
//! A client that reconnects passes the highest `seq` it has seen as `since` and misses
//! nothing. A client that falls too far behind the live stream gets a fresh `snapshot` with
//! the events it missed, the same way. Messages from clients are ignored.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use devpulse_events::SCHEMA_VERSION;
use devpulse_storage::{ProjectRecord, SessionRecord, StorageError, StoredEvent};
use serde::{Deserialize, Serialize};
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::broadcast::error::RecvError;

use crate::server::{ApiError, ServerState, SharedState, has_valid_bearer};

/// Subprotocol the server speaks; clients must offer it.
pub const PROTOCOL: &str = "devpulse.v1";
/// Prefix of the subprotocol that carries the token.
pub const TOKEN_PROTOCOL_PREFIX: &str = "devpulse.token.";

/// A send that takes longer than this means the client stopped reading; it is disconnected.
const SEND_TIMEOUT: Duration = Duration::from_secs(5);
/// WebSocket close code 1001: the server is going away.
const CLOSE_GOING_AWAY: u16 = 1001;
/// WebSocket close code 1011: the server hit an unexpected condition.
const CLOSE_INTERNAL_ERROR: u16 = 1011;

#[derive(Debug, Clone, Copy)]
pub(crate) struct WsLimits {
    pub replay_limit: u32,
    pub snapshot_limit: u32,
    pub max_message_bytes: usize,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ConnectParams {
    since: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename = "snapshot", rename_all = "camelCase")]
struct Snapshot {
    schema_version: u16,
    reset: bool,
    events: Vec<StoredEvent>,
    sessions: Vec<SessionRecord>,
    projects: Vec<ProjectRecord>,
}

pub(crate) async fn upgrade(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Query(params): Query<ConnectParams>,
    upgrade: WebSocketUpgrade,
) -> Response {
    if !has_valid_bearer(&state, &headers) && !has_valid_token_protocol(&state, &headers) {
        tracing::warn!("rejected a WebSocket connection without a valid token");
        return ApiError::unauthorized().into_response();
    }
    let Ok(permit) = Arc::clone(&state.ws_slots).try_acquire_owned() else {
        tracing::warn!("rejected a WebSocket connection: client limit reached");
        return ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "too_many_clients",
            "too many WebSocket clients are connected",
        )
        .into_response();
    };
    upgrade
        .protocols([PROTOCOL])
        .max_message_size(state.ws.max_message_bytes)
        .max_frame_size(state.ws.max_message_bytes)
        .on_upgrade(move |socket| serve(socket, state, params.since, permit))
}

fn has_valid_token_protocol(state: &ServerState, headers: &HeaderMap) -> bool {
    headers
        .get_all(header::SEC_WEBSOCKET_PROTOCOL)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|protocol| protocol.trim().strip_prefix(TOKEN_PROTOCOL_PREFIX))
        .any(|token| state.token.verify(token))
}

async fn serve(
    mut socket: WebSocket,
    state: SharedState,
    since: Option<i64>,
    _permit: OwnedSemaphorePermit,
) {
    tracing::debug!(since, "WebSocket client connected");
    // Subscribe before reading the snapshot so no update falls between the two.
    let mut updates = state.handle.bus().subscribe();
    let mut last_seq = match sync(&mut socket, &state, since).await {
        Ok(seq) => seq,
        Err(()) => return,
    };

    loop {
        tokio::select! {
            () = state.shutdown.cancelled() => {
                close(&mut socket, CLOSE_GOING_AWAY, "DevPulse is shutting down").await;
                break;
            }
            incoming = socket.recv() => match incoming {
                // Pings are answered by the WebSocket implementation; other client messages
                // carry no meaning in this protocol.
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            update = updates.recv() => match update {
                Ok(update) => {
                    if let Some(seq) = update.seq() {
                        // Already part of the snapshot this client received.
                        if seq <= last_seq {
                            continue;
                        }
                        last_seq = seq;
                    }
                    if send_json(&mut socket, update.as_ref()).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Lagged(missed)) => {
                    tracing::warn!(missed, "WebSocket client fell behind; resynchronizing");
                    match sync(&mut socket, &state, Some(last_seq)).await {
                        Ok(seq) => last_seq = seq,
                        Err(()) => break,
                    }
                }
                Err(RecvError::Closed) => break,
            },
        }
    }
    tracing::debug!("WebSocket client disconnected");
}

/// Sends a snapshot for a client that has seen events up to `since`. Returns the highest
/// event `seq` the client now has.
async fn sync(socket: &mut WebSocket, state: &ServerState, since: Option<i64>) -> Result<i64, ()> {
    let (snapshot, last_seq) = match build_snapshot(state, since).await {
        Ok(result) => result,
        Err(error) => {
            tracing::error!(%error, "could not build a WebSocket snapshot");
            close(socket, CLOSE_INTERNAL_ERROR, "could not load data").await;
            return Err(());
        }
    };
    send_json(socket, &snapshot).await?;
    Ok(last_seq)
}

async fn build_snapshot(
    state: &ServerState,
    since: Option<i64>,
) -> Result<(Snapshot, i64), StorageError> {
    let db = &state.db;
    let limit = state.ws.replay_limit;
    let latest = db.latest_event_seq().await?;
    // `since` beyond the latest seq means the client saw a different database; start over.
    let replay = match since {
        Some(since) if (0..=latest).contains(&since) => {
            let events = db.events_after(since, limit.saturating_add(1)).await?;
            (events.len() <= limit as usize).then_some((events, since))
        }
        _ => None,
    };
    let (events, reset, mut last_seq) = match replay {
        Some((events, since)) => (events, false, since),
        None => (db.recent_events(limit).await?, true, 0),
    };
    if let Some(last) = events.last() {
        last_seq = last_seq.max(last.seq);
    }
    // Sessions are read after the events, so they already reflect every event sent here.
    let snapshot = Snapshot {
        schema_version: SCHEMA_VERSION,
        reset,
        events,
        sessions: db.recent_sessions(state.ws.snapshot_limit).await?,
        projects: db.recent_projects(state.ws.snapshot_limit).await?,
    };
    Ok((snapshot, last_seq))
}

async fn send_json(socket: &mut WebSocket, value: &impl Serialize) -> Result<(), ()> {
    let text = serde_json::to_string(value).map_err(|error| {
        tracing::error!(%error, "could not serialize a WebSocket message");
    })?;
    match tokio::time::timeout(SEND_TIMEOUT, socket.send(Message::Text(text.into()))).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(_)) => Err(()),
        Err(_) => {
            tracing::warn!("WebSocket client stopped reading; disconnecting");
            Err(())
        }
    }
}

async fn close(socket: &mut WebSocket, code: u16, reason: &'static str) {
    let frame = CloseFrame {
        code,
        reason: Utf8Bytes::from_static(reason),
    };
    let _ = tokio::time::timeout(SEND_TIMEOUT, socket.send(Message::Close(Some(frame)))).await;
}
