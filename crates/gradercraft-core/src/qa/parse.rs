//! Reading an answer key: `parse_qa_markdown` and `qa_line_notes`.
//!
//! Error messages, line numbers and error locations are shown to the teacher.

use std::sync::LazyLock;

use regex::Regex;

use super::bullets::{
    BulletItem, FRONTMATTER_KEYS, FrontValue, Frontmatter, is_select_all_line, parse_bullet_items,
    parse_frontmatter, section_key, section_values, split_version_sections, strip_bold,
};
use super::error::{Fail, QaErrorLocation, QaParseError};
use super::media::{
    QaCode, QaImage, QaPlacedImage, formula_sheet_error, parse_code, parse_image,
    parse_placed_image,
};
use super::model::{
    MAX_BLANK_PAGES, MAX_KEY_FOOTER, MAX_SPACE_LINES, NamePosition, OrderedMap, PageNumbers,
    QaChoice, QaDocument, QaLineNote, QaLineNoteKind, QaQuestion, QaRubricItem, QaSubquestion,
    SourceLine, Space,
};
use super::points::{Points, normalize_points};
use super::question_types::{
    FALSE_CHOICE_TEXT, TRUE_CHOICE_TEXT, is_boolean_answer, normalize_boolean,
};
use super::rubric::{parse_rubric_section, validate_rubric_points};
use super::text::{quoted, splitlines, strip};

static INLINE_POINTS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\(([0-9]+(?:\.[0-9]+)?)\s*points?\)\s*(.*)$").expect("inline points regex")
});
static CHOICE_ITEM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<label>[A-Za-z])[\).:]\s*(?P<text>.+?)\s*$").expect("choice regex")
});
static OUTCOME_SECTION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)^\*\*\s*Outcomes?\s*\*\*\s*(?P<text>.*)$").expect("outcome regex")
});
static SPACE_LINES_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^([0-9]+)\s*lines?$").expect("space regex"));
static REST_OF_PAGE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^rest\s+of\s+(the\s+)?page$").expect("rest regex"));

const ANSWER_SECTIONS: [&str; 3] = ["correct", "answer", "answers"];
const IGNORED_SECTIONS: [&str; 4] = ["expected", "partial", "wrong", "ungraded"];
const IMAGE_SECTIONS: [&str; 2] = ["image", "images"];
const ANSWER_IMAGE_SECTIONS: [&str; 2] = ["answer image", "answer images"];
const LAYOUT_SECTIONS: [&str; 2] = ["space", "new page"];
const OTHER_QUESTION_SECTIONS: [&str; 5] = ["choices", "type", "code", "answer code", "rubric"];

fn is_question_section(key: &str) -> bool {
    ANSWER_SECTIONS.contains(&key)
        || IMAGE_SECTIONS.contains(&key)
        || ANSWER_IMAGE_SECTIONS.contains(&key)
        || LAYOUT_SECTIONS.contains(&key)
        || OTHER_QUESTION_SECTIONS.contains(&key)
}

fn is_outcome_item(item: &BulletItem) -> bool {
    OUTCOME_SECTION_RE.is_match(strip(&item.text))
}

/// Whether a question's child bullet is a part, not a section.
pub(crate) fn is_part_item(item: &BulletItem) -> bool {
    let key = section_key(item);
    !is_question_section(&key)
        && !IGNORED_SECTIONS.contains(&key.as_str())
        && !is_outcome_item(item)
}

fn space_section(item: &BulletItem, part: bool) -> Result<Space, Fail> {
    let values = section_values(item);
    if values.len() != 1 {
        return Err(Fail::value(format!(
            "**Space** needs one value, such as '- 12 lines' (line {})",
            item.line_no
        )));
    }
    let value = strip(&values[0]);
    if REST_OF_PAGE_RE.is_match(value) {
        if part {
            return Err(Fail::value(format!(
                "a part's **Space** must be a number of lines, not the rest of the page (line {})",
                item.line_no
            )));
        }
        return Ok(Space::RestOfPage);
    }
    let Some(matched) = SPACE_LINES_RE.captures(value) else {
        return Err(Fail::value(format!(
            "write the answer space as '12 lines' or 'rest of page', not {} (line {})",
            quoted(value),
            item.line_no
        )));
    };
    // A number too big for a u32 is far past the limit anyway.
    let lines = matched[1].parse::<u64>().unwrap_or(u64::MAX);
    if !(1..=u64::from(MAX_SPACE_LINES)).contains(&lines) {
        let shown = if lines == u64::MAX {
            matched[1].to_string()
        } else {
            lines.to_string()
        };
        return Err(Fail::value(format!(
            "the answer space must be 1 to {MAX_SPACE_LINES} lines, not {shown} (line {})",
            item.line_no
        )));
    }
    Ok(Space::Lines(lines as u32))
}

