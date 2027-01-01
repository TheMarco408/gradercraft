//! Rubrics: reading the `**Rubric**` section, checking it, and flattening it
//! into the options the grading sidebar lists. Also here: turning such flat
//! options back into a rubric ([`replace_qa_rubric_options`]).
//!
//! Criteria under Partially Correct may stand in named groups:
//!
//! ```text
//! - Partially Correct
//!   - **Group** Syntax
//!     - Missing semicolon (-1)
//!   - **Group** Logic (pick one)
//!     - Mostly correct (-1)
//!     - Minimally correct (-3)
//! ```
//!
//! A grade is saved by its criterion's label, with the group's name in it:
//! `Partially Correct - Syntax - Missing semicolon`.

use std::sync::LazyLock;

use regex::Regex;

use super::bullets::{BulletItem, section_values, strip_bold};
use super::error::{Fail, QaEditError, QaErrorLocation, QaParseError};
use super::model::{QaDocument, QaQuestion, QaRubricFlatOption, QaRubricItem, SourceLine};
use super::points::Points;
use super::queries::find_qa_question;
use super::scoring::{RubricOptionKind, RubricSelectionMode, ScoringMode, rubric_scoring_mode};
use super::text::{format_g, format_g_signed, quoted, strip};

pub(crate) static RUBRIC_OPTION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?P<label>.+?)\s*(?:\(\s*(?P<paren>[+-]?[0-9]+(?:\.[0-9]+)?)\s*(?:points?)?\s*\)|:\s*(?P<colon>[+-]?[0-9]+(?:\.[0-9]+)?)\s*(?:points?)?)\s*$",
    )
    .expect("rubric option regex")
});
static RUBRIC_COMMENT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)^\*\*\s*Comment\s*\*\*\s*(?P<text>.*)$").expect("comment regex")
});

/// `**Group** Logic (pick one)`: the name, and whether only one criterion of
/// the group may be chosen.
static RUBRIC_GROUP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?is)^\*\*\s*Group\s*:?\s*\*\*\s*:?\s*(?P<name>.*?)\s*(?P<one>\(\s*pick\s+one\s*\))?\s*$",
    )
    .expect("group regex")
});

/// What stands between the parts of a saved label.
const LABEL_SEPARATOR: &str = " - ";

const EPS: f64 = 1e-6;

fn is_bonus(item: &QaRubricItem) -> bool {
    item.label == "Bonus"
}

fn rubric_item(
    label: String,
    source_line: usize,
    points_delta: Option<f64>,
    notes: Vec<String>,
    subitems: Vec<QaRubricItem>,
    default_comment: Option<String>,
) -> QaRubricItem {
    QaRubricItem {
        label,
        points_delta,
        notes,
        subitems,
        default_comment,
        source_line: SourceLine(Some(source_line)),
        ..QaRubricItem::default()
    }
}

