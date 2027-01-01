//! The answers of an answer key, as a form to fill in.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use super::editing::QuestionEdit;
use super::model::{QaChoice, QaDocument, QaQuestion};
use super::parse::parse_qa_markdown;
use super::points::Points;
use super::text::{splitlines, strip};

/// An option a draft kept as a line of the question's text: "A) Sodium".
static OPTION_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-Z])\)\s+(.+?)\s*$").expect("a valid pattern"));

/// One question (or part) of the key that takes an answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnswerField {
    /// Where the question starts in the file: what an edit is addressed to.
    pub source_line: Option<usize>,
    /// "1", "3a", and "B · 1" in a key with versions.
    pub label: String,
    pub prompt: String,
    pub points: Points,
    /// (letter, text) when the question is multiple choice, else empty.
    pub choices: Vec<(String, String)>,
    /// The accepted answers; for multiple choice, the correct letters.
    pub answers: Vec<String>,
    /// The choices are still lines of the prompt (a draft's way of keeping
    /// them): saving a correct one makes them real choices.
    pub choices_in_prompt: bool,
    /// The question's id ("q1", "q3a").
    pub key: String,
    /// Its version, "" without versions.
    pub version: String,
    /// An answer image or code answers it too, though it is not text to type.
    /// Never set on a choice question: only a correct letter answers that.
    pub shown_answer: bool,
}

/// (the question's own text, its options) for a prompt that ends in
/// "A) … B) …" lines; no options when it does not.
fn options_in_prompt(prompt: &str) -> (String, Vec<(String, String)>) {
    let mut lines = splitlines(prompt);
    let mut options: Vec<(String, String)> = Vec::new();
    while let Some(last) = lines.last() {
        let Some(found) = OPTION_LINE.captures(last) else {
            break;
        };
        options.insert(0, (found[1].to_string(), found[2].to_string()));
        lines.pop();
    }
    let in_order = options
        .iter()
        .enumerate()
        .all(|(index, (letter, _))| *letter == char::from(b'A' + index as u8).to_string());
    if options.len() < 2 || !in_order {
        return (prompt.to_string(), Vec::new());
    }
    (strip(&lines.join("\n")).to_string(), options)
}

fn versions(document: &QaDocument) -> Vec<(String, &Vec<QaQuestion>)> {
    if document.version_questions.is_empty() {
        vec![(String::new(), &document.questions)]
    } else {
        document
            .version_questions
            .iter()
            .map(|(name, questions)| (name.clone(), questions))
            .collect()
    }
}

/// Every question (or part) of the key that takes an answer, in order.
pub fn answer_fields(markdown: &str) -> Result<Vec<AnswerField>, super::QaParseError> {
    let document = parse_qa_markdown(markdown)?;
    let mut fields = Vec::new();
    for (version, questions) in versions(&document) {
        for (number, question) in questions.iter().enumerate() {
            let number = number + 1;
            let has_parts = !question.subquestions.is_empty();
            let parts = if has_parts {
                question.subquestions.len()
            } else {
                1
            };
            for index in 0..parts {
                let mut label = number.to_string();
                // The pieces of a part or of the question itself.
                let (id, prompt, points, line, choices, correct, correct_one, answers, shown) =
                    if has_parts {
                        let item = &question.subquestions[index];
                        let letter = item
                            .label
                            .clone()
                            .filter(|l| !l.is_empty())
                            .unwrap_or_else(|| char::from(b'a' + (index % 26) as u8).to_string());
                        label.push_str(&letter.to_lowercase());
                        (
                            &item.id,
                            &item.prompt,
                            item.points,
                            item.source_line.0,
                            &item.choices,
                            &item.correct_choice_labels,
                            &item.correct_choice_label,
                            &item.answers,
                            !item.answer_images.is_empty() || item.answer_code.is_some(),
                        )
                    } else {
                        (
                            &question.id,
                            &question.prompt,
                            question.points,
                            question.source_line.0,
                            &question.choices,
                            &question.correct_choice_labels,
                            &question.correct_choice_label,
                            &question.answers,
                            !question.answer_images.is_empty() || question.answer_code.is_some(),
                        )
                    };
                if !version.is_empty() {
                    label = format!("{version} · {label}");
                }
                let mut prompt = prompt.clone();
                let mut options: Vec<(String, String)> = choices
                    .iter()
                    .map(|c| (c.label.clone(), c.text.clone()))
                    .collect();
                let mut choices_in_prompt = false;
                let accepted: Vec<String> = if !options.is_empty() {
                    if !correct.is_empty() {
                        correct.clone()
                    } else {
                        correct_one.iter().cloned().collect()
                    }
                } else {
                    let accepted = answers.clone();
                    if accepted.is_empty() {
                        let (text, found) = options_in_prompt(&prompt);
                        prompt = text;
                        choices_in_prompt = !found.is_empty();
                        options = found;
                    }
                    accepted
                };
                let shown_answer = shown && options.is_empty();
                fields.push(AnswerField {
                    source_line: line,
                    key: id.clone(),
                    version: version.clone(),
                    label,
                    prompt,
                    points,
                    choices: options,
                    answers: accepted,
                    choices_in_prompt,
                    shown_answer,
                });
            }
        }
    }
    Ok(fields)
}

