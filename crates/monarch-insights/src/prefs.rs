//! AI provider choice and intelligence preferences.

use serde::{Deserialize, Serialize};

/// Longest accepted model identifier.
pub const MAX_MODEL_LEN: usize = 100;
/// Bounds for the user-configurable request limits.
pub const MAX_REQUESTS_PER_MINUTE: u32 = 30;
pub const MAX_REQUESTS_PER_DAY: u32 = 1_000;

/// An AI API that Monarch can call with the user's own API key.
///
/// Consumer subscriptions (Gemini app, Claude.ai, …) do not include API access; every provider
/// needs a separately created API key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    /// Google AI (Gemini API). Its free tier includes the Flash-Lite models.
    Google,
    /// Groq (OpenAI-compatible API). Its free plan includes `openai/gpt-oss-20b`.
    Groq,
    /// Anthropic (Claude API). Paid API usage.
    Anthropic,
}

impl AiProvider {
    pub const ALL: [Self; 3] = [Self::Google, Self::Groq, Self::Anthropic];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Groq => "groq",
            Self::Anthropic => "anthropic",
        }
    }

    #[must_use]
    pub fn from_wire(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == value)
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Google => "Google AI",
            Self::Groq => "Groq",
            Self::Anthropic => "Anthropic",
        }
    }

    /// A small, inexpensive model suited to short summaries. Users can choose another.
    #[must_use]
    pub const fn default_model(self) -> &'static str {
        match self {
            Self::Google => "gemini-3.5-flash-lite",
            Self::Groq => "openai/gpt-oss-20b",
            Self::Anthropic => "claude-haiku-5-5",
        }
    }
}

/// Model chosen for each provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProviderModels {
    pub google: String,
    pub groq: String,
    pub anthropic: String,
}

impl Default for ProviderModels {
    fn default() -> Self {
        Self {
            google: AiProvider::Google.default_model().to_owned(),
            groq: AiProvider::Groq.default_model().to_owned(),
            anthropic: AiProvider::Anthropic.default_model().to_owned(),
        }
    }
}

impl ProviderModels {
    #[must_use]
    pub fn get(&self, provider: AiProvider) -> &str {
        match provider {
            AiProvider::Google => &self.google,
            AiProvider::Groq => &self.groq,
            AiProvider::Anthropic => &self.anthropic,
        }
    }

    fn get_mut(&mut self, provider: AiProvider) -> &mut String {
        match provider {
            AiProvider::Google => &mut self.google,
            AiProvider::Groq => &mut self.groq,
            AiProvider::Anthropic => &mut self.anthropic,
        }
    }
}

/// Intelligence preferences, stored with the desktop settings.
///
/// AI is off by default. Analytics, observed-fact summaries and notification context are
/// local and always available.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct InsightPreferences {
    /// Send redacted activity facts to the selected provider for AI summaries.
    pub ai_enabled: bool,
    pub provider: AiProvider,
    pub models: ProviderModels,
    /// Also ask the AI for a one-line interpretation of important notifications.
    pub ai_notification_context: bool,
    /// Include redacted event descriptions (tool descriptions, file names) in what is sent.
    /// When off, only event kinds, tool names, outcomes and counts are sent.
    pub share_event_details: bool,
    pub requests_per_minute: u32,
    pub requests_per_day: u32,
}

impl Default for InsightPreferences {
    fn default() -> Self {
        Self {
            ai_enabled: false,
            provider: AiProvider::Google,
            models: ProviderModels::default(),
            ai_notification_context: false,
            share_event_details: true,
            requests_per_minute: 4,
            requests_per_day: 200,
        }
    }
}

impl InsightPreferences {
    /// Replaces invalid values with defaults and clamps limits.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        for provider in AiProvider::ALL {
            let model = self.models.get_mut(provider);
            let trimmed = model.trim().to_owned();
            *model = if is_valid_model_id(&trimmed) {
                trimmed
            } else {
                provider.default_model().to_owned()
            };
        }
        self.requests_per_minute = self.requests_per_minute.clamp(1, MAX_REQUESTS_PER_MINUTE);
        self.requests_per_day = self.requests_per_day.clamp(1, MAX_REQUESTS_PER_DAY);
        self
    }

    /// The model of the selected provider.
    #[must_use]
    pub fn model(&self) -> &str {
        self.models.get(self.provider)
    }
}

/// Model identifiers become part of request URLs (Google), so only a conservative character
/// set is accepted: ASCII letters, digits and `. _ - : /`, no `..`, not starting with `/`.
#[must_use]
pub fn is_valid_model_id(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= MAX_MODEL_LEN
        && !model.starts_with('/')
        && !model.contains("..")
        && !model.contains("//")
        && model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_is_off_by_default_and_prefers_a_free_tier_provider() {
        let prefs = InsightPreferences::default();
        assert!(!prefs.ai_enabled);
        assert!(!prefs.ai_notification_context);
        assert_eq!(prefs.provider, AiProvider::Google);
        assert_eq!(prefs.model(), "gemini-3.5-flash-lite");
    }

    #[test]
    fn wire_names_round_trip() {
        for provider in AiProvider::ALL {
            assert_eq!(AiProvider::from_wire(provider.as_str()), Some(provider));
            assert_eq!(
                serde_json::to_value(provider).expect("json"),
                provider.as_str()
            );
        }
        assert_eq!(AiProvider::from_wire("openai"), None);
    }

    #[test]
    fn validates_model_ids() {
        for ok in [
            "gemini-3.5-flash-lite",
            "openai/gpt-oss-20b",
            "claude-haiku-5-5",
            "models:v1",
        ] {
            assert!(is_valid_model_id(ok), "{ok}");
        }
        for bad in [
            "",
            "../v1/files",
            "/abs",
            "a b",
            "x?key=1",
            "a//b",
            "é",
            &"m".repeat(101),
        ] {
            assert!(!is_valid_model_id(bad), "{bad}");
        }
    }

    #[test]
    fn sanitizes_models_and_limits() {
        let prefs = InsightPreferences {
            models: ProviderModels {
                google: " gemini-3.8-flash ".into(),
                groq: "bad model".into(),
                anthropic: String::new(),
            },
            requests_per_minute: 0,
            requests_per_day: 50_000,
            ..InsightPreferences::default()
        }
        .sanitized();
        assert_eq!(prefs.models.google, "gemini-3.8-flash");
        assert_eq!(prefs.models.groq, "openai/gpt-oss-20b");
        assert_eq!(prefs.models.anthropic, "claude-haiku-5-5");
        assert_eq!(prefs.requests_per_minute, 1);
        assert_eq!(prefs.requests_per_day, MAX_REQUESTS_PER_DAY);
    }

    #[test]
    fn partial_documents_load_with_defaults() {
        let prefs: InsightPreferences =
            serde_json::from_str(r#"{"aiEnabled":true,"provider":"groq","unknown":1}"#)
                .expect("parse");
        assert!(prefs.ai_enabled);
        assert_eq!(prefs.provider, AiProvider::Groq);
        assert_eq!(prefs.requests_per_day, 200);
    }
}