/// A group's name on one line, without spaces at its ends.
pub(crate) fn group_name(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reads a `**Group**` bullet with its criteria; `None` when `item` is
/// something else.
fn parse_rubric_group(item: &BulletItem) -> Result<Option<QaRubricItem>, Fail> {
    let Some(matched) = RUBRIC_GROUP_RE.captures(strip(&item.text)) else {
        return Ok(None);
    };
    let mut subitems = Vec::new();
    let mut notes = Vec::new();
    for child in &item.children {
        if RUBRIC_GROUP_RE.is_match(strip(&child.text)) {
            return Err(at_line(
                format!(
                    "a rubric group can't be inside another group (line {})",
                    child.line_no
                ),
                child.line_no,
            ));
        }
        if RUBRIC_OPTION_RE.is_match(strip(&child.text)) {
            subitems.push(parse_rubric_subitem(child)?);
            continue;
        }
        if !strip(&child.text).is_empty() {
            notes.push(strip(&child.text).to_string());
        }
        notes.extend(section_values(child));
    }
    let name = group_name(&strip_bold(&matched["name"]));
    Ok(Some(QaRubricItem {
        group: true,
        pick_one: matched.name("one").is_some(),
        ..rubric_item(name, item.line_no, None, notes, subitems, None)
    }))
}

/// An error that points at a line of the answer key.
fn at_line(message: String, line_no: usize) -> Fail {
    Fail::Parse(QaParseError::at_line(message, line_no))
}

fn parse_rubric_label_and_delta(
    text: &str,
    line_no: usize,
    require_delta: bool,
) -> Result<(String, Option<f64>), Fail> {
    if let Some(matched) = RUBRIC_OPTION_RE.captures(strip(text)) {
        let label = strip_bold(matched.name("label").map_or("", |m| m.as_str()));
        if label.is_empty() {
            return Err(Fail::value(format!(
                "rubric option at line {line_no} is missing a label"
            )));
        }
        let delta_raw = matched
            .name("paren")
            .or_else(|| matched.name("colon"))
            .map(|m| m.as_str());
        let Some(delta_raw) = delta_raw else {
            return Err(Fail::value(format!(
                "rubric option at line {line_no} is missing points"
            )));
        };
        return Ok((label, Some(delta_raw.parse::<f64>().unwrap_or(f64::NAN))));
    }

    let label = strip_bold(text);
    if label.is_empty() {
        return Err(Fail::value(format!(
            "rubric option at line {line_no} is missing a label"
        )));
    }
    if require_delta {
        return Err(Fail::value(format!(
            "invalid rubric option at line {line_no}: {}. Use 'Label (+/-N)' or 'Label: +/-N'.",
            quoted(text)
        )));
    }
    Ok((label, None))
}

/// The canonical category for a label ("wrong" is "Incorrect").
pub(crate) fn canonical_rubric_category(label: &str) -> Option<&'static str> {
    let normalized = strip(label)
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    match normalized.as_str() {
        "correct" => Some("Correct"),
        "partially correct" | "partially incorrect" | "partial" => Some("Partially Correct"),
        "incorrect" | "wrong" => Some("Incorrect"),
        "bonus" | "extra credit" => Some("Bonus"),
        _ => None,
    }
}

fn extract_rubric_comment(child: &BulletItem) -> Option<String> {
    let matched = RUBRIC_COMMENT_RE.captures(strip(&child.text))?;
    let mut parts = vec![strip(&matched["text"]).to_string()];
    parts.extend(section_values(child));
    let comment = strip(
        &parts
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
    )
    .to_string();
    (!comment.is_empty()).then_some(comment)
}

fn parse_rubric_subitem(item: &BulletItem) -> Result<QaRubricItem, Fail> {
    let (label, points_delta) = parse_rubric_label_and_delta(&item.text, item.line_no, true)?;
    let mut default_comment: Option<String> = None;
    let mut notes = Vec::new();
    for child in &item.children {
        if strip(&child.text).is_empty() {
            continue;
        }
        let comment = extract_rubric_comment(child);
        if comment.is_some() && default_comment.is_none() {
            default_comment = comment;
            continue;
        }
        notes.push(strip(&child.text).to_string());
    }
    Ok(rubric_item(
        label,
        item.line_no,
        points_delta,
        notes,
        Vec::new(),
        default_comment,
    ))
}

fn parse_rubric_category(item: &BulletItem) -> Result<QaRubricItem, Fail> {
    let (label, points_delta) = parse_rubric_label_and_delta(&item.text, item.line_no, false)?;

    let Some(canonical) = canonical_rubric_category(&label) else {
        return Err(Fail::value(format!(
            "invalid rubric category at line {}: {}. \
             Top-level rubric categories must be Correct, Partially Correct, or Incorrect.",
            item.line_no,
            quoted(&item.text)
        )));
    };

    let mut notes = Vec::new();
    let mut subitems = Vec::new();
    let mut default_comment: Option<String> = None;
    for child in &item.children {
        // Before the criteria: a group's name may end like points.
        if let Some(group) = parse_rubric_group(child)? {
            if canonical != "Partially Correct" {
                return Err(at_line(
                    format!(
                        "rubric groups go under Partially Correct, not under {canonical} (line {})",
                        child.line_no
                    ),
                    child.line_no,
                ));
            }
            subitems.push(group);
            continue;
        }
        if RUBRIC_OPTION_RE.is_match(strip(&child.text)) {
            subitems.push(parse_rubric_subitem(child)?);
            continue;
        }

        let comment = extract_rubric_comment(child);
        if comment.is_some() && default_comment.is_none() {
            default_comment = comment;
            continue;
        }

        if !strip(&child.text).is_empty() {
            notes.push(strip(&child.text).to_string());
        }
        notes.extend(section_values(child));
    }

    Ok(rubric_item(
        canonical.to_string(),
        item.line_no,
        points_delta,
        notes,
        subitems,
        default_comment,
    ))
}

