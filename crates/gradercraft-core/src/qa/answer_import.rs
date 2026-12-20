//! What importing an answer key from a file would change, without changing
//! anything. Four kinds of text are read: a GraderCraft answer key,
//! questions with their answers, a plain answer list, and a table (CSV, or
//! rows pasted from a spreadsheet). Every row is matched to a question by
//! its number and part; a row that matches nothing is listed with why.

use super::answer_list::parse_answer_list;
use super::answers::{AnswerField, answer_fields, clean_answers};
use super::model::{QaQuestion, QaRubricItem};
use super::parse::parse_qa_markdown;
use super::points::{format_points, is_whole_or_half};
use super::text::{lstrip, strip};
use super::text_questions::{parse_text_questions, render_text_questions};
use crate::roster::delimited_records;
use regex::Regex;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::LazyLock;

/// "1a", "1(a)", "1.a", "Q1a", "Question 2", "1a)".
static LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*(?:(?:question|problem|q)\s*\.?\s*)?([0-9]+)(?:\s*[.\-]?\s*\(?([a-z])\)?)?\s*[.):\-]?\s*$",
    )
    .expect("a valid pattern")
});
/// A version's letter before the label: "B · 1a", "B 1a".
static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*([a-z])\s*(?:·|:|-|\s)\s*((?:q(?:uestion)?\s*)?\.?\s*[0-9].*)$")
        .expect("a valid pattern")
});
/// "Q 3" is question 3, not question 3 of version Q.
static Q_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*q\s*[0-9]").expect("a valid pattern"));
static LETTERS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z](?:\s*(?:,|/|&|\band\b|\s)\s*[A-Za-z])+$").expect("a valid pattern")
});
static POINTS_UNIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*(?:points?|pts?|marks?)\s*$").expect("a valid pattern"));

const QUESTION_HEADERS: [&str; 9] = [
    "question",
    "questions",
    "q",
    "no",
    "no.",
    "number",
    "#",
    "item",
    "problem",
];
const POINTS_HEADERS: [&str; 5] = ["point", "pts", "mark", "score", "worth"];
const ANSWER_HEADERS: [&str; 5] = ["answer", "key", "correct", "solution", "ans"];

const NO_ROWS: &str = "No rows of 'question, answer, points' were found. Put the question number (1, 2a, …) in the first column and its answer in the second; separate several answers with |.";
const NO_ANSWERS: &str = "No answers were found. Number each question ('1.', '1)', 'Q1.'; parts '1a)') and put its answer on a line starting 'Answer:', or list them as '1: answer' lines, or use a .csv with columns question, answer, points.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportSource {
    Key,
    Questions,
    List,
    Table,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportStatus {
    New,
    Changed,
    Unchanged,
    NotInFile,
}

/// One question or part of the key, and what the file says about it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReviewRow {
    pub question_id: String,
    pub version: Option<String>,
    pub label: String,
    pub status: ImportStatus,
    pub before_answers: Vec<String>,
    pub after_answers: Vec<String>,
    pub before_points: f64,
    /// `None` when the file states no points for it.
    pub file_points: Option<f64>,
    /// The file's rubric, when it has one that differs.
    pub rubric: Option<Vec<QaRubricItem>>,
    pub rubric_before: Vec<String>,
    pub rubric_after: Vec<String>,
    /// Why this row cannot be applied.
    pub problem: Option<String>,
}

/// A row of the file that matched no question.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnmatchedRow {
    pub label: String,
    pub answers: Vec<String>,
    pub points: Option<f64>,
    pub reason: String,
    pub line: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CreatedRow {
    pub label: String,
    pub answers: Vec<String>,
    pub points: Option<f64>,
}

/// For an assignment with no questions yet: the whole key the file makes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CreatedKey {
    pub markdown: String,
    pub rows: Vec<CreatedRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportReview {
    pub source: ImportSource,
    pub rows: Vec<ReviewRow>,
    pub unmatched: Vec<UnmatchedRow>,
    /// What the reader could not use; the rest of the file was read.
    pub problems: Vec<String>,
    pub create: Option<CreatedKey>,
}

/// One row of the file, before it is matched.
#[derive(Debug, Clone, Default)]
struct ImportRow {
    /// As written in the file.
    label: String,
    answers: Vec<String>,
    points: Option<f64>,
    rubric: Vec<QaRubricItem>,
    line: Option<usize>,
}

