//! The intelligence service: analytics, summaries and notification context.
//!
//! Flow of an AI summary:
//!
//! ```text
//! stored events ─► sanitize ─► observed facts ─┬─► report (always)
//!                                              └─► prompt ─► cache? ─► limits ─► provider
//!                                                                    (one request at a time,
//!                                                                     off the async runtime)
//! ```
//!
//! Observed facts never depend on AI. AI runs only when the user turned it on, a key is saved
//! for the selected provider and (for summaries) the user asked for it.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use monarch_events::AgentKind;
use monarch_storage::{Database, EventFilter, StorageError, StoredEvent, SummaryKey};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::analytics::{self, Analytics, Inputs, MAX_DAYS};
use crate::facts::{Digest, FactEvent, agent_label, observed_context};
use crate::limiter::RateLimiter;
use crate::prefs::{AiProvider, InsightPreferences};
use crate::prompt::{Length, Prompt};
use crate::provider::{HttpRequest, ProviderError, build_request, parse_response};
use crate::sanitize::Sanitizer;
use crate::time::Clock;

/// Most events read for one summary.
pub const MAX_SUMMARY_EVENTS: u32 = 2_000;
/// Events of the session considered for notification context.
const CONTEXT_EVENTS: u32 = 30;
/// Cached AI summaries kept.
const SUMMARY_CACHE_LIMIT: u32 = 500;
/// Live sessions counted for analytics.
const MAX_LIVE_SESSIONS: u32 = 500;
const MAX_KEY_LEN: usize = 512;
const MAX_HOURS: u32 = 72;
const MAX_DAYS_AGO: u32 = 90;

/// Sends one HTTPS POST and returns the status and body. Blocking; always called from a
/// blocking thread. Injected so tests never contact a provider.
pub trait Transport: Send + Sync {
    /// # Errors
    ///
    /// Returns a message (without secrets) when no response was received.
    fn post(&self, request: &HttpRequest) -> Result<(u16, Vec<u8>), String>;
}

/// Where API keys are kept (Windows Credential Manager in the app). Blocking.
pub trait KeyStore: Send + Sync {
    /// # Errors
    ///
    /// Returns a message when the store cannot be read.
    fn load(&self, provider: AiProvider) -> Result<Option<String>, String>;
    /// # Errors
    ///
    /// Returns a message when the key cannot be saved.
    fn save(&self, provider: AiProvider, key: &str) -> Result<(), String>;
    /// # Errors
    ///
    /// Returns a message when the key cannot be removed.
    fn delete(&self, provider: AiProvider) -> Result<(), String>;
}

#[derive(Debug, thiserror::Error)]
pub enum InsightsError {
    #[error(transparent)]
    Storage(#[from] StorageError),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    #[error("the API key is empty")]
    Empty,
    #[error("the API key is too long or contains spaces or invalid characters")]
    Invalid,
    #[error("could not access Windows Credential Manager: {0}")]
    Store(String),
}

/// What to summarize.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SummaryScope {
    /// Event summarization: everything in the last `hours` hours.
    Recent { hours: u32 },
    /// One agent session.
    Session {
        agent: AgentKind,
        session_id: String,
    },
    /// One project over the last `days` days.
    Project { project_id: i64, days: u32 },
    /// Daily developer report for the local day `days_ago` days before today.
    Daily { days_ago: u32 },
    /// Errors and failures over the last `days` days.
    Errors { days: u32 },
}

/// The AI part of a report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AiOutcome {
    /// AI summaries are turned off.
    Disabled,
    /// AI is on, but this report was requested without it.
    NotRequested,
    /// No API key is saved for the selected provider.
    NoKey { provider: AiProvider },
    /// There is nothing to summarize.
    NoActivity,
    /// A Monarch request limit was reached.
    Limited { message: String },
    /// The provider gave no usable answer.
    Failed { message: String },
    Generated {
        text: String,
        provider: AiProvider,
        model: String,
        /// Served from the cache: nothing was sent.
        cached: bool,
        generated_at_ms: i64,
    },
}