/// A `**Rubric**` section: one each of Correct, Partially Correct and
/// Incorrect (and any Bonus).
pub(crate) fn parse_rubric_section(item: &BulletItem) -> Result<Vec<QaRubricItem>, Fail> {
    if item.children.is_empty() {
        return Err(Fail::value(format!(
            "rubric section at line {} must contain at least one rubric option",
            item.line_no
        )));
    }

    let rubric = item
        .children
        .iter()
        .map(parse_rubric_category)
        .collect::<Result<Vec<_>, _>>()?;

    let count = |label: &str| rubric.iter().filter(|r| r.label == label).count();
    let required = ["Correct", "Partially Correct", "Incorrect"];

    let duplicates: Vec<&str> = required.iter().copied().filter(|l| count(l) > 1).collect();
    if !duplicates.is_empty() {
        return Err(Fail::value(format!(
            "rubric section must contain exactly one top-level \
             Correct, Partially Correct, and Incorrect item; duplicates: {}",
            duplicates.join(", ")
        )));
    }

    let missing: Vec<&str> = required.iter().copied().filter(|l| count(l) == 0).collect();
    if !missing.is_empty() {
        return Err(Fail::value(format!(
            "rubric section must contain exactly one top-level \
             Correct, Partially Correct, and Incorrect item; missing: {}",
            missing.join(", ")
        )));
    }

    Ok(rubric)
}

/// Where `item` (found by identity) is: its place in the rubric, then in its
/// category, then in its group.
fn rubric_path(rubric: &[QaRubricItem], item: &QaRubricItem) -> Option<Vec<usize>> {
    rubric.iter().enumerate().find_map(|(index, parent)| {
        if std::ptr::eq(parent, item) {
            return Some(vec![index]);
        }
        let mut path = rubric_path(&parent.subitems, item)?;
        path.insert(0, index);
        Some(path)
    })
}

/// An error that points at `item` (found by identity) in `rubric`.
fn rubric_error(message: String, rubric: &[QaRubricItem], item: &QaRubricItem) -> Fail {
    let path = rubric_path(rubric, item);
    debug_assert!(path.is_some(), "a rubric error refers to its rubric");
    Fail::Parse(QaParseError {
        message,
        location: QaErrorLocation {
            line: item.source_line.0,
            rubric_path: path,
            ..QaErrorLocation::default()
        },
    })
}