fn new_page_section(item: &BulletItem) -> Result<bool, Fail> {
    if !section_values(item).is_empty() {
        return Err(Fail::value(format!(
            "**New page** takes no values (line {})",
            item.line_no
        )));
    }
    Ok(true)
}

fn strip_inline_points(prompt: &str, line_no: usize) -> Result<(String, Option<Points>), Fail> {
    let text = strip(prompt);
    let (first_line, rest) = match text.split_once('\n') {
        Some((first, rest)) => (first, Some(rest)),
        None => (text, None),
    };
    let Some(matched) = INLINE_POINTS_RE.captures(strip(first_line)) else {
        return Ok((text.to_string(), None));
    };
    // Half points are kept; anything finer is refused, never cut.
    let value = matched[1].parse::<f64>().unwrap_or(f64::NAN);
    let points = normalize_points(value, &format!("line {line_no}"))?;
    let cleaned_first = strip(&matched[2]);
    let cleaned = match rest {
        None | Some("") => cleaned_first.to_string(),
        Some(rest) if cleaned_first.is_empty() => rest.to_string(),
        Some(rest) => format!("{cleaned_first}\n{rest}"),
    };
    Ok((cleaned, Some(points)))
}

fn code_section(item: &BulletItem) -> Result<QaCode, Fail> {
    let body = item.text.split_once('\n').map_or("", |(_, body)| body);
    parse_code(body).map_err(|message| {
        Fail::Parse(QaParseError::at_line(
            format!("{message} (line {})", item.line_no),
            item.line_no,
        ))
    })
}

fn image_section(item: &BulletItem) -> Result<Vec<QaImage>, Fail> {
    item.children
        .iter()
        .map(|child| {
            parse_image(&child.text).map_err(|message| {
                Fail::Parse(QaParseError::at_line(
                    format!("{message} (line {})", child.line_no),
                    child.line_no,
                ))
            })
        })
        .collect()
}

fn normalize_choice_label(
    raw: &str,
    context: &str,
    allow_prefixed_choice: bool,
) -> Result<String, Fail> {
    let cleaned = strip_bold(raw);
    let cleaned = strip(&cleaned);
    let mut chars = cleaned.chars();
    if let (Some(only), None) = (chars.next(), chars.next())
        && only.is_ascii_alphabetic()
    {
        return Ok(only.to_ascii_uppercase().to_string());
    }

    if allow_prefixed_choice && CHOICE_ITEM_RE.is_match(cleaned) {
        return Err(Fail::value(format!(
            "{context} must use only the option label, such as 'A'"
        )));
    }
    Err(Fail::value(format!(
        "{context} must be a single option label, such as 'A'"
    )))
}

fn parse_choice_item(item: &BulletItem) -> Result<QaChoice, Fail> {
    let bolded = strip_bold(&item.text);
    let Some(matched) = CHOICE_ITEM_RE.captures(&bolded) else {
        return Err(Fail::value(format!(
            "invalid choice at line {}: {}. Use 'A) text', 'A. text', or 'A: text'.",
            item.line_no,
            quoted(&item.text)
        )));
    };
    if !item.children.is_empty() {
        return Err(Fail::value(format!(
            "choice at line {} does not support nested bullets",
            item.line_no
        )));
    }

    let text = strip(&matched["text"]);
    if text.is_empty() {
        return Err(Fail::value(format!(
            "choice at line {} is missing option text",
            item.line_no
        )));
    }
    Ok(QaChoice {
        label: matched["label"].to_uppercase(),
        text: text.to_string(),
    })
}

fn parse_choices_section(item: &BulletItem) -> Result<Vec<QaChoice>, Fail> {
    if item.children.is_empty() {
        return Err(Fail::value(format!(
            "choices section at line {} must contain at least one option",
            item.line_no
        )));
    }
    item.children.iter().map(parse_choice_item).collect()
}