/// A summary: observed facts, always, and an optional AI interpretation of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryReport {
    pub scope: SummaryScope,
    pub title: String,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    /// Observed facts, one sentence each.
    pub observed: Vec<String>,
    pub event_count: u64,
    /// More events matched than were read; counts cover the most recent ones only.
    pub truncated: bool,
    pub ai: AiOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub provider: AiProvider,
    pub label: &'static str,
    pub key_configured: bool,
    pub default_model: &'static str,
}

/// AI status for the settings screen. Keys are never included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatus {
    pub enabled: bool,
    pub provider: AiProvider,
    pub model: String,
    pub ready: bool,
    pub providers: Vec<ProviderStatus>,
    /// The last provider problem, cleared by the next success or a key change.
    pub last_error: Option<String>,
    pub requests_today: u32,
    pub requests_per_day: u32,
    pub requests_per_minute: u32,
}

#[derive(Default)]
struct State {
    /// `None` until read from the key store.
    keys: HashMap<AiProvider, Option<String>>,
    limiter: RateLimiter,
    last_error: Option<String>,
}

pub struct InsightsService {
    db: Database,
    transport: Arc<dyn Transport>,
    keys: Arc<dyn KeyStore>,
    sanitizer: Sanitizer,
    state: Mutex<State>,
    /// One provider request at a time.
    in_flight: Semaphore,
}

/// Trims and checks a pasted API key.
///
/// # Errors
///
/// Returns [`KeyError::Empty`] or [`KeyError::Invalid`].
pub fn validate_api_key(key: &str) -> Result<String, KeyError> {
    let key = key.trim();
    if key.is_empty() {
        return Err(KeyError::Empty);
    }
    if key.len() > MAX_KEY_LEN || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(KeyError::Invalid);
    }
    Ok(key.to_owned())
}

/// Events read for a summary, with what is needed to describe them.
struct Collected {
    title: String,
    task: String,
    scope_key: String,
    range: Option<(i64, i64)>,
    events: Vec<StoredEvent>,
    projects: Vec<Option<i64>>,
    /// Label events with their project (several projects may appear).
    show_project: bool,
    length: Length,
}

impl InsightsService {
    #[must_use]
    pub fn new(
        db: Database,
        transport: Arc<dyn Transport>,
        keys: Arc<dyn KeyStore>,
        sanitizer: Sanitizer,
    ) -> Self {
        Self {
            db,
            transport,
            keys,
            sanitizer,
            state: Mutex::new(State::default()),
            in_flight: Semaphore::new(1),
        }
    }

    /// Analytics for the `days` local days ending today (1–90).
    ///
    /// # Errors
    ///
    /// Returns [`InsightsError::Storage`] if a query fails.
    pub async fn analytics(&self, days: u32, clock: Clock) -> Result<Analytics, InsightsError> {
        let range = clock.last_days(days.clamp(1, MAX_DAYS));
        let (from, to) = (range.from_ms(), range.to_ms());
        let counts = self
            .db
            .activity_counts(from, to, range.utc_offset_ms)
            .await?;
        let daily_sessions = self
            .db
            .daily_sessions(from, to, range.utc_offset_ms)
            .await?;
        let session_totals = self.db.session_totals(from, to).await?;
        let live_sessions = self.db.live_sessions(MAX_LIVE_SESSIONS).await?;
        let ids: HashSet<i64> = counts
            .iter()
            .filter_map(|c| c.project_id)
            .chain(session_totals.iter().filter_map(|t| t.project_id))
            .collect();
        let projects = self
            .db
            .projects_by_id(&ids.into_iter().collect::<Vec<_>>())
            .await?;
        Ok(analytics::build(&Inputs {
            range,
            counts: &counts,
            daily_sessions: &daily_sessions,
            session_totals: &session_totals,
            live_sessions: &live_sessions,
            projects: &projects,
        }))
    }