/// Checks the groups of a rubric: where they are, their names, that each has
/// criteria, and that no two criteria would be saved under the same label.
fn validate_groups(rubric: &[QaRubricItem], context: &str) -> Result<(), Fail> {
    for category in rubric {
        let refuse = |message: String, item: &QaRubricItem| {
            Err(rubric_error(format!("{context} {message}"), rubric, item))
        };
        if category.group {
            return refuse("rubric groups go under Partially Correct".into(), category);
        }
        let groups: Vec<&QaRubricItem> = category.subitems.iter().filter(|i| i.group).collect();
        if groups.is_empty() {
            continue;
        }
        if category.label != "Partially Correct" {
            return refuse("rubric groups go under Partially Correct".into(), groups[0]);
        }
        let mut names: Vec<String> = Vec::new();
        for group in groups {
            let name = quoted(&group.label);
            if strip(&group.label).is_empty() {
                return refuse("has a rubric group without a name".into(), group);
            }
            if group.points_delta.is_some() || RUBRIC_OPTION_RE.is_match(&group.label) {
                return refuse(
                    format!(
                        "rubric group {name} can't have points of its own; \
                         give points to the criteria in it"
                    ),
                    group,
                );
            }
            // Saved labels are put together with this, so a name with it
            // could be read as a group and a criterion.
            if format!(" {} ", group.label).contains(LABEL_SEPARATOR) {
                return refuse(
                    format!("rubric group {name} can't have a dash between spaces in its name"),
                    group,
                );
            }
            // Capitals don't count: an AI's answer is matched without them.
            let plain = group.label.to_lowercase();
            if names.contains(&plain) {
                return refuse(
                    format!("has two rubric groups called {name}; give each its own name"),
                    group,
                );
            }
            names.push(plain);
            if group.subitems.is_empty() {
                return refuse(
                    format!("rubric group {name} has no criteria; add one or remove the group"),
                    group,
                );
            }
            if let Some(inner) = group.subitems.iter().find(|inner| inner.group) {
                return refuse("has a rubric group inside another group".into(), inner);
            }
        }
        // Two criteria with one label could not be told apart in a grade.
        let mut labels: Vec<String> = Vec::new();
        for item in &category.subitems {
            let criteria = if item.group {
                item.subitems.as_slice()
            } else {
                std::slice::from_ref(item)
            };
            for criterion in criteria {
                let label = if item.group {
                    format!("{}{LABEL_SEPARATOR}{}", item.label, criterion.label)
                } else {
                    criterion.label.clone()
                }
                .to_lowercase();
                if labels.contains(&label) {
                    return refuse(
                        format!(
                            "has the rubric criterion {} twice; give each its own name",
                            quoted(&criterion.label)
                        ),
                        criterion,
                    );
                }
                labels.push(label);
            }
        }
    }
    Ok(())
}

/// The most the criteria of a category can give or take together: of a group
/// to pick one from, only the largest counts.
fn criteria_total(category: &QaRubricItem) -> f64 {
    let points = |item: &QaRubricItem| item.points_delta.unwrap_or(0.0);
    category
        .subitems
        .iter()
        .map(|item| match (item.group, item.pick_one) {
            (false, _) => points(item),
            (true, false) => item.subitems.iter().map(points).sum(),
            (true, true) => item
                .subitems
                .iter()
                .map(points)
                .max_by(|a, b| a.abs().total_cmp(&b.abs()))
                .unwrap_or(0.0),
        })
        .sum()
}

fn rubric_effective_deltas(rubric: &[QaRubricItem], context: &str) -> Result<Vec<f64>, Fail> {
    let mut deltas = Vec::new();

    for item in rubric {
        if is_bonus(item) {
            continue;
        }
        if !item.subitems.is_empty() {
            let mut sub_deltas = Vec::new();
            for sub in item.criteria() {
                let Some(delta) = sub.points_delta else {
                    return Err(rubric_error(
                        format!(
                            "{context} rubric subitem {} is missing points",
                            quoted(&sub.label)
                        ),
                        rubric,
                        sub,
                    ));
                };
                sub_deltas.push(delta);
            }

            if let Some(item_delta) = item.points_delta {
                let total = criteria_total(item);
                if (total - item_delta).abs() > EPS {
                    return Err(rubric_error(
                        format!(
                            "{context} rubric item {} has points {} but subitems sum to {}",
                            quoted(&item.label),
                            format_g_signed(item_delta),
                            format_g_signed(total)
                        ),
                        rubric,
                        item,
                    ));
                }
            }

            deltas.extend(sub_deltas);
            continue;
        }

        let Some(delta) = item.points_delta else {
            return Err(rubric_error(
                format!(
                    "{context} rubric item {} must include points or weighted subitems",
                    quoted(&item.label)
                ),
                rubric,
                item,
            ));
        };
        deltas.push(delta);
    }

    Ok(deltas)
}