/// The correct labels of a choice question in the order of its choices, or why
/// the choices cannot be used. An empty list means that no correct choice was
/// chosen yet: the key can be saved, and nothing scores the question.
fn validate_multiple_choice(
    choices: &[QaChoice],
    correct_values: &[String],
    context: &str,
) -> Result<Vec<String>, Fail> {
    if choices.is_empty() {
        return Ok(Vec::new());
    }
    if choices.len() < 2 {
        return Err(Fail::value(format!(
            "{context} must define at least two choices"
        )));
    }

    let labels: Vec<&str> = choices.iter().map(|choice| choice.label.as_str()).collect();
    let mut unique = labels.clone();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() != labels.len() {
        return Err(Fail::value(format!(
            "{context} choices must use unique labels"
        )));
    }

    let expected: Vec<String> = (0..choices.len())
        .map(|i| {
            char::from_u32('A' as u32 + i as u32)
                .unwrap_or('?')
                .to_string()
        })
        .collect();
    if labels != expected {
        return Err(Fail::value(format!(
            "{context} choices must use contiguous labels starting at A: {}",
            expected.join(", ")
        )));
    }

    let mut correct_labels: Vec<String> = Vec::new();
    for value in correct_values {
        let correct_label =
            normalize_choice_label(value, &format!("{context} correct answer"), true)?;
        if !labels.contains(&correct_label.as_str()) {
            return Err(Fail::value(format!(
                "{context} correct answer {} is not one of the defined choices",
                quoted(&correct_label)
            )));
        }
        if !correct_labels.contains(&correct_label) {
            correct_labels.push(correct_label);
        }
    }

    Ok(labels
        .into_iter()
        .filter(|label| correct_labels.iter().any(|c| c == label))
        .map(str::to_string)
        .collect())
}

/// The correct labels as a question keeps them: one alone in the first field,
/// several in the second. A "select all" question always uses the second, so
/// that one correct choice does not turn it into a pick-one question.
fn split_correct_labels(
    correct_labels: Vec<String>,
    select_all: bool,
) -> (Option<String>, Vec<String>) {
    if correct_labels.len() <= 1 && !select_all {
        (correct_labels.into_iter().next(), Vec::new())
    } else {
        (None, correct_labels)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeHint {
    TrueFalse,
    Numeric,
    FreeResponse,
    MultipleChoice,
    /// Students mark every correct choice, however many there are.
    SelectAll,
}

/// Whether a question is marked "select all"; refused without choices, where
/// there would be nothing to select.
fn select_all_marked(
    type_hint: Option<TypeHint>,
    choices: &[QaChoice],
    context: &str,
) -> Result<bool, Fail> {
    let marked = type_hint == Some(TypeHint::SelectAll);
    if marked && choices.is_empty() {
        return Err(Fail::value(format!(
            "{context} is marked select all, so it needs **Choices**"
        )));
    }
    Ok(marked)
}

fn normalize_type_hint(raw: Option<&str>) -> Result<Option<TypeHint>, Fail> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let normalized = strip(raw)
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if normalized.is_empty() {
        return Ok(None);
    }
    Ok(Some(match normalized.as_str() {
        "true/false" | "true false" | "truefalse" | "true_false" | "t/f" | "tf" | "boolean"
        | "bool" => TypeHint::TrueFalse,
        "numeric" | "number" | "num" => TypeHint::Numeric,
        "free response" | "free_response" | "free-response" | "free" => TypeHint::FreeResponse,
        "multiple choice" | "multiple_choice" | "mc" => TypeHint::MultipleChoice,
        "select all" | "select_all" | "select-all" | "select all that apply" => TypeHint::SelectAll,
        _ => {
            return Err(Fail::value(format!(
                "unknown question type {}; use True/False, Numeric, Multiple Choice, Select All, or Free Response",
                quoted(raw)
            )));
        }
    }))
}

fn maybe_expand_true_false(
    type_hint: Option<TypeHint>,
    correct_values: Vec<String>,
    choices: Vec<QaChoice>,
    context: &str,
) -> Result<(Vec<QaChoice>, Vec<String>), Fail> {
    if !choices.is_empty() {
        return Ok((choices, correct_values));
    }

    let explicit = type_hint == Some(TypeHint::TrueFalse);
    let inferred =
        type_hint.is_none() && correct_values.len() == 1 && is_boolean_answer(&correct_values[0]);
    if !(explicit || inferred) {
        return Ok((choices, correct_values));
    }

    let truth = if correct_values.len() == 1 {
        normalize_boolean(&correct_values[0])
    } else {
        None
    };
    let Some(truth) = truth else {
        return Err(Fail::value(format!(
            "{context} True/False questions need exactly one correct answer of True or False"
        )));
    };

    let tf_choices = vec![
        QaChoice {
            label: "A".into(),
            text: TRUE_CHOICE_TEXT.into(),
        },
        QaChoice {
            label: "B".into(),
            text: FALSE_CHOICE_TEXT.into(),
        },
    ];
    Ok((tf_choices, vec![if truth { "A" } else { "B" }.to_string()]))
}

fn parse_outcomes_section(child: &BulletItem) -> Vec<String> {
    let mut values: Vec<String> = Vec::new();
    if let Some(matched) = OUTCOME_SECTION_RE.captures(strip(&child.text))
        && !strip(&matched["text"]).is_empty()
    {
        values.push(strip(&matched["text"]).to_string());
    }
    values.extend(section_values(child));

    let mut outcomes: Vec<String> = Vec::new();
    for value in values {
        for part in value.split(',') {
            let name = strip(part);
            if !name.is_empty() && !outcomes.iter().any(|o| o == name) {
                outcomes.push(name.to_string());
            }
        }
    }
    outcomes
}

/// What a question's or part's child bullets say.
#[derive(Default)]
struct Sections<'a> {
    correct_values: Vec<String>,
    choices: Vec<QaChoice>,
    rubric: Vec<QaRubricItem>,
    images: Vec<QaImage>,
    code: Option<QaCode>,
    answer_images: Vec<QaImage>,
    answer_code: Option<QaCode>,
    type_hint: Option<TypeHint>,
    outcomes: Vec<String>,
    space: Option<Space>,
    new_page: bool,
    /// Children that are not sections: a question's parts (a part's nested
    /// bullets are refused).
    others: Vec<&'a BulletItem>,
}