    /// Observed facts for `scope`, plus an AI summary when `use_ai` and AI is set up.
    ///
    /// # Errors
    ///
    /// Returns [`InsightsError::Storage`] if a query fails. Provider problems are reported in
    /// [`SummaryReport::ai`] instead.
    pub async fn summary(
        self: &Arc<Self>,
        scope: SummaryScope,
        use_ai: bool,
        prefs: &InsightPreferences,
        clock: Clock,
    ) -> Result<SummaryReport, InsightsError> {
        let collected = self.collect(&scope, clock).await?;
        let names = self.project_names(&collected.projects).await?;
        let facts: Vec<FactEvent> = collected
            .events
            .iter()
            .zip(&collected.projects)
            .map(|(event, project)| {
                let name = project.and_then(|id| names.get(&id)).map(String::as_str);
                FactEvent::new(event, name, &self.sanitizer)
            })
            .collect();
        let digest = Digest::from_events(&facts);
        let observed = digest.lines();
        let truncated = collected.events.len() >= MAX_SUMMARY_EVENTS as usize;

        let ai = if !prefs.ai_enabled {
            AiOutcome::Disabled
        } else if !use_ai {
            AiOutcome::NotRequested
        } else if facts.is_empty() {
            AiOutcome::NoActivity
        } else {
            let lines: Vec<String> = facts
                .iter()
                .map(|f| event_line(f, prefs.share_event_details, collected.show_project))
                .collect();
            let shared = Digest::build(&facts, prefs.share_event_details).lines();
            let prompt = Prompt::new(&collected.task, &shared, &lines, collected.length);
            self.generate(
                prefs,
                scope_name(&scope),
                &collected.scope_key,
                &prompt,
                clock,
            )
            .await
        };

        Ok(SummaryReport {
            scope,
            title: collected.title,
            from_ms: collected.range.map(|r| r.0),
            to_ms: collected.range.map(|r| r.1),
            observed,
            event_count: digest.events,
            truncated,
            ai,
        })
    }

    /// Locally built context for a notification raised by event `event_seq`: the session's
    /// latest notable steps before it. Never uses AI.
    ///
    /// # Errors
    ///
    /// Returns [`InsightsError::Storage`] if a query fails.
    pub async fn observed_notification_context(
        &self,
        agent: AgentKind,
        session_id: &str,
        event_seq: i64,
    ) -> Result<Option<String>, InsightsError> {
        let facts = self
            .session_facts(agent, session_id, event_seq, false)
            .await?;
        Ok(observed_context(&facts))
    }

    /// An AI interpretation (one sentence) of what led to a notification. Only when AI and
    /// AI notification context are both on.
    ///
    /// # Errors
    ///
    /// Returns [`InsightsError::Storage`] if a query fails.
    pub async fn ai_notification_context(
        self: &Arc<Self>,
        agent: AgentKind,
        session_id: &str,
        event_seq: i64,
        title: &str,
        prefs: &InsightPreferences,
        clock: Clock,
    ) -> Result<AiOutcome, InsightsError> {
        if !prefs.ai_enabled || !prefs.ai_notification_context {
            return Ok(AiOutcome::Disabled);
        }
        let facts = self
            .session_facts(agent, session_id, event_seq, true)
            .await?;
        if facts.len() < 2 {
            return Ok(AiOutcome::NoActivity);
        }
        let digest = Digest::build(&facts, prefs.share_event_details);
        let lines: Vec<String> = facts
            .iter()
            .map(|f| event_line(f, prefs.share_event_details, false))
            .collect();
        let title = self.sanitizer.text(title, 120);
        let prompt = Prompt::new(
            &format!(
                "A notification said \"{title}\". In one sentence, describe what {} did just \
                 before it, based on the events",
                agent_label(agent)
            ),
            &digest.lines(),
            &lines,
            Length::Sentence,
        );
        Ok(self
            .generate(
                prefs,
                "notification",
                &event_seq.to_string(),
                &prompt,
                clock,
            )
            .await)
    }

