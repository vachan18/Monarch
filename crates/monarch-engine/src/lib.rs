//! Monarch event engine: receives normalized agent events on a local, authenticated HTTP
//! endpoint, tracks sessions and projects, stores everything in SQLite and broadcasts updates
//! to the UI over WebSocket.
//!
//! ```text
//! adapter ──POST /v1/events──► validate ─► bounded queue ─► processor ─► SQLite
//!   (Bearer token, 127.0.0.1)                                   │
//!                                                               ▼
//!                                   UI ◄──/v1/ws── WebSocket ◄─ event bus ─► other subscribers
//! ```
//!
//! The engine knows nothing about specific coding agents: adapters translate provider signals
//! into [`monarch_events::AgentEvent`] before submitting them. Nothing here depends on Tauri.
//!
//! Consumers that do slow work (for example AI summaries) subscribe to the [`EventBus`]; the
//! bus is bounded and never makes ingestion wait for a subscriber.

mod auth;
mod bus;
mod normalize;
mod processor;
mod server;
pub mod service_file;
mod session;
mod ws;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use monarch_storage::{Database, StorageError};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

pub use auth::{AuthToken, TOKEN_HEX_LEN, TokenError};
pub use bus::{EngineUpdate, EventBus};
pub use normalize::{MAX_CLOCK_SKEW_MS, NormalizedEvent, ProjectKey, normalize};
pub use processor::{EngineHandle, SubmitError, SubmitOutcome};
pub use session::{apply as apply_event_to_session, next_state};
pub use ws::{PROTOCOL as WS_PROTOCOL, TOKEN_PROTOCOL_PREFIX as WS_TOKEN_PROTOCOL_PREFIX};

/// Default loopback port. If it is taken, the engine can fall back to a free port; adapters
/// read the actual port from the service file.
pub const DEFAULT_PORT: u16 = 47_821;

/// Tuning knobs. [`EngineConfig::default`] is what the desktop app uses.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// Loopback port to listen on; 0 picks a free port.
    pub port: u16,
    /// Use a free port if `port` is already in use.
    pub allow_port_fallback: bool,
    /// Events waiting to be processed. When full, submissions get HTTP 503.
    pub queue_capacity: usize,
    /// Updates buffered per bus subscriber before it is considered lagging.
    pub bus_capacity: usize,
    /// Largest accepted request body.
    pub max_body_bytes: usize,
    /// Concurrent WebSocket clients.
    pub max_ws_clients: usize,
    /// Largest accepted WebSocket message from a client.
    pub ws_max_message_bytes: usize,
    /// Most events sent in one snapshot.
    pub replay_limit: u32,
    /// Most sessions and projects sent in one snapshot.
    pub snapshot_limit: u32,
    /// How long a submission waits to be stored before the client is told to retry.
    pub submit_timeout: Duration,
    /// Silence after which a detected, starting or running session counts as disconnected.
    pub inactivity_timeout: Duration,
    /// How often the inactivity check runs.
    pub sweep_interval: Duration,
    /// Activity older than this is deleted at startup and once a day.
    pub history_retention: Duration,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            allow_port_fallback: true,
            queue_capacity: 1024,
            bus_capacity: 1024,
            // The largest valid event is about 2.5 KiB of field data; 16 KiB leaves room for
            // JSON escaping without accepting arbitrary payloads.
            max_body_bytes: 16 * 1024,
            max_ws_clients: 16,
            ws_max_message_bytes: 4 * 1024,
            replay_limit: 500,
            snapshot_limit: 200,
            submit_timeout: Duration::from_secs(5),
            inactivity_timeout: Duration::from_secs(30 * 60),
            sweep_interval: Duration::from_secs(60),
            // Analytics and daily summaries reach back 90 local days. The longest, "90 days
            // ago", starts up to 91 days back, plus an hour when daylight saving time changes.
            history_retention: Duration::from_secs(92 * 24 * 60 * 60),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("could not listen on 127.0.0.1:{port}: {source}")]
    Bind {
        port: u16,
        #[source]
        source: std::io::Error,
    },
    #[error("could not recover session state: {0}")]
    Storage(#[from] StorageError),
}