fn read_sections(item: &BulletItem, part: bool) -> Result<Sections<'_>, Fail> {
    let mut s = Sections::default();

    for child in &item.children {
        let section_name = section_key(child);

        if is_outcome_item(child) {
            for outcome in parse_outcomes_section(child) {
                if !s.outcomes.contains(&outcome) {
                    s.outcomes.push(outcome);
                }
            }
            continue;
        }

        match section_name.as_str() {
            name if ANSWER_SECTIONS.contains(&name) => {
                s.correct_values.extend(section_values(child));
            }
            "choices" => s.choices.extend(parse_choices_section(child)?),
            "type" => {
                s.type_hint = if is_select_all_line(child) {
                    Some(TypeHint::SelectAll)
                } else {
                    let values = section_values(child);
                    normalize_type_hint(values.first().map(String::as_str))?
                };
            }
            name if IMAGE_SECTIONS.contains(&name) => s.images.extend(image_section(child)?),
            name if ANSWER_IMAGE_SECTIONS.contains(&name) => {
                s.answer_images.extend(image_section(child)?);
            }
            "code" => {
                if s.code.is_some() {
                    return Err(Fail::value(format!(
                        "only one **Code** section is allowed (line {})",
                        child.line_no
                    )));
                }
                s.code = Some(code_section(child)?);
            }
            "answer code" => {
                if s.answer_code.is_some() {
                    return Err(Fail::value(format!(
                        "only one **Answer code** section is allowed (line {})",
                        child.line_no
                    )));
                }
                s.answer_code = Some(code_section(child)?);
            }
            "rubric" => s.rubric.extend(parse_rubric_section(child)?),
            "space" => {
                if s.space.is_some() {
                    return Err(Fail::value(format!(
                        "only one **Space** section is allowed (line {})",
                        child.line_no
                    )));
                }
                s.space = Some(space_section(child, part)?);
            }
            "new page" => {
                if part {
                    return Err(Fail::value(format!(
                        "a part cannot start a new page; put **New page** on its question (line {})",
                        child.line_no
                    )));
                }
                s.new_page = new_page_section(child)?;
            }
            name if IGNORED_SECTIONS.contains(&name) => {}
            _ => s.others.push(child),
        }
    }
    Ok(s)
}