    /// AI status for the settings screen. Blocking: may read the key store.
    pub fn status(&self, prefs: &InsightPreferences, clock: Clock) -> AiStatus {
        let providers: Vec<ProviderStatus> = AiProvider::ALL
            .into_iter()
            .map(|provider| ProviderStatus {
                provider,
                label: provider.label(),
                key_configured: self.key(provider).is_some(),
                default_model: provider.default_model(),
            })
            .collect();
        let ready = prefs.ai_enabled
            && providers
                .iter()
                .any(|p| p.provider == prefs.provider && p.key_configured);
        let mut state = self.lock();
        AiStatus {
            enabled: prefs.ai_enabled,
            provider: prefs.provider,
            model: prefs.model().to_owned(),
            ready,
            providers,
            last_error: state.last_error.clone(),
            requests_today: state.limiter.used_today(clock),
            requests_per_day: prefs.requests_per_day,
            requests_per_minute: prefs.requests_per_minute,
        }
    }

    /// Saves an API key. Blocking.
    ///
    /// # Errors
    ///
    /// Returns a [`KeyError`] if the key is malformed or cannot be stored.
    pub fn set_key(&self, provider: AiProvider, key: &str) -> Result<(), KeyError> {
        let key = validate_api_key(key)?;
        self.keys.save(provider, &key).map_err(KeyError::Store)?;
        let mut state = self.lock();
        state.keys.insert(provider, Some(key));
        state.last_error = None;
        Ok(())
    }

    /// Removes an API key. Blocking.
    ///
    /// # Errors
    ///
    /// Returns [`KeyError::Store`] if the key store fails.
    pub fn remove_key(&self, provider: AiProvider) -> Result<(), KeyError> {
        self.keys.delete(provider).map_err(KeyError::Store)?;
        let mut state = self.lock();
        state.keys.insert(provider, None);
        state.last_error = None;
        Ok(())
    }

    /// Deletes cached AI summaries.
    ///
    /// # Errors
    ///
    /// Returns [`InsightsError::Storage`] if the delete fails.
    pub async fn clear_cache(&self) -> Result<u64, InsightsError> {
        Ok(self.db.clear_summaries().await?)
    }

