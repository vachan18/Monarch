//! In-process event bus.
//!
//! Every stored event and every session change is published once as an [`EngineUpdate`]. The
//! WebSocket server is one subscriber; later features (notifications, AI summaries) subscribe
//! the same way. The bus is a bounded broadcast channel: a slow subscriber misses messages
//! (and is told so by `RecvError::Lagged`) instead of slowing down ingestion.

use std::sync::Arc;

use devpulse_storage::{ProjectRecord, SessionRecord, StoredEvent};
use serde::Serialize;
use tokio::sync::broadcast;

/// A change produced by the engine. Serialized as-is in WebSocket messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineUpdate {
    /// A new event was stored. `session` (and `project`, if known) reflect the state after it.
    Event {
        event: StoredEvent,
        session: SessionRecord,
        #[serde(skip_serializing_if = "Option::is_none")]
        project: Option<ProjectRecord>,
    },
    /// A session changed without a new event (for example, it was marked disconnected).
    SessionUpdated { session: SessionRecord },
}

impl EngineUpdate {
    /// The event sequence number, for updates that carry an event.
    #[must_use]
    pub fn seq(&self) -> Option<i64> {
        match self {
            Self::Event { event, .. } => Some(event.seq),
            Self::SessionUpdated { .. } => None,
        }
    }
}

/// Cheap-to-clone publisher handle.
#[derive(Debug, Clone)]
pub struct EventBus {
    sender: broadcast::Sender<Arc<EngineUpdate>>,
}

impl EventBus {
    pub(crate) fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity.max(1));
        Self { sender }
    }

    pub(crate) fn publish(&self, update: EngineUpdate) {
        // `send` only fails when nobody is subscribed, which is normal (no UI connected).
        let _ = self.sender.send(Arc::new(update));
    }

    /// Receives every update published after this call.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<EngineUpdate>> {
        self.sender.subscribe()
    }
}