/// A question's name as the answer key writes it ("3a", "B · 3a"); `None`
/// when the text is no question number.
fn normalize_label(raw: &str) -> Option<String> {
    let plain = |text: &str| {
        let found = LABEL.captures(text)?;
        let part = found.get(2).map_or("", |m| m.as_str()).to_lowercase();
        Some(format!("{}{part}", &found[1]))
    };
    if !Q_NUMBER.is_match(raw)
        && let Some(found) = VERSION.captures(raw)
        && let Some(label) = plain(&found[2])
    {
        return Some(format!("{} · {label}", found[1].to_uppercase()));
    }
    plain(raw)
}

/// A label without its version: "3a" of "B · 3a".
fn unversioned(label: &str) -> &str {
    label.rsplit_once(" · ").map_or(label, |(_, rest)| rest)
}

// ----- Reading rows -----

fn points_from(cell: &str, row: usize, problems: &mut Vec<String>) -> Option<f64> {
    let cell = strip(cell);
    let text = POINTS_UNIT.replace(cell, "");
    if text.is_empty() {
        return None;
    }
    // "2,5" is how a decimal is written in many countries.
    let number = text.replacen(',', ".", 1).parse::<f64>();
    match number.ok().filter(|value| value.is_finite()) {
        None => problems.push(format!(
            "row {row}: points '{cell}' is not a number; the points were ignored."
        )),
        Some(value) if is_whole_or_half(value) => return Some(value),
        Some(_) => problems.push(format!(
            "row {row}: points '{cell}' must be a whole or half number; the points were ignored."
        )),
    }
    None
}

/// The text split by the delimiter that gives the most rows of a question
/// and an answer.
fn table_records(text: &str) -> Option<Vec<Vec<String>>> {
    let mut best: Option<(usize, Vec<Vec<String>>)> = None;
    for delimiter in ['\t', ';', ','] {
        let Ok(mut rows) = delimited_records(text, delimiter, false) else {
            continue;
        };
        rows.retain(|row| row.iter().any(|cell| !strip(cell).is_empty()));
        let score = rows
            .iter()
            .filter(|row| row.len() >= 2 && normalize_label(&row[0]).is_some())
            .count();
        if score > best.as_ref().map_or(0, |(most, _)| *most) {
            best = Some((score, rows));
        }
    }
    best.map(|(_, rows)| rows)
}

fn rows_from_table(text: &str) -> Result<(Vec<ImportRow>, Vec<String>), String> {
    let records = table_records(text).ok_or(NO_ROWS)?;
    let (mut question, mut answer, mut points) = (0, 1, 2);
    let has_header = normalize_label(&records[0][0]).is_none();
    if has_header {
        for (index, name) in records[0].iter().enumerate() {
            let name = strip(name).to_lowercase();
            let starts = |known: &[&str]| known.iter().any(|start| name.starts_with(start));
            if QUESTION_HEADERS.contains(&name.as_str()) {
                question = index;
            } else if starts(&POINTS_HEADERS) {
                points = index;
            } else if starts(&ANSWER_HEADERS) {
                answer = index;
            }
        }
    }
    let mut problems = Vec::new();
    let mut rows = Vec::new();
    for (index, record) in records.iter().enumerate().skip(usize::from(has_header)) {
        let cell = |column: usize| record.get(column).map_or("", String::as_str);
        rows.push(ImportRow {
            label: strip(cell(question)).to_string(),
            answers: cell(answer)
                .split('|')
                .map(strip)
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect(),
            points: points_from(cell(points), index + 1, &mut problems),
            line: Some(index + 1),
            ..ImportRow::default()
        });
    }
    Ok((rows, problems))
}

fn rows_from_questions(text: &str) -> Vec<ImportRow> {
    let mut rows = Vec::new();
    for question in &parse_text_questions(text) {
        let items = match question.parts.is_empty() {
            true => std::slice::from_ref(question),
            false => &question.parts[..],
        };
        for item in items {
            let answers = item.correct();
            if !answers.is_empty() || item.points.is_some() {
                rows.push(ImportRow {
                    label: format!("{}{}", question.number, item.label),
                    answers,
                    points: item.points,
                    ..ImportRow::default()
                });
            }
        }
    }
    rows
}