fn parse_subquestion_item(
    item: &BulletItem,
    parent_id: &str,
    index: usize,
) -> Result<QaSubquestion, Fail> {
    let (prompt, inline_points) = strip_inline_points(&item.text, item.line_no)?;
    if prompt.is_empty() && inline_points.is_none() {
        return Err(Fail::value(format!(
            "subquestion at line {} is missing prompt text",
            item.line_no
        )));
    }

    let sections = read_sections(item, true)?;
    if let Some(first) = sections.others.first() {
        return Err(Fail::value(format!(
            "nested subquestions are not supported (line {})",
            first.line_no
        )));
    }

    let label = default_subquestion_label(index);
    let subquestion_id = format!("{parent_id}{label}");
    let points = inline_points.unwrap_or(Points::ZERO);
    let context = format!("subquestion {}", quoted(&subquestion_id));
    let (choices, correct_values) = maybe_expand_true_false(
        sections.type_hint,
        sections.correct_values,
        sections.choices,
        &context,
    )?;
    let select_all = select_all_marked(sections.type_hint, &choices, &context)?;
    let (correct_choice_label, correct_choice_labels) = split_correct_labels(
        validate_multiple_choice(&choices, &correct_values, &context)?,
        select_all,
    );
    let answers = if choices.is_empty() {
        correct_values
    } else {
        Vec::new()
    };
    validate_rubric_points(&sections.rubric, points, &context)?;
    if sections.space.is_some() && !choices.is_empty() {
        return Err(Fail::value(format!(
            "subquestion {} is multiple choice, so it has no writing space",
            quoted(&subquestion_id)
        )));
    }

    Ok(QaSubquestion {
        source_line: SourceLine(Some(item.line_no)),
        id: subquestion_id,
        prompt,
        points,
        label: Some(label),
        answers,
        choices,
        correct_choice_label,
        correct_choice_labels,
        select_all,
        rubric: sections.rubric,
        images: sections.images,
        code: sections.code,
        answer_images: sections.answer_images,
        answer_code: sections.answer_code,
        outcomes: sections.outcomes,
        space: sections.space,
        new_page: false,
    })
}

/// The label of the `index`th part: a, b, c, ... then 27, 28, ...
pub fn default_subquestion_label(index: usize) -> String {
    if index < 26 {
        char::from(b'a' + index as u8).to_string()
    } else {
        (index + 1).to_string()
    }
}

fn parse_question_item(item: &BulletItem, index: usize) -> Result<QaQuestion, Fail> {
    let (prompt, inline_points) = strip_inline_points(&item.text, item.line_no)?;
    if prompt.is_empty() && inline_points.is_none() {
        return Err(Fail::value(format!(
            "question at line {} is missing prompt text",
            item.line_no
        )));
    }

    let qid = format!("q{index}");
    let sections = read_sections(item, false)?;
    let subquestion_items = &sections.others;

    if !sections.choices.is_empty() && !subquestion_items.is_empty() {
        return Err(Fail::value(format!(
            "question {} mixes multiple-choice options and subquestions; choose one structure",
            quoted(&qid)
        )));
    }
    if !sections.correct_values.is_empty() && !subquestion_items.is_empty() {
        return Err(Fail::value(format!(
            "question {} mixes direct answers and subquestions; choose one structure",
            quoted(&qid)
        )));
    }

    let mut subquestions = Vec::new();
    for (sub_idx, sub) in subquestion_items.iter().enumerate() {
        match parse_subquestion_item(sub, &qid, sub_idx) {
            Ok(parsed) => subquestions.push(parsed),
            Err(fail) => {
                let mut error = fail.into_error();
                error.location.line = error.location.line.or(Some(sub.line_no));
                error.location.question_path = vec![index - 1, sub_idx];
                return Err(Fail::Parse(error));
            }
        }
    }

    let points = inline_points.unwrap_or(Points::ZERO);
    let context = format!("question {}", quoted(&qid));
    let (choices, correct_values) = maybe_expand_true_false(
        sections.type_hint,
        sections.correct_values,
        sections.choices,
        &context,
    )?;
    let select_all = select_all_marked(sections.type_hint, &choices, &context)?;
    let (correct_choice_label, correct_choice_labels) = split_correct_labels(
        validate_multiple_choice(&choices, &correct_values, &context)?,
        select_all,
    );
    let answers = if choices.is_empty() {
        correct_values
    } else {
        Vec::new()
    };
    validate_rubric_points(&sections.rubric, points, &context)?;
    if sections.space.is_some() && !choices.is_empty() {
        return Err(Fail::value(format!(
            "question {} is multiple choice, so it has no writing space",
            quoted(&qid)
        )));
    }
    if sections.space.is_some() && !subquestions.is_empty() {
        return Err(Fail::value(format!(
            "question {} has parts: put **Space** under each part instead",
            quoted(&qid)
        )));
    }

    Ok(QaQuestion {
        source_line: SourceLine(Some(item.line_no)),
        id: qid,
        prompt,
        points,
        answers,
        choices,
        correct_choice_label,
        correct_choice_labels,
        select_all,
        rubric: sections.rubric,
        images: sections.images,
        code: sections.code,
        answer_images: sections.answer_images,
        answer_code: sections.answer_code,
        subquestions,
        outcomes: sections.outcomes,
        space: sections.space,
        new_page: sections.new_page,
    })
}

