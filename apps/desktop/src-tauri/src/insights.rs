//! Intelligence in the desktop app: analytics, summaries and notification context.
//!
//! The policy lives in `monarch-insights`; this module supplies the Windows pieces (API keys in
//! Credential Manager, HTTPS through Windows' HTTP stack, the local UTC offset) and a worker
//! that adds context to notifications after they were shown.
//!
//! Notifications never wait for this: the toast, sound and voice go out first, then the
//! worker attaches observed context (local) and, only when the user enabled it, an AI
//! interpretation. The worker's queue is bounded; when it is full, context is skipped.

use std::sync::Arc;
use std::time::Duration;

use chrono::Offset as _;
use monarch_events::AgentKind;
use monarch_insights::provider::MAX_RESPONSE_BYTES;
use monarch_insights::{
    AiOutcome, AiProvider, Clock, HttpRequest, InsightsService, KeyStore, Sanitizer, Transport,
};
use monarch_notify::Category;
use monarch_storage::Database;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Runtime};
use tokio::sync::mpsc;

use crate::notifications::{self, platform};
use crate::settings::SettingsStore;

/// Generous: reasoning models can take a while; the call runs off the UI path.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);
/// Pending notification-context jobs. Extra jobs are dropped (context is optional).
const CONTEXT_QUEUE: usize = 32;

/// Credential Manager resource for a provider's key, e.g. `Monarch AI (Google AI)`.
fn vault_resource(provider: AiProvider) -> String {
    format!("Monarch AI ({})", provider.label())
}

struct PlatformKeys;

impl KeyStore for PlatformKeys {
    fn load(&self, provider: AiProvider) -> Result<Option<String>, String> {
        platform::load_secret_from(&vault_resource(provider)).map_err(|e| e.to_string())
    }
    fn save(&self, provider: AiProvider, key: &str) -> Result<(), String> {
        platform::store_secret_in(&vault_resource(provider), key).map_err(|e| e.to_string())
    }
    fn delete(&self, provider: AiProvider) -> Result<(), String> {
        platform::delete_secret_in(&vault_resource(provider)).map_err(|e| e.to_string())
    }
}

struct PlatformTransport;

impl Transport for PlatformTransport {
    fn post(&self, request: &HttpRequest) -> Result<(u16, Vec<u8>), String> {
        let mut headers: Vec<(&str, &str)> = request
            .headers
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        headers.push(("Accept", "application/json"));
        platform::http_post(
            &request.url,
            &headers,
            &request.body,
            REQUEST_TIMEOUT,
            MAX_RESPONSE_BYTES,
        )
        // WinRT errors describe the failure (DNS, TLS, timeout); they never echo headers.
        .map_err(|e| e.to_string())
    }
}

/// Now, with the current local UTC offset.
pub fn clock() -> Clock {
    let offset = chrono::Local::now().offset().fix().local_minus_utc();
    Clock {
        now_ms: notifications::now_ms(),
        utc_offset_ms: i64::from(offset) * 1_000,
    }
}

/// A notification that may get context.
#[derive(Debug, Clone)]
pub struct ContextJob {
    pub notification_id: i64,
    pub agent: AgentKind,
    pub session_id: String,
    pub event_seq: i64,
    pub title: String,
}

/// Whether notifications of `category` get context: outcomes worth explaining.
#[must_use]
pub const fn wants_context(category: Category) -> bool {
    matches!(
        category,
        Category::TaskCompleted
            | Category::AgentError
            | Category::BuildFailed
            | Category::TestsFailed
            | Category::PermissionRequired
    )
}

/// Hands jobs to the context worker without ever blocking the notification path.
#[derive(Clone)]
pub struct ContextSender(mpsc::Sender<ContextJob>);

impl ContextSender {
    pub fn submit(&self, job: ContextJob) {
        if self.0.try_send(job).is_err() {
            tracing::debug!("notification context queue full or stopped; context skipped");
        }
    }
}

