//! The event pipeline: bounded queue → single processor task → SQLite → event bus.
//!
//! One task performs every write (new events and inactivity sweeps), so updates to a session
//! are strictly ordered and the published updates match the order of commits. Sessions are
//! still independent: each event only reads and writes its own session row.

use std::time::Duration;

use monarch_events::{AgentEvent, SessionState, ValidationError};
use monarch_storage::{Database, StorageError};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::bus::{EngineUpdate, EventBus};
use crate::normalize::normalize;
use crate::now_ms;
use crate::session;

/// Session states that are expected to produce events regularly. Sessions in these states are
/// marked disconnected after the inactivity timeout. `waiting_for_input` is excluded: the user
/// may legitimately take a long time to answer a prompt.
const SWEPT_STATES: [SessionState; 3] = [
    SessionState::Detected,
    SessionState::Starting,
    SessionState::Running,
];

/// States Monarch cannot vouch for after a restart, since events may have been missed while
/// it was not running.
const LIVE_STATES: [SessionState; 4] = [
    SessionState::Detected,
    SessionState::Starting,
    SessionState::Running,
    SessionState::WaitingForInput,
];

/// Result of a successful submission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitOutcome {
    /// The event was stored and published with this sequence number.
    Accepted { seq: i64 },
    /// An event with the same `(agent, eventId)` was already stored; nothing changed.
    Duplicate,
}

/// Why a submission was not stored.
#[derive(Debug, thiserror::Error)]
pub enum SubmitError {
    #[error("invalid event: {0}")]
    Invalid(#[from] ValidationError),
    #[error("the event queue is full")]
    QueueFull,
    #[error("the event engine is shutting down")]
    ShuttingDown,
    #[error("the event was not processed in time")]
    Timeout,
    #[error("the event could not be stored")]
    Storage,
}

struct Submission {
    event: AgentEvent,
    received_at_ms: i64,
    reply: oneshot::Sender<Result<SubmitOutcome, SubmitError>>,
}

/// Submits events to the engine. Cheap to clone.
#[derive(Debug, Clone)]
pub struct EngineHandle {
    queue: mpsc::Sender<Submission>,
    bus: EventBus,
    timeout: Duration,
}

impl EngineHandle {
    /// Validates `event`, queues it and waits until it is stored.
    ///
    /// Waiting gives the sender an accurate answer, so an adapter can retry until the event is
    /// acknowledged; retries are de-duplicated by `(agent, eventId)`. The queue is bounded:
    /// when it is full the call fails immediately with [`SubmitError::QueueFull`] instead of
    /// buffering without limit.
    ///
    /// # Errors
    ///
    /// See [`SubmitError`]. After [`SubmitError::Timeout`] the event may still be stored.
    pub async fn submit(&self, event: AgentEvent) -> Result<SubmitOutcome, SubmitError> {
        event.validate()?;
        let (reply, response) = oneshot::channel();
        let submission = Submission {
            event,
            received_at_ms: now_ms(),
            reply,
        };
        self.queue
            .try_send(submission)
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => SubmitError::QueueFull,
                mpsc::error::TrySendError::Closed(_) => SubmitError::ShuttingDown,
            })?;
        match tokio::time::timeout(self.timeout, response).await {
            Ok(Ok(result)) => result,
            // The processor dropped the reply: it stopped before handling the event.
            Ok(Err(_)) => Err(SubmitError::ShuttingDown),
            Err(_) => Err(SubmitError::Timeout),
        }
    }

    /// The bus every stored event and session change is published on.
    #[must_use]
    pub fn bus(&self) -> &EventBus {
        &self.bus
    }
}

pub(crate) struct ProcessorConfig {
    pub queue_capacity: usize,
    pub submit_timeout: Duration,
    pub inactivity_timeout: Duration,
    pub sweep_interval: Duration,
    pub history_retention: Duration,
}

/// How often old history is deleted while Monarch keeps running.
const CLEANUP_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) struct Processor {
    db: Database,
    bus: EventBus,
    queue: mpsc::Receiver<Submission>,
    inactivity_timeout: Duration,
    sweep_interval: Duration,
    history_retention: Duration,
}

pub(crate) fn channel(
    db: Database,
    bus: EventBus,
    config: &ProcessorConfig,
) -> (EngineHandle, Processor) {
    let (sender, receiver) = mpsc::channel(config.queue_capacity.max(1));
    let handle = EngineHandle {
        queue: sender,
        bus: bus.clone(),
        timeout: config.submit_timeout,
    };
    let processor = Processor {
        db,
        bus,
        queue: receiver,
        inactivity_timeout: config.inactivity_timeout,
        sweep_interval: config.sweep_interval,
        history_retention: config.history_retention,
    };
    (handle, processor)
}