fn parse_questions_from_bullets<S: AsRef<str>>(
    lines: &[S],
    start_line: usize,
) -> Result<Vec<QaQuestion>, Fail> {
    let items = parse_bullet_items(lines, start_line)?;
    let mut questions = Vec::new();
    for (i, item) in items.iter().enumerate() {
        match parse_question_item(item, i + 1) {
            Ok(question) => questions.push(question),
            Err(fail) => {
                let mut error = fail.into_error();
                error.location.line = error.location.line.or(Some(item.line_no));
                if error.location.question_path.is_empty() {
                    error.location.question_path = vec![i];
                }
                return Err(Fail::Parse(error));
            }
        }
    }
    Ok(questions)
}

fn parse_frontmatter_questions_start_page(
    frontmatter: &Frontmatter,
    lines: &[&str],
) -> Result<u32, Fail> {
    let raw_value = frontmatter
        .get("questions_start_page")
        .map_or_else(|| "1".to_string(), FrontValue::to_message);
    let raw_value = strip(&raw_value);
    let page = raw_value.parse::<f64>().ok();
    match page {
        Some(1.0) => Ok(1),
        Some(2.0) => Ok(2),
        _ => {
            let line = lines
                .iter()
                .position(|text| text.starts_with("questions_start_page:"))
                .map(|index| index + 1);
            Err(Fail::Parse(QaParseError {
                message: format!(
                    "questions_start_page must be 1 or 2, got {}",
                    quoted(raw_value)
                ),
                location: QaErrorLocation {
                    line,
                    ..QaErrorLocation::default()
                },
            }))
        }
    }
}

/// What the front matter asks to print besides the questions.
struct PrintedExtras {
    show_date: bool,
    show_time_limit: bool,
    heading: Option<String>,
    heading_image: Option<QaImage>,
    subtitle: Option<String>,
    instructions_image: Option<QaPlacedImage>,
    blank_pages: u32,
    page_numbers: PageNumbers,
    footer: Option<String>,
    formula_sheet: Option<String>,
    name_position: NamePosition,
    cover_page: bool,
}

/// Why `text` cannot be the footer line, if it cannot.
fn footer_error(text: &str) -> Option<String> {
    static PAGE_NUMBER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\bpage\s*\d").expect("page number regex"));
    if text.chars().count() > MAX_KEY_FOOTER {
        return Some(format!("write at most {MAX_KEY_FOOTER} characters"));
    }
    // Scanned pages are put in order by the number after the word "page", so
    // "see page 2" in the footer would be taken for the page's own number.
    PAGE_NUMBER.is_match(text).then(|| {
        "leave out \"page\" followed by a number: it would be read as the page's number when \
         scanned pages are put in order"
            .to_string()
    })
}

