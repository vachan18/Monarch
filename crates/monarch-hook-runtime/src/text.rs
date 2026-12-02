//! Bounded, single-line text helpers shared by the connector mappings.

use monarch_events::MAX_SUMMARY_LEN;

use crate::redact::Redactor;

/// Summaries are short labels for the timeline and widget.
pub const MAX_SUMMARY_CHARS: usize = 160;
/// Free-text parts inside a summary (a description, a task title) are shorter still.
pub const MAX_DETAIL_CHARS: usize = 120;

/// A trimmed single-line value that fits `max_bytes`, or `None`.
#[must_use]
pub fn single_line(value: &str, max_bytes: usize) -> Option<String> {
    let value = value.trim();
    (!value.is_empty() && value.len() <= max_bytes && !value.chars().any(char::is_control))
        .then(|| value.to_owned())
}

/// Truncates to `max` characters (and [`MAX_SUMMARY_LEN`] bytes), ending with `…`.
#[must_use]
pub fn truncate_chars(text: &str, max: usize) -> String {
    let fits = text.chars().count() <= max && text.len() <= MAX_SUMMARY_LEN;
    if fits {
        return text.to_owned();
    }
    let mut out = String::new();
    for c in text.chars().take(max.saturating_sub(1)) {
        if out.len() + c.len_utf8() + '…'.len_utf8() > MAX_SUMMARY_LEN {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

/// Redacted, single-line free text of at most [`MAX_DETAIL_CHARS`]; `None` if nothing remains.
#[must_use]
pub fn detail(text: &str, redactor: &Redactor) -> Option<String> {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let redacted = redactor.redact(flat.trim());
    let collapsed = redacted.split_whitespace().collect::<Vec<_>>().join(" ");
    (!collapsed.is_empty()).then(|| truncate_chars(&collapsed, MAX_DETAIL_CHARS))
}

/// The last component of a Windows or Unix path.
#[must_use]
pub fn file_name(path: &str) -> Option<String> {
    let name = path.rsplit(['\\', '/']).next()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The host of an `http(s)` URL, without user info or port.
#[must_use]
pub fn url_host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = match host_port.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => host_port,
    };
    let valid = !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '[' | ']' | ':'));
    valid.then(|| host.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(file_name("C:\\a\\b.rs").as_deref(), Some("b.rs"));
        assert_eq!(file_name("/a/b/").as_deref(), None);
        assert_eq!(url_host("http://[::1]:8080/x").as_deref(), Some("[::1]"));
        assert_eq!(url_host("not a url"), None);
        assert_eq!(truncate_chars("héllo", 3), "hé…");
        assert_eq!(single_line("  a  ", 10).as_deref(), Some("a"));
        assert_eq!(single_line("a\nb", 10), None);
        assert_eq!(single_line("abc", 2), None);
    }

    #[test]
    fn detail_redacts_flattens_and_bounds() {
        let text = format!("Call API with\ntoken=abcdef123456 {}", "x".repeat(500));
        let out = detail(&text, &Redactor::default()).expect("detail");
        assert!(out.starts_with("Call API with token=[REDACTED] x"), "{out}");
        assert!(out.ends_with('…'));
        assert_eq!(out.chars().count(), MAX_DETAIL_CHARS);
        assert_eq!(detail(" \n\t ", &Redactor::default()), None);
    }
}
