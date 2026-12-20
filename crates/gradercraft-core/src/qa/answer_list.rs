//! Answers written as a plain list, one question to a line:
//!
//! ```text
//! 1: H2O; Water
//! 2) B
//! 3a. 101
//! B 4: Paris | City of Light
//! ```
//!
//! Several accepted answers are separated by `;` or `|`, or by a comma and a
//! space when the line has neither. A line without a number adds to the
//! question above it until a blank line; lines starting with `#` are ignored.

use super::text::{quoted, splitlines, strip};
use regex::Regex;
use std::sync::LazyLock;

// The mark after the number is what makes a line a question: "2" alone is an
// answer.
static LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:q(?:uestion)?\s*)?([0-9]+)\s*\(?([a-z])?\)?\s*[.):\-]\s*(.*?)\s*$")
        .expect("a valid pattern")
});
/// A version's letter before the question: "B · 4", "B 4".
static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*([a-z])\s*(?:·|:|-)?\s+((?:q(?:uestion)?\s*)?[0-9].*)$")
        .expect("a valid pattern")
});
static COMMA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r",\s+").expect("a valid pattern"));

/// A line of the list that names a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListEntry {
    /// From 1.
    pub line: usize,
    /// As the answer form writes it: "3a", "B · 4".
    pub label: String,
    pub answers: Vec<String>,
}

fn split(answers: &str) -> Vec<String> {
    let parts: Vec<&str> = if answers.contains([';', '|']) {
        answers.split([';', '|']).collect()
    } else {
        COMMA.split(answers).collect()
    };
    parts
        .into_iter()
        .map(strip)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn entry(line: &str) -> Option<(String, Vec<String>)> {
    let read = |text: &str, version: Option<&str>| {
        let found = LINE.captures(text)?;
        let part = found.get(2).map_or("", |m| m.as_str()).to_lowercase();
        let mut label = format!("{}{part}", &found[1]);
        if let Some(version) = version {
            label = format!("{} · {label}", version.to_uppercase());
        }
        Some((label, split(&found[3])))
    };
    VERSION
        .captures(line)
        .and_then(|found| read(&found[2], Some(&found[1])))
        .or_else(|| read(line, None))
}

/// The list's questions with their answers, and what could not be read.
pub fn parse_answer_list(text: &str) -> (Vec<ListEntry>, Vec<String>) {
    let mut entries: Vec<ListEntry> = Vec::new();
    let mut problems = Vec::new();
    // Whether a line without a number adds to the last question.
    let mut open = false;
    for (index, raw) in splitlines(text).into_iter().enumerate() {
        let line = strip(raw);
        if line.is_empty() {
            open = false;
        } else if line.starts_with('#') {
        } else if let Some((label, answers)) = entry(line) {
            entries.push(ListEntry {
                line: index + 1,
                label,
                answers,
            });
            open = true;
        } else if let Some(last) = entries.last_mut().filter(|_| open) {
            last.answers.extend(split(line));
        } else {
            problems.push(format!(
                "line {}: {} is not 'question number: answer'",
                index + 1,
                quoted(line)
            ));
        }
    }
    for entry in entries.iter().filter(|entry| entry.answers.is_empty()) {
        problems.push(format!(
            "question {} has a number but no answer",
            entry.label
        ));
    }
    entries.retain(|entry| !entry.answers.is_empty());
    (entries, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_versions_and_continuations_are_read() {
        let (entries, problems) = parse_answer_list(
            "# key\n1: H2O; Water\n2) b\n3a. 1,000\nB 4: Paris | City of Light\n5. x\ny, z\n\nstray\n6:\n",
        );
        let read: Vec<(&str, Vec<&str>)> = entries
            .iter()
            .map(|e| {
                (
                    e.label.as_str(),
                    e.answers.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                ("1", vec!["H2O", "Water"]),
                ("2", vec!["b"]),
                ("3a", vec!["1,000"]),
                ("B · 4", vec!["Paris", "City of Light"]),
                ("5", vec!["x", "y", "z"]),
            ]
        );
        assert_eq!(
            problems,
            [
                "line 9: 'stray' is not 'question number: answer'",
                "question 6 has a number but no answer"
            ]
        );
    }
}
