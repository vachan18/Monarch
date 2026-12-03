//! Monarch intelligence: local development analytics and optional AI summaries.
//!
//! Two layers, always kept apart:
//!
//! - **Observed facts** ([`facts`], [`analytics`]): computed locally from recorded events. They
//!   need no network or API key and power analytics, every summary and notification context.
//! - **AI interpretation** ([`service`], [`provider`]): an optional summary of those facts by
//!   Google AI, Groq or Anthropic, using the user's own API key. Off by default, asynchronous,
//!   cached, rate-limited, and fed only sanitized facts — never source code, prompts, tool
//!   output or full paths. Answers that state percentages absent from the facts are trimmed,
//!   so no task completion percentage is ever invented.

pub mod analytics;
pub mod facts;
pub mod limiter;
pub mod prefs;
pub mod prompt;
pub mod provider;
pub mod sanitize;
pub mod service;
pub mod time;

pub use analytics::Analytics;
pub use prefs::{AiProvider, InsightPreferences, ProviderModels, is_valid_model_id};
pub use provider::HttpRequest;
pub use sanitize::Sanitizer;
pub use service::{
    AiOutcome, AiStatus, InsightsError, InsightsService, KeyError, KeyStore, SummaryReport,
    SummaryScope, Transport,
};
pub use time::Clock;
