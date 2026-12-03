//! What is sent to an AI provider, and how its answer is checked.
//!
//! The input is only sanitized observed facts (counts, tool names, outcomes and, if the user
//! allows it, redacted one-line event descriptions). Never source code, prompts, tool output
//! or full paths: Monarch does not record them in the first place.

use crate::sanitize::truncate;

/// Bump when the instructions change, so cached summaries are not reused.
pub const PROMPT_VERSION: &str = "monarch-summary-v1";
/// Most event lines sent.
pub const MAX_EVENT_LINES: usize = 60;
/// Longest event line sent, in characters.
pub const MAX_EVENT_LINE_CHARS: usize = 160;
/// Longest accepted answer, in characters.
pub const MAX_OUTPUT_CHARS: usize = 700;

/// How long the answer should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Length {
    /// One sentence (notification context).
    Sentence,
    /// Two to four sentences (session, project, error and activity summaries).
    Short,
    /// Up to six sentences (daily report).
    Report,
}

impl Length {
    const fn max_sentences(self) -> usize {
        match self {
            Self::Sentence => 1,
            Self::Short => 4,
            Self::Report => 6,
        }
    }

    const fn instruction(self) -> &'static str {
        match self {
            Self::Sentence => "Answer with exactly one sentence of at most 30 words.",
            Self::Short => "Answer with two to four sentences.",
            Self::Report => "Answer with at most six sentences.",
        }
    }
}

/// A provider-independent request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub system: String,
    pub user: String,
    pub length: Length,
}

impl Prompt {
    /// `task` says what to summarize, e.g. "Summarize this Claude Code session".
    #[must_use]
    pub fn new(task: &str, observed: &[String], events: &[String], length: Length) -> Self {
        let system = format!(
            "You write brief activity summaries for a developer who monitors AI coding agents \
             (Claude Code, Google Antigravity, VS Code). Rules:\n\
             - Use only the facts provided. Do not guess intentions, code contents or causes \
               that the facts do not state.\n\
             - Never state percentages, progress estimates or how complete a task is unless \
               that exact number appears in the facts.\n\
             - If the facts are too thin to summarize, say so in one sentence.\n\
             - Past tense, plain prose, no markdown, no lists, no headings.\n\
             - Do not repeat file paths, secrets or personal data.\n\
             Example style: \"Claude Code modified the authentication middleware, added request \
             validation and started integration tests.\"\n\
             {}",
            length.instruction()
        );
        let mut user = format!("{task}.\n\nObserved facts:\n");
        for line in observed {
            user.push_str("- ");
            user.push_str(line);
            user.push('\n');
        }
        let skip = events.len().saturating_sub(MAX_EVENT_LINES);
        if !events.is_empty() {
            user.push_str("\nEvents, oldest first");
            if skip > 0 {
                user.push_str(&format!(" (latest {MAX_EVENT_LINES} of {})", events.len()));
            }
            user.push_str(":\n");
            for line in &events[skip..] {
                user.push_str("- ");
                user.push_str(&truncate(line, MAX_EVENT_LINE_CHARS));
                user.push('\n');
            }
        }
        Self {
            system,
            user,
            length,
        }
    }

    /// Identifies this exact input (with provider and model) for the summary cache.
    #[must_use]
    pub fn hash(&self, provider: &str, model: &str) -> String {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for part in [PROMPT_VERSION, provider, model, &self.system, &self.user] {
            for byte in part.bytes().chain(std::iter::once(0)) {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
        }
        format!("{hash:016x}")
    }

    /// Cleans the model's answer: plain single paragraph, bounded length, and no sentence with
    /// a percentage that does not appear in the input. `None` if nothing usable remains.
    #[must_use]
    pub fn accept(&self, answer: &str) -> Option<String> {
        let text: String = answer
            .lines()
            .map(|line| {
                line.trim()
                    .trim_start_matches(['#', '>', '*', '-', '•'])
                    .trim()
            })
            .filter(|line| !line.is_empty() && !line.starts_with("```"))
            .collect::<Vec<_>>()
            .join(" ")
            .replace("**", "")
            .replace('`', "");
        let allowed = percentages(&self.user);
        let sentences: Vec<&str> = split_sentences(&text)
            .into_iter()
            .filter(|sentence| {
                percentages(sentence)
                    .iter()
                    .all(|value| allowed.contains(value))
            })
            .take(self.length.max_sentences())
            .collect();
        let out = truncate(sentences.join(" ").trim(), MAX_OUTPUT_CHARS);
        (!out.is_empty()).then_some(out)
    }
}

/// Numbers written as percentages (`45%`, `45 %`, `45 percent`).
fn percentages(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let chars: Vec<char> = lower.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let number: String = chars[start..i].iter().collect();
            let rest: String = chars[i..].iter().collect();
            let rest = rest.trim_start();
            if rest.starts_with('%') || rest.starts_with("percent") {
                found.push(number.trim_end_matches('.').to_owned());
            }
        } else {
            i += 1;
        }
    }
    found
}

