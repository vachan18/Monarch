//! Prepares event text for summaries and, above all, for anything sent to an AI provider.
//!
//! Event summaries are already redacted by the agent adapters, but they may come from older
//! versions or other sources, so everything is redacted again here:
//!
//! - secrets (via the shared [`Redactor`]: key/value secrets, bearer tokens, known token
//!   formats, long random strings, sensitive environment values of this process),
//! - absolute paths, which usually contain the user name, are reduced to their last component,
//! - URLs are reduced to their host, e-mail addresses are removed,
//! - whitespace and control characters are collapsed and the length is bounded.

use monarch_hook_runtime::redact::Redactor;

/// Replacement for removed e-mail addresses.
pub const EMAIL: &str = "[email]";

/// Redacts and shortens free text. Cheap to share.
#[derive(Debug)]
pub struct Sanitizer {
    redactor: Redactor,
}

impl Default for Sanitizer {
    fn default() -> Self {
        Self::from_env()
    }
}

impl Sanitizer {
    /// Also redacts the values of sensitive environment variables of this process.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            redactor: Redactor::from_env(),
        }
    }

    /// Pattern-based redaction only (tests).
    #[must_use]
    pub fn without_env() -> Self {
        Self {
            redactor: Redactor::from_vars(std::iter::empty()),
        }
    }

    /// Redacted, single-line text of at most `max_chars` characters.
    #[must_use]
    pub fn text(&self, text: &str, max_chars: usize) -> String {
        let redacted = self.redactor.redact(text);
        let words: Vec<String> = redacted
            .split(|c: char| c.is_whitespace() || c.is_control())
            .filter(|word| !word.is_empty())
            .map(scrub_word)
            .collect();
        truncate(&words.join(" "), max_chars)
    }
}

/// The last component of an absolute path, the host of a URL, or the word unchanged.
fn scrub_word(word: &str) -> String {
    let start = word
        .find(|c: char| !matches!(c, '"' | '\'' | '(' | '[' | '`' | '<'))
        .unwrap_or(word.len());
    let end = word
        .rfind(|c: char| {
            !matches!(
                c,
                '"' | '\'' | ')' | ']' | '`' | '>' | ',' | ';' | ':' | '.'
            )
        })
        .map_or(start, |i| {
            i + word[i..].chars().next().map_or(1, char::len_utf8)
        });
    if start >= end {
        return word.to_owned();
    }
    let (prefix, core, suffix) = (&word[..start], &word[start..end], &word[end..]);
    let replaced = if let Some(rest) = core
        .strip_prefix("https://")
        .or_else(|| core.strip_prefix("http://"))
    {
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        // Drop credentials in `user:pw@host` (the redactor removes them too).
        host.rsplit('@').next().unwrap_or_default().to_owned()
    } else if is_email(core) {
        EMAIL.to_owned()
    } else if is_absolute_path(core) {
        core.rsplit(['\\', '/'])
            .find(|part| !part.is_empty())
            .unwrap_or_default()
            .to_owned()
    } else {
        return word.to_owned();
    };
    format!("{prefix}{replaced}{suffix}")
}

fn is_absolute_path(word: &str) -> bool {
    let bytes = word.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    let unc = word.starts_with("\\\\");
    let unix = (word.starts_with('/') || word.starts_with("~/")) && word[1..].contains('/');
    drive || unc || unix
}

fn is_email(word: &str) -> bool {
    let Some((local, domain)) = word.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
}

/// At most `max_chars` characters, ending with `…` when shortened.
#[must_use]
pub fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.truncate(out.trim_end().len());
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(text: &str) -> String {
        Sanitizer::without_env().text(text, 200)
    }

    #[test]
    fn reduces_absolute_paths_to_file_names() {
        assert_eq!(
            clean("Edit C:\\Users\\alice\\work\\api\\src\\auth.ts"),
            "Edit auth.ts"
        );
        assert_eq!(
            clean("Read \"/home/alice/api/README.md\"."),
            "Read \"README.md\"."
        );
        assert_eq!(clean("open ~/projects/x/main.rs"), "open main.rs");
        assert_eq!(
            clean("share \\\\server\\team\\notes.txt"),
            "share notes.txt"
        );
        assert_eq!(
            clean("Edit src/auth/middleware.ts"),
            "Edit src/auth/middleware.ts",
            "relative paths carry no user name and stay useful"
        );
        assert_eq!(clean("ratio 3/4 done"), "ratio 3/4 done");
    }

    #[test]
    fn reduces_urls_and_removes_emails() {
        assert_eq!(
            clean("Fetch https://api.example.com/v1/users?id=5 now"),
            "Fetch api.example.com now"
        );
        assert_eq!(
            clean("Mail alice.smith+dev@example.org about it"),
            "Mail [email] about it"
        );
        assert_eq!(clean("npm i @types/node"), "npm i @types/node");
    }

    #[test]
    fn redacts_secrets_and_collapses_whitespace() {
        let out = clean("Run curl -H 'Authorization: Bearer abcdefghijklmnop123456'\n\tnow");
        assert!(!out.contains("abcdefghijklmnop123456"), "{out}");
        assert!(!out.contains('\n'));
        let out = clean("deploy with token=hunter2hunter2");
        assert!(!out.contains("hunter2"), "{out}");
        let out = clean("key sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
        assert!(!out.contains("AAAAAAAA"), "{out}");
    }

    #[test]
    fn bounds_length() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
        assert_eq!(
            Sanitizer::without_env()
                .text(&"word ".repeat(100), 20)
                .chars()
                .count(),
            20
        );
    }
}
