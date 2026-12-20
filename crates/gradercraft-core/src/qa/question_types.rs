//! Question types and the True/False words.

use serde::{Deserialize, Serialize};

pub const TRUE_CHOICE_TEXT: &str = "True";
pub const FALSE_CHOICE_TEXT: &str = "False";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionType {
    FreeResponse,
    MultipleChoice,
    MultipleAnswer,
    Numeric,
}

impl QuestionType {
    /// The name the API and the answer key use.
    pub fn as_str(self) -> &'static str {
        match self {
            QuestionType::FreeResponse => "free_response",
            QuestionType::MultipleChoice => "multiple_choice",
            QuestionType::MultipleAnswer => "multiple_answer",
            QuestionType::Numeric => "numeric",
        }
    }
}

const TRUE_TOKENS: [&str; 4] = ["true", "t", "yes", "y"];
const FALSE_TOKENS: [&str; 4] = ["false", "f", "no", "n"];

/// `Some(true)` for "True", "yes", "1"; `Some(false)` for "False", "no", "0".
pub fn normalize_boolean(text: &str) -> Option<bool> {
    use super::text::strip;
    let cleaned = strip(strip(text).trim_matches(['.', ')', ':', '(', ','])).to_lowercase();
    if cleaned.is_empty() {
        return None;
    }
    if TRUE_TOKENS.contains(&cleaned.as_str()) || cleaned == "1" {
        return Some(true);
    }
    if FALSE_TOKENS.contains(&cleaned.as_str()) || cleaned == "0" {
        return Some(false);
    }
    None
}

pub fn is_boolean_answer(text: &str) -> bool {
    let lowered = super::text::strip(text).to_lowercase();
    TRUE_TOKENS.contains(&lowered.as_str()) || FALSE_TOKENS.contains(&lowered.as_str())
}

/// "q3b" becomes "Question 3b"; anything else is returned as it is.
pub fn humanize_question_label(question_id: &str) -> String {
    let stripped = super::text::strip(question_id);
    let mut chars = stripped.chars();
    if matches!(chars.next(), Some('Q' | 'q')) {
        let rest = chars.as_str();
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        let tail = &rest[digits..];
        if digits > 0 && tail.chars().all(|c| c.is_ascii_alphabetic()) {
            return format!("Question {rest}");
        }
    }
    question_id.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn booleans_are_normalized() {
        assert_eq!(normalize_boolean("True"), Some(true));
        assert_eq!(normalize_boolean(" (f). "), Some(false));
        assert_eq!(normalize_boolean("1"), Some(true));
        assert_eq!(normalize_boolean("maybe"), None);
        assert_eq!(normalize_boolean(""), None);
        assert!(is_boolean_answer(" Yes "));
        assert!(!is_boolean_answer("1"));
    }

    #[test]
    fn question_labels_are_humanized() {
        assert_eq!(humanize_question_label("q3b"), "Question 3b");
        assert_eq!(humanize_question_label("Q12"), "Question 12");
        assert_eq!(humanize_question_label("bonus"), "bonus");
        assert_eq!(humanize_question_label("q"), "q");
    }
}