fn validate_correct_and_incorrect_shortcuts(
    rubric: &[QaRubricItem],
    points: f64,
    mode: ScoringMode,
    context: &str,
) -> Result<(), Fail> {
    let by_label = |label: &str| rubric.iter().rev().find(|item| item.label == label);
    let (Some(correct), Some(incorrect)) = (by_label("Correct"), by_label("Incorrect")) else {
        return Ok(());
    };
    let (Some(correct_delta), Some(incorrect_delta)) =
        (correct.points_delta, incorrect.points_delta)
    else {
        return Ok(());
    };

    if mode == ScoringMode::PositiveAwards {
        if (correct_delta - points).abs() > EPS {
            return Err(rubric_error(
                format!(
                    "{context} Correct rubric item must award +{} points",
                    format_g(points)
                ),
                rubric,
                correct,
            ));
        }
        if incorrect_delta.abs() > EPS {
            return Err(rubric_error(
                format!("{context} Incorrect rubric item must award +0 points"),
                rubric,
                incorrect,
            ));
        }
        return Ok(());
    }

    if correct_delta.abs() > EPS {
        return Err(rubric_error(
            format!("{context} Correct rubric item must have +0 points"),
            rubric,
            correct,
        ));
    }
    if (incorrect_delta + points).abs() > EPS {
        return Err(rubric_error(
            format!(
                "{context} Incorrect rubric item must deduct -{} points",
                format_g(points)
            ),
            rubric,
            incorrect,
        ));
    }
    Ok(())
}

/// Criteria award (+) when the rubric awards, deduct (-) when it deducts.
///
/// They need not add up to the question's points: the score stops at 0 or at
/// the full points.
fn validate_criteria_one_sign(
    rubric: &[QaRubricItem],
    deltas: &[f64],
    context: &str,
) -> Result<(), Fail> {
    let awards = deltas.iter().any(|v| *v > EPS);
    let deducts = deltas.iter().any(|v| *v < -EPS);
    if !(awards && deducts) {
        return Ok(());
    }
    for item in rubric {
        if is_bonus(item) || item.subitems.is_empty() {
            continue;
        }
        return Err(rubric_error(
            format!(
                "{context} rubric item {} mixes awards (+) and deductions (-); use one scoring method",
                quoted(&item.label)
            ),
            rubric,
            item,
        ));
    }
    Ok(())
}

/// Checks a parsed rubric against the question's points.
pub(crate) fn validate_rubric_points(
    rubric: &[QaRubricItem],
    points: Points,
    context: &str,
) -> Result<(), Fail> {
    if rubric.is_empty() {
        return Ok(());
    }
    validate_groups(rubric, context)?;
    let points = points.value();

    let deltas = rubric_effective_deltas(rubric, context)?;
    if deltas.is_empty() {
        return Ok(());
    }

    for item in rubric.iter().filter(|item| !is_bonus(item)) {
        for criterion in std::iter::once(item).chain(item.criteria()) {
            if let Some(value) = criterion.points_delta
                && (!value.is_finite() || value.abs() > points)
            {
                return Err(rubric_error(
                    format!(
                        "{context} rubric item {} must stay within -{} to +{} points",
                        quoted(&criterion.label),
                        format_g(points),
                        format_g(points)
                    ),
                    rubric,
                    criterion,
                ));
            }
        }
    }

    let mode = rubric_scoring_mode(&deltas);
    validate_correct_and_incorrect_shortcuts(rubric, points, mode, context)?;
    validate_criteria_one_sign(rubric, &deltas, context)
}

/// The rubric as a flat list of options: the base ones, then the bonus ones.
pub fn flatten_rubric_options(rubric_items: &[QaRubricItem]) -> Vec<QaRubricFlatOption> {
    let options = flatten(rubric_items, &[], None);
    let (bonus, base): (Vec<_>, Vec<_>) = options
        .into_iter()
        .partition(|option| option.kind == RubricOptionKind::Bonus);
    base.into_iter().chain(bonus).collect()
}