/// Reads the front matter fields of [`PrintedExtras`]. `lines` are the front
/// matter's, for the line an error points at.
fn parse_printed_extras(frontmatter: &Frontmatter, lines: &[&str]) -> Result<PrintedExtras, Fail> {
    let text = |name: &str| {
        let value = frontmatter.get(name)?.to_text();
        Some(strip(&value).to_string()).filter(|value| !value.is_empty())
    };
    let wrong = |name: &str, message: String| {
        let line = lines
            .iter()
            .position(|text| {
                text.strip_prefix(name)
                    .is_some_and(|rest| rest.starts_with(':'))
            })
            .map(|index| index + 1);
        Fail::Parse(QaParseError {
            message: format!("{name}: {message}"),
            location: QaErrorLocation {
                line,
                ..QaErrorLocation::default()
            },
        })
    };
    // A yes-or-no field; `missing` is what a key that leaves it out means.
    let flag =
        |name: &str, missing: bool| match text(name).map(|value| value.to_lowercase()).as_deref() {
            None => Ok(missing),
            Some("yes" | "true" | "on") => Ok(true),
            Some("no" | "false" | "off") => Ok(false),
            Some(other) => Err(wrong(
                name,
                format!("write yes or no, not {}", quoted(other)),
            )),
        };
    // Quotes around a picture are not part of it: many tools write them,
    // since a value may not start with "!" elsewhere.
    let picture = |name: &str| {
        let value = text(name)?;
        let inner = ['"', '\'']
            .iter()
            .find_map(|&quote| value.strip_prefix(quote)?.strip_suffix(quote));
        Some(inner.unwrap_or(&value).to_string())
    };
    let heading_image = picture("heading_image")
        .map(|value| parse_image(&value).map_err(|message| wrong("heading_image", message)))
        .transpose()?
        // Nobody writes an answer on it.
        .map(|image| QaImage {
            draw: false,
            ..image
        });
    let instructions_image = picture("instructions_image")
        .map(|value| {
            parse_placed_image(&value).map_err(|message| wrong("instructions_image", message))
        })
        .transpose()?;
    let blank_pages = match text("blank_pages") {
        None => 0,
        Some(value) => value
            .parse::<u32>()
            .ok()
            .filter(|&count| count <= MAX_BLANK_PAGES)
            .ok_or_else(|| {
                wrong(
                    "blank_pages",
                    format!(
                        "write a number of pages from 0 to {MAX_BLANK_PAGES}, not {}",
                        quoted(&value)
                    ),
                )
            })?,
    };
    let page_numbers = match text("page_numbers") {
        None => PageNumbers::default(),
        Some(value) => PageNumbers::from_name(&value.to_lowercase()).ok_or_else(|| {
            wrong(
                "page_numbers",
                format!(
                    "write number, page, page_of or none, not {}",
                    quoted(&value)
                ),
            )
        })?,
    };
    let name_position = match text("name_position") {
        None => NamePosition::default(),
        Some(value) => NamePosition::from_name(&value.to_lowercase()).ok_or_else(|| {
            wrong(
                "name_position",
                format!("write center, left or right, not {}", quoted(&value)),
            )
        })?,
    };
    // One printed line: line breaks and runs of spaces become single spaces.
    let footer = text("footer").map(|value| value.split_whitespace().collect::<Vec<_>>().join(" "));
    if let Some(problem) = footer.as_deref().and_then(footer_error) {
        return Err(wrong("footer", problem));
    }
    let formula_sheet = text("formula_sheet");
    if let Some(problem) = formula_sheet.as_deref().and_then(formula_sheet_error) {
        return Err(wrong("formula_sheet", problem.to_string()));
    }
    Ok(PrintedExtras {
        show_date: flag("show_date", true)?,
        show_time_limit: flag("show_time_limit", true)?,
        // Its own spaces and blank lines between lines are kept.
        heading: frontmatter
            .get("heading")
            .map(FrontValue::to_text)
            .filter(|value| !strip(value).is_empty()),
        heading_image,
        subtitle: frontmatter
            .get("subtitle")
            .map(FrontValue::to_text)
            .filter(|value| !strip(value).is_empty()),
        instructions_image,
        blank_pages,
        page_numbers,
        footer,
        formula_sheet,
        name_position,
        cover_page: flag("cover_page", false)?,
    })
}

fn validate_unique_ids(questions: &[QaQuestion], context: Option<&str>) -> Result<(), Fail> {
    let prefix = context.map_or_else(String::new, |c| format!("{c}: "));
    let mut seen: Vec<&str> = Vec::new();

    for question in questions {
        if seen.contains(&question.id.as_str()) {
            return Err(Fail::value(format!(
                "{prefix}duplicate question/subquestion id detected: {}",
                quoted(&question.id)
            )));
        }
        seen.push(&question.id);

        for subquestion in &question.subquestions {
            if seen.contains(&subquestion.id.as_str()) {
                return Err(Fail::value(format!(
                    "{prefix}duplicate question/subquestion id detected: {}",
                    quoted(&subquestion.id)
                )));
            }
            seen.push(&subquestion.id);
        }
    }
    Ok(())
}

fn frontmatter_text(frontmatter: &Frontmatter, key: &str) -> Option<String> {
    let value = frontmatter.get(key)?;
    let text = value
        .to_message()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty()).then_some(text)
}

/// Reads an answer key (the Markdown of a `qa.md`).
pub fn parse_qa_markdown(content: &str) -> Result<QaDocument, QaParseError> {
    parse_document(content).map_err(Fail::into_error)
}

