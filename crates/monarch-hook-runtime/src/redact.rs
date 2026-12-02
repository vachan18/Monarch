//! Removes secrets from the short texts Monarch stores and displays.
//!
//! Summaries are built from metadata (a tool description the agent wrote, a file name, a task
//! title), not from prompts or tool output, but those texts can still quote a credential, for
//! example `Run curl with token=…`. Every free-text part of a summary goes through
//! [`Redactor::redact`], which replaces:
//!
//! - the values of environment variables with sensitive names (`*_API_KEY`, `*TOKEN*`, …)
//!   present in the hook process, wherever they appear,
//! - `name=value` / `name: value` pairs whose name looks sensitive,
//! - the credential after `Bearer` / `Basic`, and user info in URLs (`https://user:pw@host`),
//! - well-known token formats (Anthropic/OpenAI `sk-…`, GitHub, GitLab, Slack, AWS, Google
//!   API keys, JWTs, PEM private keys),
//! - long random-looking strings (32+ characters mixing letters and digits).
//!
//! Redaction is deliberately aggressive: a hidden commit hash is a better failure than a
//! leaked key.

/// Replacement text for removed values.
pub const REDACTED: &str = "[REDACTED]";

/// Environment variable names containing one of these (case-insensitive) hold secrets.
const SENSITIVE_ENV_NAME_PARTS: [&str; 9] = [
    "KEY",
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "CREDENTIAL",
    "AUTH",
    "PRIVATE",
    "COOKIE",
];
/// Shorter environment values are too likely to match ordinary words.
const MIN_ENV_SECRET_LEN: usize = 8;

/// `name=value` keys containing one of these (lowercase) are treated as secrets.
const SENSITIVE_KEY_PARTS: [&str; 12] = [
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "apikey",
    "api_key",
    "api-key",
    "access_key",
    "auth",
    "credential",
    "private_key",
];

/// Prefixes of well-known credential formats, with the minimum total token length.
const TOKEN_PREFIXES: [(&str, usize); 14] = [
    ("sk-", 20),
    ("sk_live_", 16),
    ("sk_test_", 16),
    ("rk_live_", 16),
    ("ghp_", 20),
    ("gho_", 20),
    ("ghu_", 20),
    ("ghs_", 20),
    ("ghr_", 20),
    ("github_pat_", 20),
    ("glpat-", 20),
    ("xoxb-", 15),
    ("xoxp-", 15),
    ("AIza", 30),
];

/// Minimum length of a generic random-looking token.
const MIN_OPAQUE_TOKEN_LEN: usize = 32;

/// Redacts secrets from text. Cheap to build; holds the sensitive environment values to look
/// for.
#[derive(Clone, Default)]
pub struct Redactor {
    /// Longest first, so a value containing another is replaced whole.
    env_secrets: Vec<String>,
}

impl std::fmt::Debug for Redactor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Redactor")
            .field("env_secrets", &self.env_secrets.len())
            .finish()
    }
}

impl Redactor {
    /// Collects sensitive values from the process environment.
    #[must_use]
    pub fn from_env() -> Self {
        Self::from_vars(std::env::vars_os().filter_map(|(name, value)| {
            Some((name.into_string().ok()?, value.into_string().ok()?))
        }))
    }

    /// Collects sensitive values from `vars` (name, value pairs).
    #[must_use]
    pub fn from_vars(vars: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut env_secrets: Vec<String> = vars
            .into_iter()
            .filter(|(name, value)| {
                let name = name.to_ascii_uppercase();
                value.len() >= MIN_ENV_SECRET_LEN
                    && SENSITIVE_ENV_NAME_PARTS
                        .iter()
                        .any(|part| name.contains(part))
            })
            .map(|(_, value)| value)
            .collect();
        env_secrets.sort_by_key(|value| std::cmp::Reverse(value.len()));
        env_secrets.dedup();
        Self { env_secrets }
    }

    /// Returns `text` with secrets replaced by [`REDACTED`].
    #[must_use]
    pub fn redact(&self, text: &str) -> String {
        // A PEM block: nothing after the header is safe to show.
        let text = match text.find("-----BEGIN") {
            Some(start) => format!("{}{REDACTED}", &text[..start]),
            None => text.to_owned(),
        };
        let mut text = text;
        for secret in &self.env_secrets {
            if text.contains(secret.as_str()) {
                text = text.replace(secret.as_str(), REDACTED);
            }
        }
        redact_tokens(&text)
    }
}

/// Redacts whitespace-separated tokens, keeping the original separators.
fn redact_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut redact_next = false;
    let mut rest = text;
    while !rest.is_empty() {
        let space_len = rest.len() - rest.trim_start().len();
        out.push_str(&rest[..space_len]);
        rest = &rest[space_len..];
        let token_len = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if token_len == 0 {
            break;
        }
        let token = &rest[..token_len];
        rest = &rest[token_len..];

        if redact_next && !token.is_empty() {
            out.push_str(REDACTED);
            redact_next = false;
            continue;
        }
        let bare = trim_punctuation(token);
        if bare.eq_ignore_ascii_case("bearer") || bare.eq_ignore_ascii_case("basic") {
            redact_next = true;
            out.push_str(token);
            continue;
        }
        out.push_str(&redact_token(token));
    }
    out
}

fn trim_punctuation(token: &str) -> &str {
    token.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | ',' | ';' | '(' | ')' | '[' | ']'))
}