/// A running engine. Call [`EventEngine::shutdown`] before closing the database.
#[derive(Debug)]
pub struct EventEngine {
    local_addr: SocketAddr,
    handle: EngineHandle,
    server_shutdown: CancellationToken,
    processor_shutdown: CancellationToken,
    server_task: JoinHandle<()>,
    processor_task: JoinHandle<()>,
}

/// How long shutdown waits for each stage (open requests, queued events).
const SHUTDOWN_STAGE_TIMEOUT: Duration = Duration::from_secs(5);

impl EventEngine {
    /// Binds the loopback listener, recovers session state from the database and starts
    /// processing. Must be called from within a Tokio runtime.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Bind`] if no port could be bound and [`EngineError::Storage`] if
    /// the database cannot be updated.
    pub async fn start(
        db: Database,
        token: AuthToken,
        config: EngineConfig,
    ) -> Result<Self, EngineError> {
        let listener = bind(config.port, config.allow_port_fallback).await?;
        let local_addr = listener.local_addr().map_err(|source| EngineError::Bind {
            port: config.port,
            source,
        })?;

        let bus = EventBus::new(config.bus_capacity);
        let (handle, processor) = processor::channel(
            db.clone(),
            bus,
            &processor::ProcessorConfig {
                queue_capacity: config.queue_capacity,
                submit_timeout: config.submit_timeout,
                inactivity_timeout: config.inactivity_timeout,
                sweep_interval: config.sweep_interval,
                history_retention: config.history_retention,
            },
        );
        processor.recover().await?;
        let processor_shutdown = CancellationToken::new();
        let processor_task = tokio::spawn(processor.run(processor_shutdown.clone()));

        let server_shutdown = CancellationToken::new();
        let state = Arc::new(server::ServerState {
            handle: handle.clone(),
            db,
            token,
            port: local_addr.port(),
            max_body_bytes: config.max_body_bytes,
            ws_slots: Arc::new(Semaphore::new(config.max_ws_clients)),
            ws: ws::WsLimits {
                replay_limit: config.replay_limit.max(1),
                snapshot_limit: config.snapshot_limit.max(1),
                max_message_bytes: config.ws_max_message_bytes,
            },
            shutdown: server_shutdown.clone(),
        });
        let serve = axum::serve(listener, server::router(state))
            .with_graceful_shutdown(server_shutdown.clone().cancelled_owned());
        let server_task = tokio::spawn(async move {
            if let Err(error) = serve.await {
                tracing::error!(%error, "event service stopped unexpectedly");
            }
        });
        tracing::info!(%local_addr, "event service listening");

        Ok(Self {
            local_addr,
            handle,
            server_shutdown,
            processor_shutdown,
            server_task,
            processor_task,
        })
    }

    /// The bound loopback address.
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Handle for in-process submissions and bus subscriptions.
    #[must_use]
    pub fn handle(&self) -> &EngineHandle {
        &self.handle
    }

    /// Stops accepting connections, closes WebSocket clients, finishes in-flight requests and
    /// queued events, then stops the processor. Each stage is bounded by a timeout.
    pub async fn shutdown(self) {
        self.server_shutdown.cancel();
        if tokio::time::timeout(SHUTDOWN_STAGE_TIMEOUT, self.server_task)
            .await
            .is_err()
        {
            tracing::warn!("event service did not stop in time");
        }
        self.processor_shutdown.cancel();
        if tokio::time::timeout(SHUTDOWN_STAGE_TIMEOUT, self.processor_task)
            .await
            .is_err()
        {
            tracing::warn!("event processor did not stop in time");
        }
        tracing::info!("event engine stopped");
    }
}

async fn bind(port: u16, allow_fallback: bool) -> Result<TcpListener, EngineError> {
    match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
        Ok(listener) => Ok(listener),
        Err(error) if allow_fallback && port != 0 => {
            tracing::warn!(port, %error, "preferred port unavailable; using a free port");
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .await
                .map_err(|source| EngineError::Bind { port: 0, source })
        }
        Err(source) => Err(EngineError::Bind { port, source }),
    }
}

/// Milliseconds since the Unix epoch; 0 if the system clock is before 1970.
pub(crate) fn now_ms() -> i64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}