fn split_sentences(text: &str) -> Vec<&str> {
    let mut sentences = Vec::new();
    let mut start = 0;
    let bytes = text.as_bytes();
    for (i, c) in text.char_indices() {
        let end = i + c.len_utf8();
        let boundary = matches!(c, '.' | '!' | '?')
            && (end == text.len() || bytes.get(end) == Some(&b' '))
            // Keep decimals ("1.5") and file extensions ("auth.ts") inside a sentence.
            && !(c == '.' && bytes.get(end).is_some_and(u8::is_ascii_alphanumeric));
        if boundary {
            let sentence = text[start..end].trim();
            if !sentence.is_empty() {
                sentences.push(sentence);
            }
            start = end;
        }
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        sentences.push(tail);
    }
    sentences
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(observed: &[&str]) -> Prompt {
        Prompt::new(
            "Summarize this session",
            &observed.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(),
            &["Edit succeeded: auth.ts".to_owned()],
            Length::Short,
        )
    }

    #[test]
    fn includes_facts_and_rules_only() {
        let p = prompt(&["3 recorded events from Claude Code (3)."]);
        assert!(p.user.starts_with("Summarize this session."));
        assert!(p.user.contains("- 3 recorded events"));
        assert!(p.user.contains("- Edit succeeded: auth.ts"));
        assert!(p.system.contains("Never state percentages"));
        assert!(p.system.contains("two to four sentences"));
    }

    #[test]
    fn sends_only_the_latest_event_lines() {
        let events: Vec<String> = (0..100).map(|n| format!("event {n}")).collect();
        let p = Prompt::new("Summarize", &[], &events, Length::Report);
        assert!(p.user.contains("(latest 60 of 100)"));
        assert!(!p.user.contains("- event 39\n"));
        assert!(p.user.contains("- event 40\n"));
        assert!(p.user.contains("- event 99\n"));
    }

    #[test]
    fn hash_changes_with_input_provider_and_model() {
        let a = prompt(&["a"]);
        let b = prompt(&["b"]);
        assert_eq!(a.hash("google", "m"), a.hash("google", "m"));
        assert_ne!(a.hash("google", "m"), b.hash("google", "m"));
        assert_ne!(a.hash("google", "m"), a.hash("groq", "m"));
        assert_ne!(a.hash("google", "m"), a.hash("google", "n"));
        assert_eq!(a.hash("google", "m").len(), 16);
    }

    #[test]
    fn drops_invented_percentages() {
        let p = prompt(&["Tool steps: 8 completed, 2 failed."]);
        assert_eq!(
            p.accept("Claude Code edited auth.ts. The task is about 80% complete. Tests failed.")
                .as_deref(),
            Some("Claude Code edited auth.ts. Tests failed.")
        );
        assert_eq!(
            p.accept("Progress is 50 percent.").as_deref(),
            None,
            "nothing usable remains"
        );
        // A percentage that is in the facts may be repeated.
        let p = prompt(&["Coverage report: 75% lines."]);
        assert_eq!(
            p.accept("Coverage was 75%.").as_deref(),
            Some("Coverage was 75%.")
        );
    }

    #[test]
    fn strips_markdown_and_bounds_sentences() {
        let p = Prompt::new("x", &[], &[], Length::Sentence);
        assert_eq!(
            p.accept("## Summary\n- **Claude Code** ran `npm test`.\n- It failed.")
                .as_deref(),
            Some("Summary Claude Code ran npm test.")
        );
        let p = prompt(&[]);
        assert_eq!(
            p.accept("Version 1.5 shipped. A. B. C. D. E.").as_deref(),
            Some("Version 1.5 shipped. A. B. C.")
        );
        assert_eq!(p.accept("   \n```\n```"), None);
    }

    #[test]
    fn finds_percentages() {
        assert_eq!(
            percentages("80% and 12.5 % and 3 percent, 4 items"),
            ["80", "12.5", "3"]
        );
    }
}