/// The rubric of every question and part, by the line it starts on.
fn rubrics(markdown: &str) -> Result<HashMap<usize, Vec<QaRubricItem>>, String> {
    let document = parse_qa_markdown(markdown).map_err(|e| e.message)?;
    let mut found = HashMap::new();
    let mut add = |questions: &[QaQuestion]| {
        for question in questions {
            let parts = question.subquestions.iter();
            let parts = parts.map(|part| (part.source_line.0, &part.rubric));
            for (line, rubric) in parts.chain([(question.source_line.0, &question.rubric)]) {
                if let Some(line) = line {
                    found.insert(line, rubric.clone());
                }
            }
        }
    };
    add(&document.questions);
    for questions in document.version_questions.values() {
        add(questions);
    }
    Ok(found)
}

fn rows_from_key(markdown: &str) -> Result<Vec<ImportRow>, String> {
    let mut rubrics = rubrics(markdown)?;
    let fields = answer_fields(markdown).map_err(|e| e.message)?;
    Ok(fields
        .into_iter()
        .map(|field| ImportRow {
            rubric: field
                .source_line
                .and_then(|line| rubrics.remove(&line))
                .unwrap_or_default(),
            label: field.label,
            answers: field.answers,
            points: Some(field.points.value()),
            line: None,
        })
        .filter(|row| !row.answers.is_empty() || !row.rubric.is_empty())
        .collect())
}

/// What the file says, as rows, or why it says nothing usable.
fn read_rows(
    text: &str,
    table: bool,
) -> Result<(ImportSource, Vec<ImportRow>, Vec<String>), String> {
    if table {
        let (rows, problems) = rows_from_table(text)?;
        return Ok((ImportSource::Table, rows, problems));
    }
    if lstrip(text).starts_with("---") {
        let rows = rows_from_key(text).map_err(|e| {
            format!("This answer key file has a problem, so it was not imported: {e}")
        })?;
        if !rows.is_empty() {
            return Ok((ImportSource::Key, rows, Vec::new()));
        }
    }
    let rows = rows_from_questions(text);
    if rows.iter().any(|row| !row.answers.is_empty()) {
        return Ok((ImportSource::Questions, rows, Vec::new()));
    }
    let (entries, problems) = parse_answer_list(text);
    if entries.is_empty() {
        return Err(NO_ANSWERS.into());
    }
    let rows = entries
        .into_iter()
        .map(|entry| ImportRow {
            label: entry.label,
            answers: entry.answers,
            line: Some(entry.line),
            ..ImportRow::default()
        })
        .collect();
    Ok((ImportSource::List, rows, problems))
}

// ----- Comparing with the key -----

fn rubric_summary(items: &[QaRubricItem]) -> Vec<String> {
    items
        .iter()
        .map(|item| match item.points_delta {
            None => item.label.clone(),
            Some(points) => {
                let sign = if points > 0.0 { "+" } else { "" };
                format!("{} ({sign}{})", item.label, format_points(points))
            }
        })
        .collect()
}

/// A multiple-choice answer written "A, C" or "A and C" is two letters.
fn expand_letters(answers: &[String]) -> Vec<String> {
    match answers {
        [one] if LETTERS.is_match(one) => one
            .replace("and", " ")
            .split(|c: char| !c.is_ascii_alphabetic())
            .filter(|word| word.len() == 1)
            .map(str::to_string)
            .collect(),
        _ => answers.to_vec(),
    }
}

fn why_unmatched(normal: Option<&str>, fields: &[AnswerField]) -> String {
    let Some(normal) = normal else {
        return "This is not a question number such as 1, 2a, 3(b) or Q4.".into();
    };
    if fields.iter().any(|field| !field.version.is_empty()) && !normal.contains(" · ") {
        return "This assignment has versions: write the version first, for example B 1a.".into();
    }
    let number = unversioned(normal);
    let whole = number.trim_end_matches(|c: char| c.is_ascii_lowercase());
    let labels = || fields.iter().map(|field| unversioned(&field.label));
    if whole == number
        && labels().any(|label| {
            label
                .strip_prefix(number)
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_lowercase()))
        })
    {
        return format!("Question {number} has parts here: name the part, for example {number}a.");
    }
    if whole != number && labels().any(|label| label == whole) {
        return format!("Question {whole} has no parts in this assignment.");
    }
    "The assignment has no such question.".into()
}