impl Processor {
    /// Marks sessions left live by a previous run as disconnected. Call before accepting events.
    pub(crate) async fn recover(&self) -> Result<(), StorageError> {
        let sessions = self
            .db
            .mark_sessions_disconnected(&LIVE_STATES, i64::MAX, now_ms())
            .await?;
        if !sessions.is_empty() {
            tracing::info!(
                count = sessions.len(),
                "marked sessions from the previous run as disconnected"
            );
        }
        Ok(())
    }

    /// Processes submissions until `shutdown` is cancelled, then finishes the ones already
    /// queued so every accepted request gets an answer.
    pub(crate) async fn run(mut self, shutdown: CancellationToken) {
        let mut sweep = tokio::time::interval(self.sweep_interval);
        sweep.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        sweep.tick().await; // The first tick completes immediately.
        // Here the immediate first tick is wanted: it cleans up at startup.
        let mut cleanup = tokio::time::interval(CLEANUP_INTERVAL);
        cleanup.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = shutdown.cancelled() => break,
                submission = self.queue.recv() => match submission {
                    Some(submission) => self.handle(submission).await,
                    None => break,
                },
                _ = sweep.tick() => self.sweep().await,
                _ = cleanup.tick() => self.delete_old_history().await,
            }
        }
        self.queue.close();
        while let Some(submission) = self.queue.recv().await {
            self.handle(submission).await;
        }
        tracing::debug!("event processor stopped");
    }

    async fn handle(&self, submission: Submission) {
        let result = self
            .process(submission.event, submission.received_at_ms)
            .await;
        // The submitter may have timed out and gone away; that is not an error here.
        let _ = submission.reply.send(result);
    }

    async fn process(
        &self,
        event: AgentEvent,
        received_at_ms: i64,
    ) -> Result<SubmitOutcome, SubmitError> {
        let event = normalize(event, received_at_ms);
        let result = async {
            let mut tx = self.db.begin_write().await?;
            if tx.event_exists(event.agent, &event.event_id).await? {
                return Ok(None);
            }
            let project = match &event.project {
                Some(key) => Some(
                    tx.upsert_project(&key.key, &key.path, &key.name, event.occurred_at_ms)
                        .await?,
                ),
                None => None,
            };
            let previous = tx.session(event.agent, &event.session_id).await?;
            let session = session::apply(previous.as_ref(), &event, project.as_ref().map(|p| p.id));
            tx.save_session(&session).await?;
            let Some(stored) = tx.insert_event(event.to_new_event()).await? else {
                return Ok(None);
            };
            tx.commit().await?;
            Ok::<_, StorageError>(Some((stored, session, project, previous)))
        }
        .await;

        match result {
            Ok(Some((stored, session, project, previous))) => {
                let seq = stored.seq;
                tracing::debug!(
                    seq,
                    agent = event.agent.as_str(),
                    kind = event.kind.as_str(),
                    session = %event.session_id,
                    state = session.state.as_str(),
                    "event stored"
                );
                if previous.as_ref().map(|p| p.state) != Some(session.state) {
                    tracing::info!(
                        agent = event.agent.as_str(),
                        session = %event.session_id,
                        state = session.state.as_str(),
                        "session state changed"
                    );
                }
                self.bus.publish(EngineUpdate::Event {
                    event: stored,
                    session,
                    project,
                });
                Ok(SubmitOutcome::Accepted { seq })
            }
            Ok(None) => {
                tracing::debug!(
                    agent = event.agent.as_str(),
                    event_id = %event.event_id,
                    "duplicate event ignored"
                );
                Ok(SubmitOutcome::Duplicate)
            }
            Err(error) => {
                tracing::error!(%error, agent = event.agent.as_str(), "could not store event");
                Err(SubmitError::Storage)
            }
        }
    }

    async fn delete_old_history(&self) {
        let retention_ms = i64::try_from(self.history_retention.as_millis()).unwrap_or(i64::MAX);
        match self
            .db
            .prune_history(now_ms().saturating_sub(retention_ms))
            .await
        {
            Ok(0) => {}
            Ok(events) => tracing::info!(events, "deleted old history"),
            Err(error) => tracing::warn!(%error, "could not delete old history"),
        }
    }

    async fn sweep(&self) {
        let now = now_ms();
        let timeout_ms = i64::try_from(self.inactivity_timeout.as_millis()).unwrap_or(i64::MAX);
        match self
            .db
            .mark_sessions_disconnected(&SWEPT_STATES, now.saturating_sub(timeout_ms), now)
            .await
        {
            Ok(sessions) => {
                for session in sessions {
                    tracing::info!(
                        agent = session.agent.as_str(),
                        session = %session.session_id,
                        "session inactive; marked disconnected"
                    );
                    self.bus.publish(EngineUpdate::SessionUpdated { session });
                }
            }
            Err(error) => tracing::warn!(%error, "inactivity sweep failed"),
        }
    }
}