    async fn collect(&self, scope: &SummaryScope, clock: Clock) -> Result<Collected, StorageError> {
        let between = |from: i64, to: i64, filter: EventFilter| async move {
            let rows = self
                .db
                .events_between(from, to, filter, MAX_SUMMARY_EVENTS)
                .await?;
            Ok::<_, StorageError>(rows.into_iter().map(|r| (r.event, r.project_id)).unzip())
        };
        Ok(match scope {
            SummaryScope::Recent { hours } => {
                let hours = (*hours).clamp(1, MAX_HOURS);
                let from = clock.now_ms - i64::from(hours) * 3_600_000;
                let to = clock.now_ms + 1;
                let (events, projects) = between(from, to, EventFilter::default()).await?;
                Collected {
                    title: format!("Last {hours} hour{}", if hours == 1 { "" } else { "s" }),
                    task: format!("Summarize what the coding agents did in the last {hours} hours"),
                    scope_key: hours.to_string(),
                    range: Some((from, to)),
                    events,
                    projects,
                    show_project: true,
                    length: Length::Short,
                }
            }
            SummaryScope::Session { agent, session_id } => {
                let session = self.db.find_session(*agent, session_id).await?;
                let events = self
                    .db
                    .session_events(*agent, session_id, MAX_SUMMARY_EVENTS)
                    .await?;
                let project_id = session.as_ref().and_then(|s| s.project_id);
                let project = match project_id {
                    Some(id) => self.db.projects_by_id(&[id]).await?.pop(),
                    None => None,
                };
                let name = project
                    .map(|p| self.sanitizer.text(&p.name, 80))
                    .filter(|n| !n.is_empty());
                let label = agent_label(*agent);
                Collected {
                    title: match &name {
                        Some(name) => format!("{label} session · {name}"),
                        None => format!("{label} session"),
                    },
                    task: match &name {
                        Some(name) => format!("Summarize this {label} session in project {name}"),
                        None => format!("Summarize this {label} session"),
                    },
                    scope_key: format!("{}:{session_id}", agent.as_str()),
                    range: session.map(|s| (s.started_at_ms, s.last_event_at_ms)),
                    projects: vec![project_id; events.len()],
                    events,
                    show_project: false,
                    length: Length::Short,
                }
            }
            SummaryScope::Project { project_id, days } => {
                let range = clock.last_days((*days).clamp(1, MAX_DAYS));
                let (events, projects) = between(
                    range.from_ms(),
                    range.to_ms(),
                    EventFilter {
                        project_id: Some(*project_id),
                        failures_only: false,
                    },
                )
                .await?;
                let name = self
                    .db
                    .projects_by_id(&[*project_id])
                    .await?
                    .pop()
                    .map_or_else(
                        || "Unknown project".to_owned(),
                        |p| self.sanitizer.text(&p.name, 80),
                    );
                Collected {
                    title: format!("{name} · last {} days", range.days),
                    task: format!(
                        "Summarize coding agent activity in project {name} over the last {} days",
                        range.days
                    ),
                    scope_key: format!("{project_id}:{}", range.days),
                    range: Some((range.from_ms(), range.to_ms())),
                    events,
                    projects,
                    show_project: false,
                    length: Length::Short,
                }
            }
            SummaryScope::Daily { days_ago } => {
                let day = clock.day((*days_ago).min(MAX_DAYS_AGO));
                let label = day.labels().pop().unwrap_or_default();
                let (events, projects) =
                    between(day.from_ms(), day.to_ms(), EventFilter::default()).await?;
                Collected {
                    title: format!("Daily report · {label}"),
                    task: format!(
                        "Write a short daily developer report for {label}: what the coding \
                         agents worked on, what was completed and what failed"
                    ),
                    scope_key: label,
                    range: Some((day.from_ms(), day.to_ms())),
                    events,
                    projects,
                    show_project: true,
                    length: Length::Report,
                }
            }
            SummaryScope::Errors { days } => {
                let range = clock.last_days((*days).clamp(1, MAX_DAYS));
                let (events, projects) = between(
                    range.from_ms(),
                    range.to_ms(),
                    EventFilter {
                        project_id: None,
                        failures_only: true,
                    },
                )
                .await?;
                Collected {
                    title: format!("Errors · last {} days", range.days),
                    task: format!(
                        "Summarize the errors and failures of the coding agents over the last {} \
                         days, grouping related failures. Do not suggest causes that the facts \
                         do not state",
                        range.days
                    ),
                    scope_key: range.days.to_string(),
                    range: Some((range.from_ms(), range.to_ms())),
                    events,
                    projects,
                    show_project: true,
                    length: Length::Short,
                }
            }
        })
    }

    async fn project_names(
        &self,
        projects: &[Option<i64>],
    ) -> Result<HashMap<i64, String>, StorageError> {
        let ids: HashSet<i64> = projects.iter().flatten().copied().collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(self
            .db
            .projects_by_id(&ids.into_iter().collect::<Vec<_>>())
            .await?
            .into_iter()
            .map(|p| (p.id, p.name))
            .collect())
    }

    /// Facts of the session's latest events before (or up to, with `inclusive`) `event_seq`.
    async fn session_facts(
        &self,
        agent: AgentKind,
        session_id: &str,
        event_seq: i64,
        inclusive: bool,
    ) -> Result<Vec<FactEvent>, StorageError> {
        let events = self
            .db
            .session_events(agent, session_id, CONTEXT_EVENTS)
            .await?;
        Ok(events
            .iter()
            .filter(|e| e.seq < event_seq || (inclusive && e.seq == event_seq))
            .map(|e| FactEvent::new(e, None, &self.sanitizer))
            .collect())
    }