/// The options under `items`, whose parents are `parent_labels`; `group` is
/// the group they stand in.
fn flatten(
    items: &[QaRubricItem],
    parent_labels: &[String],
    group: Option<&QaRubricItem>,
) -> Vec<QaRubricFlatOption> {
    let mut options = Vec::new();
    for item in items {
        let labels: Vec<String> =
            if parent_labels == ["Partially Correct"] && item.label == "Partially Correct" {
                parent_labels.to_vec()
            } else {
                parent_labels
                    .iter()
                    .cloned()
                    .chain([item.label.clone()])
                    .collect()
            };
        if !item.subitems.is_empty() {
            options.extend(flatten(
                &item.subitems,
                &labels,
                item.group.then_some(item).or(group),
            ));
            continue;
        }

        let Some(points_delta) = item.points_delta else {
            continue;
        };
        let kind = flat_option_kind(&labels);
        let checklist = kind == RubricOptionKind::Bonus
            || parent_labels
                .first()
                .is_some_and(|first| first == "Partially Correct");
        options.push(QaRubricFlatOption {
            label: labels.join(LABEL_SEPARATOR),
            points_delta,
            kind,
            selection_mode: if checklist {
                RubricSelectionMode::Checklist
            } else {
                RubricSelectionMode::Exclusive
            },
            default_comment: item.default_comment.clone(),
            group: group.map(|group| group.label.clone()),
            pick_one: group.is_some_and(|group| group.pick_one),
        });
    }
    options
}

fn flat_option_kind(labels: &[String]) -> RubricOptionKind {
    if labels == ["Correct"] {
        RubricOptionKind::Correct
    } else if labels == ["Incorrect"] {
        RubricOptionKind::Incorrect
    } else if labels.first().is_some_and(|first| first == "Bonus") {
        RubricOptionKind::Bonus
    } else {
        RubricOptionKind::Partial
    }
}

/// Sets the rubric of a question or part from the flat options the grading
/// sidebar edits. The rubric is checked against the question's points.
pub fn replace_qa_rubric_options(
    document: &mut QaDocument,
    question_id: &str,
    options: &[QaRubricFlatOption],
    version: Option<&str>,
) -> Result<(), QaEditError> {
    let points = find_qa_question(document, question_id, version)?.points();
    let rubric = rubric_from_flat_options(options)?;
    validate_rubric_points(
        &rubric,
        points,
        &format!("question {}", quoted(question_id)),
    )?;

    let versioned = !document.version_questions.is_empty();
    let selected = if versioned {
        match version {
            Some(version) => version.to_string(),
            None => document
                .versions
                .first()
                .or_else(|| document.version_questions.keys().next())
                .cloned()
                .unwrap_or_default(),
        }
    } else {
        String::new()
    };
    let questions: &mut Vec<QaQuestion> = if versioned {
        document
            .version_questions
            .get_mut(&selected)
            .expect("find_qa_question found the version")
    } else {
        &mut document.questions
    };
    'found: for question in questions.iter_mut() {
        if question.id == question_id {
            question.rubric = rubric;
            break 'found;
        }
        for subquestion in &mut question.subquestions {
            if subquestion.id == question_id {
                subquestion.rubric = rubric;
                break 'found;
            }
        }
    }
    if versioned {
        // `questions` is the first version's questions.
        let first = document
            .versions
            .first()
            .or_else(|| document.version_questions.keys().next())
            .cloned()
            .unwrap_or_default();
        if let Some(first_questions) = document.version_questions.get(&first) {
            document.questions = first_questions.clone();
        }
    }
    Ok(())
}