fn review_row(field: &AnswerField, row: Option<&ImportRow>, rubric: &[QaRubricItem]) -> ReviewRow {
    let mut result = ReviewRow {
        question_id: field.key.clone(),
        version: Some(field.version.clone()).filter(|version| !version.is_empty()),
        label: field.label.clone(),
        status: ImportStatus::NotInFile,
        before_answers: field.answers.clone(),
        after_answers: field.answers.clone(),
        before_points: field.points.value(),
        file_points: None,
        rubric: None,
        rubric_before: rubric_summary(rubric),
        rubric_after: Vec::new(),
        problem: None,
    };
    let Some(row) = row else {
        return result;
    };
    result.file_points = row.points;
    if !row.answers.is_empty() {
        let given = match field.choices.is_empty() {
            true => row.answers.clone(),
            false => expand_letters(&row.answers),
        };
        result.after_answers = clean_answers(field, &given).unwrap_or_else(|problem| {
            result.problem = Some(problem);
            given
        });
    }
    let rubric_changed = !row.rubric.is_empty() && row.rubric != rubric;
    if rubric_changed {
        result.rubric_after = rubric_summary(&row.rubric);
        result.rubric = Some(row.rubric.clone());
    }
    let answers_changed = result.after_answers != field.answers;
    result.status = if answers_changed && field.answers.is_empty() {
        ImportStatus::New
    } else if answers_changed || rubric_changed {
        ImportStatus::Changed
    } else {
        ImportStatus::Unchanged
    };
    result
}

/// The review of importing `text` into the answer key `current`; `table`
/// when it is a CSV or rows of a spreadsheet. `Err` says, for the teacher,
/// why the file cannot be used.
pub fn review_import(current: &str, text: &str, table: bool) -> Result<ImportReview, String> {
    let text = text.trim_start_matches('\u{feff}');
    let (source, rows, problems) = read_rows(text, table)?;
    let unreadable = |e: String| format!("The answer key could not be read: {e}");
    let fields = answer_fields(current).map_err(|e| unreadable(e.message))?;
    let mut review = ImportReview {
        source,
        rows: Vec::new(),
        unmatched: Vec::new(),
        problems,
        create: None,
    };
    if fields.is_empty() {
        review.create = Some(created_key(current, text, source, rows)?);
        return Ok(review);
    }
    let mut matched: HashMap<usize, &ImportRow> = HashMap::new();
    for row in &rows {
        let normal = normalize_label(&row.label);
        let target = normal.as_ref().and_then(|label| {
            let label = label.to_lowercase();
            fields.iter().position(|f| f.label.to_lowercase() == label)
        });
        let reason = match target {
            None => why_unmatched(normal.as_deref(), &fields),
            Some(index) if matched.contains_key(&index) => format!(
                "Question {} is listed twice; the first row is used.",
                fields[index].label
            ),
            Some(index) => {
                matched.insert(index, row);
                continue;
            }
        };
        review.unmatched.push(UnmatchedRow {
            label: match row.label.is_empty() {
                true => "(no number)".into(),
                false => row.label.clone(),
            },
            answers: row.answers.clone(),
            points: row.points,
            reason,
            line: row.line,
        });
    }
    let rubrics = rubrics(current).map_err(unreadable)?;
    for (index, field) in fields.iter().enumerate() {
        let rubric = field.source_line.and_then(|line| rubrics.get(&line));
        review.rows.push(review_row(
            field,
            matched.get(&index).copied(),
            rubric.map_or(&[], Vec::as_slice),
        ));
    }
    Ok(review)
}

// ----- An assignment with no questions yet -----

/// The key the file makes: a GraderCraft key as it is, questions as they are
/// worded, anything else as questions named "Question 1", ...
fn created_key(
    current: &str,
    text: &str,
    source: ImportSource,
    rows: Vec<ImportRow>,
) -> Result<CreatedKey, String> {
    let markdown = if source == ImportSource::Key {
        text.to_string()
    } else {
        let questions = match source {
            ImportSource::Questions => parse_text_questions(text),
            _ => parse_text_questions(&questions_text(&rows)),
        };
        let title = parse_qa_markdown(current).ok().and_then(|key| key.title);
        render_text_questions(&questions, title.as_deref())
    };
    if let Err(e) = parse_qa_markdown(&markdown) {
        return Err(format!(
            "The questions in this file do not make a valid answer key: {}",
            e.message
        ));
    }
    let rows: Vec<CreatedRow> = rows
        .into_iter()
        .filter_map(|row| {
            Some(CreatedRow {
                label: normalize_label(&row.label)?,
                answers: row.answers,
                points: row.points,
            })
        })
        .collect();
    if rows.is_empty() {
        return Err(
            "No rows with a question number were found, so no questions could be made.".into(),
        );
    }
    Ok(CreatedKey { markdown, rows })
}

