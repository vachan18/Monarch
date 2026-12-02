//! Request building and response parsing for each AI provider. No I/O: the HTTP call is made
//! by a [`crate::Transport`] supplied by the application.
//!
//! - Google AI (Gemini API): `POST /v1beta/models/{model}:generateContent`, `x-goog-api-key`.
//! - Groq (OpenAI-compatible): `POST /openai/v1/chat/completions`, `Authorization: Bearer`.
//! - Anthropic (Claude API): `POST /v1/messages`, `x-api-key`, `anthropic-version`.

use serde_json::{Value, json};

use crate::prefs::AiProvider;
use crate::prompt::Prompt;

/// Upper bound on generated tokens. Generous enough for reasoning models (whose reasoning
/// counts toward the limit); answers are shortened by [`Prompt::accept`] anyway.
pub const MAX_OUTPUT_TOKENS: u32 = 1_024;
/// Longest accepted response body.
pub const MAX_RESPONSE_BYTES: usize = 512 * 1024;
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// An HTTPS request to send. Header values may contain the API key: never log them.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: String,
}

impl std::fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpRequest")
            .field("url", &self.url)
            .field("headers", &"[hidden]")
            .finish_non_exhaustive()
    }
}

/// Why a provider gave no summary. Messages are safe to show and log: they never contain the
/// key or response bodies.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    #[error("{0} rejected the API key")]
    Unauthorized(&'static str),
    #[error("{0} rate or quota limit reached (HTTP 429); try again later")]
    RateLimited(&'static str),
    #[error("{0} needs billing or credits for this request (HTTP {1})")]
    Billing(&'static str, u16),
    #[error("{0} does not know this model (HTTP {1}); check the model name in Settings")]
    UnknownModel(&'static str, u16),
    #[error("{0} rejected the request (HTTP {1})")]
    Rejected(&'static str, u16),
    #[error("{0} is unavailable (HTTP {1}); try again later")]
    Unavailable(&'static str, u16),
    #[error("{0} declined to summarize this activity")]
    Blocked(&'static str),
    #[error("{0} returned no usable text")]
    Empty(&'static str),
    #[error("could not reach {0}: {1}")]
    Network(&'static str, String),
}

/// Builds the request for `provider`. `model` must be valid (see `is_valid_model_id`).
#[must_use]
pub fn build_request(
    provider: AiProvider,
    model: &str,
    api_key: &str,
    prompt: &Prompt,
) -> HttpRequest {
    match provider {
        AiProvider::Google => HttpRequest {
            url: format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            ),
            headers: vec![("x-goog-api-key", api_key.to_owned())],
            body: json!({
                "systemInstruction": { "parts": [{ "text": prompt.system }] },
                "contents": [{ "role": "user", "parts": [{ "text": prompt.user }] }],
                "generationConfig": { "temperature": 0.2, "maxOutputTokens": MAX_OUTPUT_TOKENS },
            })
            .to_string(),
        },
        AiProvider::Groq => {
            let mut body = json!({
                "model": model,
                "messages": [
                    { "role": "system", "content": prompt.system },
                    { "role": "user", "content": prompt.user },
                ],
                "temperature": 0.2,
                "max_completion_tokens": MAX_OUTPUT_TOKENS,
            });
            // GPT-OSS models reason before answering; keep that short. Other models do not
            // accept the parameter.
            if model.starts_with("openai/gpt-oss") {
                body["reasoning_effort"] = json!("low");
            }
            HttpRequest {
                url: "https://api.groq.com/openai/v1/chat/completions".to_owned(),
                headers: vec![("Authorization", format!("Bearer {api_key}"))],
                body: body.to_string(),
            }
        }
        AiProvider::Anthropic => HttpRequest {
            url: "https://api.anthropic.com/v1/messages".to_owned(),
            headers: vec![
                ("x-api-key", api_key.to_owned()),
                ("anthropic-version", ANTHROPIC_VERSION.to_owned()),
            ],
            body: json!({
                "model": model,
                "max_tokens": MAX_OUTPUT_TOKENS,
                "system": prompt.system,
                "messages": [{ "role": "user", "content": prompt.user }],
            })
            .to_string(),
        },
    }
}

/// Extracts the generated text from a response.
///
/// # Errors
///
/// Returns a [`ProviderError`] for error statuses, blocked or empty answers.
pub fn parse_response(
    provider: AiProvider,
    status: u16,
    body: &[u8],
) -> Result<String, ProviderError> {
    let name = provider.label();
    if status != 200 {
        return Err(status_error(provider, status, body));
    }
    let value: Value = serde_json::from_slice(body).map_err(|_| ProviderError::Empty(name))?;
    let text = match provider {
        AiProvider::Google => {
            let candidate = &value["candidates"][0];
            if candidate.is_null() && !value["promptFeedback"]["blockReason"].is_null() {
                return Err(ProviderError::Blocked(name));
            }
            if matches!(
                candidate["finishReason"].as_str(),
                Some("SAFETY" | "BLOCKLIST" | "PROHIBITED_CONTENT" | "SPII")
            ) {
                return Err(ProviderError::Blocked(name));
            }
            join_text(candidate["content"]["parts"].as_array(), |part| {
                // Thought summaries are not part of the answer.
                (part["thought"].as_bool() != Some(true))
                    .then(|| part["text"].as_str())
                    .flatten()
            })
        }
        AiProvider::Groq => value["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        AiProvider::Anthropic => {
            if value["stop_reason"].as_str() == Some("refusal") {
                return Err(ProviderError::Blocked(name));
            }
            join_text(value["content"].as_array(), |block| {
                (block["type"].as_str() == Some("text"))
                    .then(|| block["text"].as_str())
                    .flatten()
            })
        }
    };
    let text = text.trim().to_owned();
    if text.is_empty() {
        Err(ProviderError::Empty(name))
    } else {
        Ok(text)
    }
}

fn join_text(items: Option<&Vec<Value>>, text: impl Fn(&Value) -> Option<&str>) -> String {
    items
        .map(|items| items.iter().filter_map(text).collect::<Vec<_>>().join(""))
        .unwrap_or_default()
}

fn status_error(provider: AiProvider, status: u16, body: &[u8]) -> ProviderError {
    let name = provider.label();
    // Google answers an invalid key with HTTP 400 and reason API_KEY_INVALID. Only the
    // reason code is inspected; the body is never shown.
    let key_invalid = provider == AiProvider::Google
        && status == 400
        && String::from_utf8_lossy(body).contains("API_KEY_INVALID");
    match status {
        _ if key_invalid => ProviderError::Unauthorized(name),
        401 | 403 => ProviderError::Unauthorized(name),
        402 => ProviderError::Billing(name, status),
        404 => ProviderError::UnknownModel(name, status),
        429 => ProviderError::RateLimited(name),
        500..=599 => ProviderError::Unavailable(name, status),
        _ => ProviderError::Rejected(name, status),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::Length;

    fn prompt() -> Prompt {
        Prompt::new(
            "Summarize",
            &["1 recorded event.".to_owned()],
            &[],
            Length::Short,
        )
    }

    fn body(request: &HttpRequest) -> Value {
        serde_json::from_str(&request.body).expect("json body")
    }

    #[test]
    fn builds_google_requests() {
        let r = build_request(
            AiProvider::Google,
            "gemini-3.5-flash-lite",
            "AIzaKEY",
            &prompt(),
        );
        assert_eq!(
            r.url,
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.5-flash-lite:generateContent"
        );
        assert_eq!(r.headers, [("x-goog-api-key", "AIzaKEY".to_owned())]);
        assert!(!r.url.contains("AIzaKEY"), "the key never goes in the URL");
        let b = body(&r);
        assert!(
            b["systemInstruction"]["parts"][0]["text"]
                .as_str()
                .expect("system")
                .contains("Rules")
        );
        assert_eq!(b["contents"][0]["parts"][0]["text"], prompt().user);
        assert_eq!(b["generationConfig"]["maxOutputTokens"], MAX_OUTPUT_TOKENS);
    }

    #[test]
    fn builds_groq_requests() {
        let r = build_request(AiProvider::Groq, "openai/gpt-oss-20b", "gsk_x", &prompt());
        assert_eq!(r.url, "https://api.groq.com/openai/v1/chat/completions");
        assert_eq!(r.headers, [("Authorization", "Bearer gsk_x".to_owned())]);
        let b = body(&r);
        assert_eq!(b["model"], "openai/gpt-oss-20b");
        assert_eq!(b["messages"][0]["role"], "system");
        assert_eq!(b["messages"][1]["content"], prompt().user);
        assert_eq!(b["reasoning_effort"], "low");
        let llama = body(&build_request(
            AiProvider::Groq,
            "llama-3.1-8b-instant",
            "k",
            &prompt(),
        ));
        assert!(llama.get("reasoning_effort").is_none());
    }

    #[test]
    fn builds_anthropic_requests() {
        let r = build_request(
            AiProvider::Anthropic,
            "claude-haiku-5-5",
            "sk-ant-x",
            &prompt(),
        );
        assert_eq!(r.url, "https://api.anthropic.com/v1/messages");
        assert!(r.headers.contains(&("x-api-key", "sk-ant-x".to_owned())));
        assert!(
            r.headers
                .contains(&("anthropic-version", "2023-06-01".to_owned()))
        );
        let b = body(&r);
        assert_eq!(b["model"], "claude-haiku-5-5");
        assert_eq!(b["max_tokens"], MAX_OUTPUT_TOKENS);
        assert_eq!(b["messages"][0]["role"], "user");
        assert!(b["system"].as_str().expect("system").contains("Rules"));
    }

    #[test]
    fn debug_output_hides_the_key() {
        let r = build_request(AiProvider::Anthropic, "m", "sk-ant-secret", &prompt());
        assert!(!format!("{r:?}").contains("sk-ant-secret"));
    }

    #[test]
    fn parses_successful_responses() {
        let google = br#"{"candidates":[{"content":{"parts":[{"text":"thinking","thought":true},{"text":"Claude Code ran tests."}]},"finishReason":"STOP"}]}"#;
        assert_eq!(
            parse_response(AiProvider::Google, 200, google).as_deref(),
            Ok("Claude Code ran tests.")
        );
        let groq = br#"{"choices":[{"message":{"role":"assistant","content":" Edited files. ","reasoning":"..."}}]}"#;
        assert_eq!(
            parse_response(AiProvider::Groq, 200, groq).as_deref(),
            Ok("Edited files.")
        );
        let anthropic = br#"{"content":[{"type":"thinking","thinking":"x"},{"type":"text","text":"A summary."}],"stop_reason":"end_turn"}"#;
        assert_eq!(
            parse_response(AiProvider::Anthropic, 200, anthropic).as_deref(),
            Ok("A summary.")
        );
    }

    #[test]
    fn reports_blocked_and_empty_answers() {
        assert_eq!(
            parse_response(
                AiProvider::Google,
                200,
                br#"{"promptFeedback":{"blockReason":"SAFETY"}}"#
            ),
            Err(ProviderError::Blocked("Google AI"))
        );
        assert_eq!(
            parse_response(
                AiProvider::Anthropic,
                200,
                br#"{"content":[],"stop_reason":"refusal"}"#
            ),
            Err(ProviderError::Blocked("Anthropic"))
        );
        assert_eq!(
            parse_response(AiProvider::Groq, 200, br#"{"choices":[]}"#),
            Err(ProviderError::Empty("Groq"))
        );
        assert_eq!(
            parse_response(AiProvider::Groq, 200, b"<html>"),
            Err(ProviderError::Empty("Groq"))
        );
    }

    #[test]
    fn maps_error_statuses() {
        let err = |p, s, b: &[u8]| parse_response(p, s, b).expect_err("error");
        assert_eq!(
            err(
                AiProvider::Google,
                400,
                br#"{"error":{"details":[{"reason":"API_KEY_INVALID"}]}}"#
            ),
            ProviderError::Unauthorized("Google AI")
        );
        assert_eq!(
            err(AiProvider::Google, 400, b"{}"),
            ProviderError::Rejected("Google AI", 400)
        );
        assert_eq!(
            err(AiProvider::Groq, 401, b""),
            ProviderError::Unauthorized("Groq")
        );
        assert_eq!(
            err(AiProvider::Anthropic, 404, b""),
            ProviderError::UnknownModel("Anthropic", 404)
        );
        assert_eq!(
            err(AiProvider::Groq, 429, b""),
            ProviderError::RateLimited("Groq")
        );
        assert_eq!(
            err(AiProvider::Anthropic, 529, b""),
            ProviderError::Unavailable("Anthropic", 529)
        );
        assert!(
            !err(AiProvider::Groq, 401, b"sk-secret")
                .to_string()
                .contains("sk-secret")
        );
    }
}