/// Answers as they are stored: trimmed, blanks dropped, and, for a
/// multiple-choice question, capital letters that are among its options.
pub fn clean_answers(field: &AnswerField, given: &[String]) -> Result<Vec<String>, String> {
    let wanted: Vec<String> = given
        .iter()
        .map(|value| strip(value))
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect();
    if field.choices.is_empty() {
        return Ok(wanted);
    }
    let wanted: Vec<String> = wanted.iter().map(|value| value.to_uppercase()).collect();
    let unknown: Vec<&str> = wanted
        .iter()
        .filter(|value| !field.choices.iter().any(|(letter, _)| letter == *value))
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "Question {} has no option {}.",
            field.label,
            unknown.join(", ")
        ));
    }
    Ok(wanted)
}

/// The edit that gives `original` (the parsed question behind `field`) these
/// answers; `None` when it already has them.
pub fn answer_edit(
    field: &AnswerField,
    original: super::QaItem<'_>,
    given: &[String],
) -> Result<Option<QuestionEdit>, String> {
    let wanted = clean_answers(field, given)?;
    if wanted == field.answers {
        return Ok(None);
    }
    let line = field.source_line.map_or(-1, |line| line as i64);
    if field.choices_in_prompt {
        if wanted.is_empty() {
            return Ok(None);
        }
        // The draft's option lines become real choices now one is correct.
        return Ok(Some(QuestionEdit {
            source_line: line,
            prompt: field.prompt.clone(),
            points: original.points(),
            answers: Vec::new(),
            rubric: original.rubric().to_vec(),
            choices: Some(
                field
                    .choices
                    .iter()
                    .map(|(label, text)| QaChoice {
                        label: label.clone(),
                        text: text.clone(),
                    })
                    .collect(),
            ),
            correct_choice_labels: Some(wanted),
            ..QuestionEdit::default()
        }));
    }
    let multiple_choice = !field.choices.is_empty();
    Ok(Some(QuestionEdit {
        source_line: line,
        prompt: original.prompt().to_string(),
        points: original.points(),
        answers: if multiple_choice {
            Vec::new()
        } else {
            wanted.clone()
        },
        rubric: original.rubric().to_vec(),
        correct_choice_labels: multiple_choice.then_some(wanted),
        ..QuestionEdit::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "---\ntitle: T\n---\n\n- (2 points) Name a metal.\n  - **Correct**\n    - iron\n\n- (4 points) Parts.\n  - (2 points) Name a gas.\n  - (2 points) Pick one.\n    - **Choices**\n      - A) Sodium\n      - B) Chlorine\n    - **Correct**\n      - b\n";

    #[test]
    fn options_that_end_a_prompt_are_found() {
        let (text, options) = options_in_prompt("Which?\nA) Sodium\nB) Chlorine");
        assert_eq!(text, "Which?");
        assert_eq!(options.len(), 2);
        assert_eq!(options[1], ("B".to_string(), "Chlorine".to_string()));
        // Out of order, or a single option, is not a list of options.
        assert!(options_in_prompt("x\nB) one\nC) two").1.is_empty());
        assert!(options_in_prompt("x\nA) only").1.is_empty());
    }

    #[test]
    fn every_question_and_part_is_a_field() {
        let fields = answer_fields(KEY).unwrap();
        let labels: Vec<&str> = fields.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(labels, ["1", "2a", "2b"]);
        assert_eq!(fields[0].answers, vec!["iron".to_string()]);
        assert_eq!(fields[0].key, "q1");
        assert_eq!(fields[1].key, "q2a");
        assert!(fields[1].answers.is_empty());
        assert_eq!(fields[2].points.value(), 2.0);
        // A multiple-choice part lists its options and its correct letter.
        assert_eq!(
            fields[2].choices[1],
            ("B".to_string(), "Chlorine".to_string())
        );
        assert_eq!(fields[2].answers, vec!["B".to_string()]);
        assert!(!fields[2].choices_in_prompt);
    }

    #[test]
    fn a_versioned_key_prefixes_its_labels_with_the_version() {
        let key = "---\ntitle: T\n---\n\n## Version A\n\n- (1 point) One\n\n## Version B\n\n- (1 point) Uno\n";
        let fields = answer_fields(key).unwrap();
        let labels: Vec<(&str, &str)> = fields
            .iter()
            .map(|f| (f.version.as_str(), f.label.as_str()))
            .collect();
        assert_eq!(labels, [("A", "A · 1"), ("B", "B · 1")]);
    }

    #[test]
    fn cleaning_answers_checks_multiple_choice_letters() {
        let field = AnswerField {
            source_line: Some(1),
            label: "2".into(),
            prompt: String::new(),
            points: Points::ZERO,
            choices: vec![("A".into(), "x".into()), ("B".into(), "y".into())],
            answers: vec![],
            choices_in_prompt: false,
            key: "q2".into(),
            version: String::new(),
            shown_answer: false,
        };
        assert_eq!(
            clean_answers(&field, &[" b ".into(), "".into()]).unwrap(),
            vec!["B".to_string()]
        );
        assert_eq!(
            clean_answers(&field, &["C".into()]).unwrap_err(),
            "Question 2 has no option C."
        );
    }

    #[test]
    fn an_open_choice_question_takes_its_answer_later() {
        use crate::qa::{edit_qa_markdown, find_qa_question};
        let key = super::super::tests::OPEN_CHOICES;
        let fields = answer_fields(key).unwrap();
        assert_eq!(fields.len(), 4);
        for field in &fields {
            assert!(field.answers.is_empty() && !field.choices.is_empty());
            let document = parse_qa_markdown(key).unwrap();
            let item = find_qa_question(&document, &field.key, None).unwrap();
            assert_eq!(answer_edit(field, item, &[]).unwrap(), None);
            let edit = answer_edit(field, item, &["b".into()]).unwrap().unwrap();
            let after = edit_qa_markdown(key, &[edit], None).unwrap();
            let after = answer_fields(&after).unwrap();
            let now = after.iter().find(|other| other.key == field.key).unwrap();
            assert_eq!(now.answers, ["B"]);
        }
        // A picture of the answer does not say which choice is correct.
        let pictured = "- (1 points) Q\n  - **Choices**\n    - A) 1\n    - B) 2\n  - **Answer image**\n    - ![a](assets/a.png)\n";
        assert!(!answer_fields(pictured).unwrap()[0].shown_answer);
    }
}