    async fn generate(
        self: &Arc<Self>,
        prefs: &InsightPreferences,
        scope: &str,
        scope_key: &str,
        prompt: &Prompt,
        clock: Clock,
    ) -> AiOutcome {
        let provider = prefs.provider;
        let model = prefs.model().to_owned();
        let this = Arc::clone(self);
        let key = match tokio::task::spawn_blocking(move || this.key(provider)).await {
            Ok(Some(key)) => key,
            Ok(None) => return AiOutcome::NoKey { provider },
            Err(error) => {
                return AiOutcome::Failed {
                    message: format!("could not read the API key: {error}"),
                };
            }
        };
        let hash = prompt.hash(provider.as_str(), &model);
        let cache_key = SummaryKey {
            scope,
            scope_key,
            input_hash: &hash,
            provider: provider.as_str(),
            model: &model,
        };
        if let Some(outcome) = self.cached(cache_key, provider, &model).await {
            return outcome;
        }
        let Ok(_permit) = self.in_flight.acquire().await else {
            return AiOutcome::Failed {
                message: "the AI service is shutting down".to_owned(),
            };
        };
        // A concurrent request for the same input may have finished while this one waited.
        if let Some(outcome) = self.cached(cache_key, provider, &model).await {
            return outcome;
        }
        let limited =
            self.lock()
                .limiter
                .acquire(clock, prefs.requests_per_minute, prefs.requests_per_day);
        if let Err(error) = limited {
            return AiOutcome::Limited {
                message: error.to_string(),
            };
        }

        let request = build_request(provider, &model, &key, prompt);
        drop(key);
        let transport = Arc::clone(&self.transport);
        let name = provider.label();
        let answer = match tokio::task::spawn_blocking(move || transport.post(&request)).await {
            Ok(Ok((status, body))) => parse_response(provider, status, &body),
            Ok(Err(error)) => Err(ProviderError::Network(name, error)),
            Err(error) => Err(ProviderError::Network(name, error.to_string())),
        }
        .and_then(|text| prompt.accept(&text).ok_or(ProviderError::Empty(name)));

        match answer {
            Ok(text) => {
                self.lock().last_error = None;
                if let Err(error) = self
                    .db
                    .store_summary(cache_key, &text, clock.now_ms, SUMMARY_CACHE_LIMIT)
                    .await
                {
                    tracing::warn!(%error, "could not cache an AI summary");
                }
                AiOutcome::Generated {
                    text,
                    provider,
                    model,
                    cached: false,
                    generated_at_ms: clock.now_ms,
                }
            }
            Err(error) => {
                let message = error.to_string();
                tracing::warn!(provider = provider.as_str(), error = %message, "AI request failed");
                self.lock().last_error = Some(message.clone());
                AiOutcome::Failed { message }
            }
        }
    }

    async fn cached(
        &self,
        key: SummaryKey<'_>,
        provider: AiProvider,
        model: &str,
    ) -> Option<AiOutcome> {
        match self.db.cached_summary(key).await {
            Ok(Some(hit)) => Some(AiOutcome::Generated {
                text: hit.text,
                provider,
                model: model.to_owned(),
                cached: true,
                generated_at_ms: hit.created_at_ms,
            }),
            Ok(None) => None,
            Err(error) => {
                tracing::warn!(%error, "could not read the AI summary cache");
                None
            }
        }
    }

    /// The saved key for `provider`, read from the store once. Blocking.
    fn key(&self, provider: AiProvider) -> Option<String> {
        if let Some(cached) = self.lock().keys.get(&provider) {
            return cached.clone();
        }
        let loaded = self.keys.load(provider).unwrap_or_else(|error| {
            tracing::warn!(provider = provider.as_str(), %error, "could not read an AI API key");
            None
        });
        self.lock().keys.insert(provider, loaded.clone());
        loaded
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

const fn scope_name(scope: &SummaryScope) -> &'static str {
    match scope {
        SummaryScope::Recent { .. } => "recent",
        SummaryScope::Session { .. } => "session",
        SummaryScope::Project { .. } => "project",
        SummaryScope::Daily { .. } => "daily",
        SummaryScope::Errors { .. } => "errors",
    }
}

/// One event as sent to the AI: `[Claude Code · api] Bash failed: npm test`.
fn event_line(fact: &FactEvent, with_detail: bool, with_project: bool) -> String {
    let agent = agent_label(fact.agent);
    let source = match (&fact.project, with_project) {
        (Some(project), true) => format!("{agent} · {project}"),
        _ => agent.to_owned(),
    };
    format!("[{source}] {}", fact.describe(with_detail))
}