/// Redacts one token without whitespace.
fn redact_token(token: &str) -> String {
    // `key=value` or `key: value` (no space: `key:value`).
    if let Some(index) = token.find(['=', ':']) {
        let key = trim_punctuation(&token[..index]).to_ascii_lowercase();
        let value = &token[index + 1..];
        // `https://…` is a URL, not a `key:value` pair.
        if !value.starts_with("//") && is_sensitive_key(&key) && !value.is_empty() {
            return format!("{}{REDACTED}", &token[..=index]);
        }
    }
    if let Some(redacted) = redact_url_userinfo(token) {
        return redacted;
    }
    let bare = trim_punctuation(token);
    if is_known_token(bare) || is_jwt(bare) || is_opaque_token(bare) {
        return token.replace(bare, REDACTED);
    }
    token.to_owned()
}

fn is_sensitive_key(key: &str) -> bool {
    // Keys are identifiers; anything longer or with other characters is ordinary text.
    !key.is_empty()
        && key.len() <= 64
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && SENSITIVE_KEY_PARTS.iter().any(|part| key.contains(part))
}

/// `scheme://user:password@host/…` → `scheme://[REDACTED]@host/…`.
fn redact_url_userinfo(token: &str) -> Option<String> {
    let scheme_end = token.find("://")? + 3;
    let authority_end = token[scheme_end..]
        .find(['/', '?', '#'])
        .map_or(token.len(), |i| scheme_end + i);
    let at = token[scheme_end..authority_end].rfind('@')? + scheme_end;
    Some(format!(
        "{}{REDACTED}{}",
        &token[..scheme_end],
        &token[at..]
    ))
}

fn is_known_token(token: &str) -> bool {
    let prefixed = TOKEN_PREFIXES
        .iter()
        .any(|(prefix, min_len)| token.starts_with(prefix) && token.len() >= *min_len);
    // AWS access key ids: AKIA/ASIA + 16 uppercase letters or digits.
    let aws = token.len() == 20
        && (token.starts_with("AKIA") || token.starts_with("ASIA"))
        && token[4..]
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    prefixed || aws
}

fn is_jwt(token: &str) -> bool {
    token.starts_with("eyJ") && token.matches('.').count() == 2 && token.len() >= 20
}

/// A long run of token characters with both letters and digits, like an API key or hash.
fn is_opaque_token(token: &str) -> bool {
    token.len() >= MIN_OPAQUE_TOKEN_LEN
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '='))
        && token.chars().any(|c| c.is_ascii_digit())
        && token.chars().any(|c| c.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redact(text: &str) -> String {
        Redactor::default().redact(text)
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        for text in [
            "Run test suite",
            "Editing settings.rs",
            "Fetching docs.rs",
            "Key points: none",
            "https://example.com/path?q=1",
            "C:\\projects\\demo\\src\\components\\charts\\StackedBarChart.tsx",
            "author: someone",
        ] {
            assert_eq!(redact(text), text, "{text}");
        }
    }

    #[test]
    fn redacts_sensitive_pairs() {
        assert_eq!(
            redact("curl api_key=abc123def456 now"),
            "curl api_key=[REDACTED] now"
        );
        assert_eq!(redact("set PASSWORD:hunter22"), "set PASSWORD:[REDACTED]");
        assert_eq!(redact("--auth-token=xyzzy12345"), "--auth-token=[REDACTED]");
    }

    #[test]
    fn redacts_bearer_credentials_and_url_userinfo() {
        assert_eq!(
            redact("header Authorization: Bearer abc.def"),
            "header Authorization: Bearer [REDACTED]"
        );
        assert_eq!(
            redact("clone https://user:pw@github.com/org/repo"),
            "clone https://[REDACTED]@github.com/org/repo"
        );
    }

    #[test]
    fn redacts_known_token_formats() {
        // A JWT-shaped value assembled at runtime, so secret scanners do not flag the source.
        let jwt = [
            "eyJ",
            "hbGciOiJub25lIn0",
            ".",
            "eyJ",
            "zdWIiOiIxIn0",
            ".",
            "AAAA",
        ]
        .concat();
        let samples = [
            "sk-ant-api03-AAAAAAAAAAAAAAAAAAAA",
            "ghp_AAAAAAAAAAAAAAAAAAAAAAAA",
            "github_pat_11AAAAAAAAAAAAAAAAAA",
            "glpat-AAAAAAAAAAAAAAAAAAAA",
            "xoxb-1234-abcdefgh",
            "AKIAIOSFODNN7EXAMPLE",
            "AIzaSyAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            jwt.as_str(),
            "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0",
        ];
        for sample in samples {
            assert_eq!(
                redact(&format!("use \"{sample}\" here")),
                format!("use \"{REDACTED}\" here"),
                "{sample}"
            );
        }
    }

    #[test]
    fn redacts_private_keys() {
        assert_eq!(
            redact("write -----BEGIN RSA PRIVATE KEY----- MIIE..."),
            format!("write {REDACTED}")
        );
    }

    #[test]
    fn redacts_sensitive_environment_values() {
        let redactor = Redactor::from_vars([
            (
                "ANTHROPIC_API_KEY".to_owned(),
                "plain-looking-value".to_owned(),
            ),
            ("MY_TOKEN".to_owned(), "short".to_owned()),
            ("PATH".to_owned(), "C:\\Windows\\System32".to_owned()),
        ]);
        assert_eq!(
            redactor.redact("export plain-looking-value now"),
            format!("export {REDACTED} now")
        );
        // Too short to be matched safely, and not a sensitive name.
        assert_eq!(
            redactor.redact("short C:\\Windows\\System32"),
            "short C:\\Windows\\System32"
        );
        assert!(!format!("{redactor:?}").contains("plain-looking-value"));
    }

    #[test]
    fn keeps_whitespace_layout() {
        assert_eq!(redact("  a\tb  "), "  a\tb  ");
        assert_eq!(redact(""), "");
    }
}