fn parse_document(content: &str) -> Result<QaDocument, Fail> {
    let lines = splitlines(content);
    let (frontmatter, i) = parse_frontmatter(&lines);

    let title = frontmatter.get("title").map(FrontValue::to_text);
    let instructions = frontmatter.get("instructions").map(FrontValue::to_text);
    let continued_page_header = frontmatter
        .get("continued_page_header")
        .map(FrontValue::to_text);
    let questions_start_page = parse_frontmatter_questions_start_page(&frontmatter, &lines[..i])?;
    let date = frontmatter_text(&frontmatter, "date");
    let time_limit = frontmatter_text(&frontmatter, "time_limit");
    let extras = parse_printed_extras(&frontmatter, &lines[..i])?;
    // The document around the questions, which are filled in below.
    let document = QaDocument {
        questions: Vec::new(),
        title,
        instructions,
        continued_page_header,
        versions: Vec::new(),
        version_questions: OrderedMap::new(),
        questions_start_page,
        date,
        time_limit,
        show_date: extras.show_date,
        show_time_limit: extras.show_time_limit,
        heading: extras.heading,
        heading_image: extras.heading_image,
        subtitle: extras.subtitle,
        page_numbers: extras.page_numbers,
        footer: extras.footer,
        instructions_image: extras.instructions_image,
        blank_pages: extras.blank_pages,
        formula_sheet: extras.formula_sheet,
        name_position: extras.name_position,
        cover_page: extras.cover_page,
    };

    let (sections, has_version_headers) = split_version_sections(&lines[i..], i + 1)?;

    if has_version_headers {
        let mut version_questions: OrderedMap<Vec<QaQuestion>> = OrderedMap::new();
        let mut versions: Vec<String> = Vec::new();

        for (label, section_lines, section_start) in sections {
            let Some(label) = label else {
                continue;
            };
            if version_questions.contains_key(&label) {
                return Err(Fail::value(format!(
                    "duplicate version section: {}",
                    quoted(&label)
                )));
            }

            let parsed = match parse_questions_from_bullets(&section_lines, section_start) {
                Ok(parsed) => parsed,
                Err(Fail::Parse(mut error)) => {
                    error.location.version = label;
                    return Err(Fail::Parse(error));
                }
                Err(other) => return Err(other),
            };
            validate_unique_ids(&parsed, Some(&format!("version {label}")))?;
            version_questions.insert(label.clone(), parsed);
            versions.push(label);
        }

        let Some(first) = versions.first() else {
            return Err(Fail::value("no version sections found"));
        };
        let questions = version_questions.get(first).cloned().unwrap_or_default();
        return Ok(QaDocument {
            questions,
            versions,
            version_questions,
            ..document
        });
    }

    let questions = parse_questions_from_bullets(&lines[i..], i + 1)?;
    validate_unique_ids(&questions, None)?;

    Ok(QaDocument {
        questions,
        ..document
    })
}

/// Lines the parser read in a way the teacher may not expect: a line joined to
/// the one above it, a setting it does not know, a section it ignores.
pub fn qa_line_notes(content: &str) -> Result<Vec<QaLineNote>, QaParseError> {
    line_notes(content).map_err(Fail::into_error)
}

fn line_notes(content: &str) -> Result<Vec<QaLineNote>, Fail> {
    let lines = splitlines(content);
    let mut notes: Vec<QaLineNote> = Vec::new();
    let (_, body_start) = parse_frontmatter(&lines);
    for (index, line) in lines
        .iter()
        .copied()
        .enumerate()
        .take(body_start.saturating_sub(1))
        .skip(1)
    {
        if line != super::text::lstrip(line) {
            continue;
        }
        let Some((name, _)) = line.split_once(':') else {
            continue;
        };
        let name = strip(name);
        if !name.is_empty() && !FRONTMATTER_KEYS.contains(&name) {
            notes.push(QaLineNote {
                line: index + 1,
                kind: QaLineNoteKind::Ignored,
                message: format!("Ignored: {} is not a supported setting.", quoted(name)),
            });
        }
    }

    let (sections, _) = split_version_sections(&lines[body_start..], body_start + 1)?;
    for (_, section_lines, section_start) in &sections {
        for item in parse_bullet_items(section_lines, *section_start)? {
            collect_question_notes(&item, &mut notes, false);
        }
    }
    notes.sort_by_key(|note| note.line);
    Ok(notes)
}

fn continuation_notes(item: &BulletItem) -> Vec<QaLineNote> {
    item.continuation_lines
        .iter()
        .map(|line| QaLineNote {
            line: *line,
            kind: QaLineNoteKind::Continuation,
            message: format!(
                "Joined to line {}. Start it with '- ' to make a new item.",
                item.line_no
            ),
        })
        .collect()
}

fn collect_continuation_notes(item: &BulletItem, notes: &mut Vec<QaLineNote>) {
    notes.extend(continuation_notes(item));
    for child in &item.children {
        collect_continuation_notes(child, notes);
    }
}

fn collect_question_notes(item: &BulletItem, notes: &mut Vec<QaLineNote>, nested: bool) {
    notes.extend(continuation_notes(item));
    for child in &item.children {
        let section_name = section_key(child);
        if IGNORED_SECTIONS.contains(&section_name.as_str()) {
            notes.push(QaLineNote {
                line: child.line_no,
                kind: QaLineNoteKind::Ignored,
                message: format!(
                    "Ignored: {} sections are not used for grading.",
                    quoted(&strip_bold(&child.text))
                ),
            });
        } else if is_question_section(&section_name) || is_outcome_item(child) {
            collect_continuation_notes(child, notes);
        } else if !nested {
            collect_question_notes(child, notes, true);
        }
    }
}