/// Rows as questions in plain text, so one writer makes the key.
fn questions_text(rows: &[ImportRow]) -> String {
    // (number, its rows with their part letters), in the file's order.
    let mut grouped: Vec<(String, Vec<(String, &ImportRow)>)> = Vec::new();
    for row in rows {
        let Some(label) = normalize_label(&row.label) else {
            continue;
        };
        let label = unversioned(&label);
        let number = label.trim_end_matches(|c: char| c.is_ascii_lowercase());
        let entry = (label[number.len()..].to_string(), row);
        match grouped.iter_mut().find(|(known, _)| known == number) {
            Some((_, entries)) => entries.push(entry),
            None => grouped.push((number.to_string(), vec![entry])),
        }
    }
    let mut lines = Vec::new();
    let mut add = |mark: String, name: String, row: &ImportRow| {
        let points = row
            .points
            .map(|points| format!(" ({} points)", format_points(points)))
            .unwrap_or_default();
        lines.push(format!("{mark} Question {name}{points}"));
        let answers = row.answers.iter();
        lines.extend(answers.map(|answer| format!("Answer: {answer}")));
        lines.push(String::new());
    };
    for (number, entries) in &grouped {
        let has_parts = entries.iter().any(|(letter, _)| !letter.is_empty());
        if has_parts {
            add(format!("{number}."), number.clone(), &ImportRow::default());
            for (letter, row) in entries.iter().filter(|(letter, _)| !letter.is_empty()) {
                let name = format!("{number}{letter}");
                add(format!("{name})"), name, row);
            }
        } else {
            add(format!("{number}."), number.clone(), entries[0].1);
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "---\ntitle: Quiz\n---\n\n- (5 points) What is water?\n\n- (5 points) Pick the even number.\n  A) 3\n  B) 4\n\n- (6 points)\n  - (4 points) Name one\n  - (2 points) Name another\n";

    fn table(text: &str) -> ImportReview {
        review_import(KEY, text, true).unwrap()
    }

    fn row<'a>(review: &'a ImportReview, label: &str) -> &'a ReviewRow {
        review.rows.iter().find(|row| row.label == label).unwrap()
    }

    #[test]
    fn question_numbers_are_matched_however_they_are_written() {
        for written in [
            "1a",
            "1(a)",
            "Q1a",
            "q1a",
            "Question 1a",
            "1.a",
            "1a)",
            " 1 a ",
            "1-a",
        ] {
            assert_eq!(normalize_label(written).as_deref(), Some("1a"), "{written}");
        }
        assert_eq!(normalize_label("B · 2").as_deref(), Some("B · 2"));
        assert_eq!(normalize_label("b 2a").as_deref(), Some("B · 2a"));
        assert_eq!(normalize_label("Q 3").as_deref(), Some("3"));
        assert_eq!(normalize_label("hello"), None);
        assert_eq!(normalize_label(""), None);
    }

    #[test]
    fn a_csv_is_read_with_its_header_quotes_and_alternatives() {
        let review = table("Question,Answer,Points\n1,\"H2O|Water\",5\nQ2,b,\n3(a),\"x, y\",3\n");
        assert_eq!(review.source, ImportSource::Table);
        assert_eq!(row(&review, "1").after_answers, ["H2O", "Water"]);
        assert_eq!(row(&review, "1").status, ImportStatus::New);
        assert_eq!(row(&review, "2").after_answers, ["B"]);
        assert_eq!(row(&review, "2").file_points, None);
        assert_eq!(row(&review, "3a").after_answers, ["x, y"]);
        assert_eq!(row(&review, "3a").file_points, Some(3.0));
        assert_eq!(row(&review, "3b").status, ImportStatus::NotInFile);
    }

    #[test]
    fn semicolons_tabs_and_stray_quotes_are_read() {
        let review = table("\u{feff}1;H2O|Water;5\n2;B;6\n");
        assert_eq!(row(&review, "2").file_points, Some(6.0));
        let review = table("1\t\"H2O\" it is\t2,5 pts\n2\tB\n");
        assert_eq!(row(&review, "1").after_answers, ["H2O it is"]);
        assert_eq!(row(&review, "1").file_points, Some(2.5));
    }

    #[test]
    fn bad_points_are_reported_and_the_row_kept() {
        let review = table("1;H2O;lots\n2;B;2.25\n");
        assert_eq!(row(&review, "1").after_answers, ["H2O"]);
        assert_eq!(row(&review, "1").file_points, None);
        assert_eq!(row(&review, "2").file_points, None);
        assert_eq!(review.problems.len(), 2);
        assert!(review.problems[0].contains("row 1"));
    }

    #[test]
    fn rows_that_match_nothing_say_why() {
        let review = table("1;H2O\n3;whole\n2a;x\n9;z\nhello;y\n1;again\n;orphan\n");
        let reason = |label: &str| {
            let found = review.unmatched.iter().find(|row| row.label == label);
            found.unwrap().reason.clone()
        };
        assert!(reason("3").contains("has parts"));
        assert!(reason("2a").contains("no parts"));
        assert!(reason("9").contains("no such question"));
        assert!(reason("hello").contains("not a question number"));
        assert!(reason("1").contains("listed twice"));
        assert!(reason("(no number)").contains("not a question number"));
        assert_eq!(review.unmatched.len(), 6);
    }

    #[test]
    fn letters_are_checked_against_the_choices() {
        assert_eq!(row(&table("2;\"A, B\"\n"), "2").after_answers, ["A", "B"]);
        assert_eq!(row(&table("2;a and b\n"), "2").after_answers, ["A", "B"]);
        let wrong = table("2;Z\n");
        let problem = row(&wrong, "2").problem.as_deref().unwrap();
        assert!(problem.contains("no option Z"));
    }

    #[test]
    fn questions_lists_and_keys_are_told_apart() {
        let review = review_import(
            KEY,
            "1. What is water?\nAnswer: H2O\nAnswer: Water\n\n2. Pick.\na) 3\n*b) 4\n\n3a) Name (7 points)\nAnswer: x\n",
            false,
        )
        .unwrap();
        assert_eq!(review.source, ImportSource::Questions);
        assert_eq!(row(&review, "1").after_answers, ["H2O", "Water"]);
        assert_eq!(row(&review, "2").after_answers, ["B"]);
        assert_eq!(row(&review, "3a").file_points, Some(7.0));

        let review = review_import(KEY, "1: H2O; Water\n2) b\n3a. 101\n", false).unwrap();
        assert_eq!(review.source, ImportSource::List);
        assert_eq!(row(&review, "3a").after_answers, ["101"]);

        let other = "---\ntitle: Other\n---\n\n- (5 points) What is water?\n  - **Correct**\n    - H2O\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct (-2)\n    - Incorrect (-5)\n";
        let review = review_import(KEY, other, false).unwrap();
        assert_eq!(review.source, ImportSource::Key);
        assert_eq!(
            row(&review, "1").rubric_after,
            ["Correct (0)", "Partially Correct (-2)", "Incorrect (-5)"]
        );
        // The same key again changes nothing.
        let again = review_import(other, other, false).unwrap();
        assert_eq!(again.rows[0].status, ImportStatus::Unchanged);
        assert_eq!(again.rows[0].rubric, None);
    }

    #[test]
    fn a_file_that_says_nothing_usable_is_refused() {
        let refused = |text: &str, table| review_import(KEY, text, table).unwrap_err();
        assert!(refused("just some prose", false).contains("No answers"));
        assert!(refused("nothing here", true).contains("No rows of"));
        assert!(
            refused(
                "---\ntitle: x\n---\n- (5 points) Q\n  - **Rubric**\n    - Correct (+0)\n",
                false
            )
            .contains("has a problem")
        );
    }

    #[test]
    fn an_assignment_without_questions_gets_them_from_the_file() {
        let empty = "---\ntitle: Empty\n---\n";
        let review = review_import(empty, "1;H2O|Water;5\n2a;x;3\n2b;y\n", true).unwrap();
        assert!(review.rows.is_empty());
        let created = review.create.unwrap();
        let rows: Vec<_> = created
            .rows
            .iter()
            .map(|row| (row.label.as_str(), row.points))
            .collect();
        assert_eq!(rows, [("1", Some(5.0)), ("2a", Some(3.0)), ("2b", None)]);
        let key = parse_qa_markdown(&created.markdown).unwrap();
        assert_eq!(key.title.as_deref(), Some("Empty"));
        assert_eq!(key.questions[0].answers, ["H2O", "Water"]);
        assert_eq!(key.questions[0].points.value(), 5.0);
        assert_eq!(key.questions[1].subquestions.len(), 2);

        let review = review_import(empty, "1. What is water?\nAnswer: H2O\n", false).unwrap();
        assert!(review.create.unwrap().markdown.contains("What is water?"));
    }
}