/// The running intelligence service. Managed as Tauri state.
pub struct Intelligence {
    service: Arc<InsightsService>,
    sender: ContextSender,
    worker: JoinHandle<()>,
}

impl Intelligence {
    pub fn start<R: Runtime>(
        app: &AppHandle<R>,
        database: Database,
        store: Arc<SettingsStore>,
    ) -> Self {
        let service = Arc::new(InsightsService::new(
            database.clone(),
            Arc::new(PlatformTransport),
            Arc::new(PlatformKeys),
            Sanitizer::from_env(),
        ));
        let (sender, receiver) = mpsc::channel(CONTEXT_QUEUE);
        let worker = tauri::async_runtime::spawn(run_context_worker(
            app.clone(),
            Arc::clone(&service),
            database,
            store,
            receiver,
        ));
        Self {
            service,
            sender: ContextSender(sender),
            worker,
        }
    }

    pub fn service(&self) -> &Arc<InsightsService> {
        &self.service
    }

    pub fn context_sender(&self) -> ContextSender {
        self.sender.clone()
    }

    pub fn stop(&self) {
        self.worker.abort();
    }
}

async fn run_context_worker<R: Runtime>(
    app: AppHandle<R>,
    service: Arc<InsightsService>,
    database: Database,
    store: Arc<SettingsStore>,
    mut jobs: mpsc::Receiver<ContextJob>,
) {
    while let Some(job) = jobs.recv().await {
        match service
            .observed_notification_context(job.agent, &job.session_id, job.event_seq)
            .await
        {
            Ok(Some(context)) => {
                match database
                    .set_notification_observed_context(job.notification_id, &context)
                    .await
                {
                    Ok(true) => notifications::emit_changed(&app),
                    Ok(false) => continue, // Dismissed meanwhile.
                    Err(error) => tracing::warn!(%error, "could not store notification context"),
                }
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "could not build notification context"),
        }

        let prefs = store.snapshot().insights;
        match service
            .ai_notification_context(
                job.agent,
                &job.session_id,
                job.event_seq,
                &job.title,
                &prefs,
                clock(),
            )
            .await
        {
            Ok(AiOutcome::Generated { text, .. }) => {
                match database
                    .set_notification_ai_context(job.notification_id, &text)
                    .await
                {
                    Ok(true) => notifications::emit_changed(&app),
                    Ok(false) => {}
                    Err(error) => tracing::warn!(%error, "could not store AI context"),
                }
            }
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "could not build AI notification context"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_stored_per_provider() {
        assert_eq!(vault_resource(AiProvider::Google), "Monarch AI (Google AI)");
        assert_eq!(vault_resource(AiProvider::Groq), "Monarch AI (Groq)");
        assert_ne!(
            vault_resource(AiProvider::Anthropic),
            "Monarch ElevenLabs",
            "never collides with the voice key"
        );
    }

    #[test]
    fn only_outcomes_get_context() {
        assert!(wants_context(Category::TaskCompleted));
        assert!(wants_context(Category::TestsFailed));
        assert!(wants_context(Category::PermissionRequired));
        assert!(!wants_context(Category::FileActivity));
        assert!(!wants_context(Category::ToolActivity));
        assert!(!wants_context(Category::AgentStarted));
    }

    #[test]
    fn clock_uses_a_plausible_offset() {
        let clock = clock();
        assert!(clock.utc_offset_ms.abs() <= 14 * 3_600_000);
        assert!(clock.now_ms > 0);
    }

    #[tokio::test]
    async fn a_full_context_queue_never_blocks() {
        let (sender, _receiver) = mpsc::channel(1);
        let sender = ContextSender(sender);
        let job = ContextJob {
            notification_id: 1,
            agent: AgentKind::ClaudeCode,
            session_id: "s".into(),
            event_seq: 1,
            title: "t".into(),
        };
        sender.submit(job.clone());
        sender.submit(job); // Dropped, returns immediately.
    }
}