fn rubric_from_flat_options(options: &[QaRubricFlatOption]) -> Result<Vec<QaRubricItem>, Fail> {
    if options.is_empty() {
        return Err(Fail::value("rubric must include at least one option"));
    }

    let labels: Vec<&str> = options.iter().map(|option| strip(&option.label)).collect();
    if labels.iter().any(|label| label.is_empty()) {
        return Err(Fail::value("rubric option labels cannot be blank"));
    }
    let mut unique = labels.clone();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() != labels.len() {
        return Err(Fail::value("rubric option labels must be unique"));
    }

    let correct: Vec<&QaRubricFlatOption> = options
        .iter()
        .filter(|option| strip(&option.label) == "Correct")
        .collect();
    if correct.len() != 1 {
        return Err(Fail::value(
            "rubric must contain exactly one Correct option",
        ));
    }
    let incorrect: Vec<&QaRubricFlatOption> = options
        .iter()
        .filter(|option| strip(&option.label) == "Incorrect")
        .collect();
    if incorrect.len() != 1 {
        return Err(Fail::value(
            "rubric must contain exactly one Incorrect option",
        ));
    }

    let partial: Vec<&QaRubricFlatOption> = options
        .iter()
        .filter(|option| option.kind == RubricOptionKind::Partial)
        .collect();
    if partial.is_empty() {
        return Err(Fail::value(
            "rubric must include at least one partial-credit option",
        ));
    }

    let bonus: Vec<&QaRubricFlatOption> = options
        .iter()
        .filter(|option| option.kind == RubricOptionKind::Bonus)
        .collect();

    let leaf = leaf_item;

    let mut rubric = vec![
        leaf(correct[0], "Correct".to_string()),
        partial_rubric_item(&partial)?,
    ];

    if !bonus.is_empty() {
        let mut subitems = Vec::new();
        for option in &bonus {
            subitems.push(leaf(option, bonus_subitem_label(&option.label)?));
        }
        rubric.push(QaRubricItem {
            label: "Bonus".to_string(),
            subitems,
            ..QaRubricItem::default()
        });
    }

    rubric.push(leaf(incorrect[0], "Incorrect".to_string()));
    Ok(rubric)
}

/// The rubric item of one option, under its own name `label`.
fn leaf_item(option: &QaRubricFlatOption, label: String) -> QaRubricItem {
    QaRubricItem {
        label,
        points_delta: Some(option.points_delta),
        default_comment: option.default_comment.clone(),
        ..QaRubricItem::default()
    }
}

fn partial_rubric_item(partial: &[&QaRubricFlatOption]) -> Result<QaRubricItem, Fail> {
    if let [option] = partial
        && canonical_rubric_category(strip(&option.label)) == Some("Partially Correct")
        && option.selection_mode == RubricSelectionMode::Exclusive
    {
        return Ok(leaf_item(option, "Partially Correct".to_string()));
    }

    let mut subitems: Vec<QaRubricItem> = Vec::new();
    for option in partial {
        let label = partial_subitem_label(&option.label)?;
        let Some(name) = &option.group else {
            subitems.push(leaf_item(option, label));
            continue;
        };
        // The label of a criterion in a group starts with the group's name.
        let label = label
            .strip_prefix(name.as_str())
            .and_then(|rest| rest.strip_prefix(LABEL_SEPARATOR))
            .map_or(label.clone(), |rest| strip(rest).to_string());
        let criterion = leaf_item(option, label);
        match subitems.iter_mut().find(|i| i.group && i.label == *name) {
            Some(group) => {
                group.pick_one |= option.pick_one;
                group.subitems.push(criterion);
            }
            None => subitems.push(QaRubricItem {
                label: name.clone(),
                group: true,
                pick_one: option.pick_one,
                subitems: vec![criterion],
                ..QaRubricItem::default()
            }),
        }
    }
    Ok(QaRubricItem {
        label: "Partially Correct".to_string(),
        subitems,
        ..QaRubricItem::default()
    })
}

/// The name of an item under "Partially Correct". A name such as "Correct" is
/// not refused here.
fn partial_subitem_label(label: &str) -> Result<String, Fail> {
    let mut stripped = strip(label);
    if let Some(rest) = stripped.strip_prefix("Partially Correct - ") {
        stripped = strip(rest);
    }
    if stripped.is_empty() {
        return Err(Fail::value(
            "partial-credit rubric option labels cannot be blank",
        ));
    }
    Ok(stripped.to_string())
}

fn bonus_subitem_label(label: &str) -> Result<String, Fail> {
    let mut stripped = strip(label);
    if let Some(rest) = stripped.strip_prefix("Bonus - ") {
        stripped = strip(rest);
    }
    if stripped.is_empty() {
        return Err(Fail::value("bonus rubric option labels cannot be blank"));
    }
    Ok(stripped.to_string())
}
