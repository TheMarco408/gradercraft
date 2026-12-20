//! Rubrics: reading the `**Rubric**` section, checking it, and flattening it
//! into the options the grading sidebar lists. Also here: turning such flat
//! options back into a rubric ([`replace_qa_rubric_options`]).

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
    }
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

/// An error that points at `item` (found by identity) in `rubric`.
fn rubric_error(message: String, rubric: &[QaRubricItem], item: &QaRubricItem) -> Fail {
    for (index, parent) in rubric.iter().enumerate() {
        if std::ptr::eq(parent, item) {
            return Fail::Parse(QaParseError {
                message,
                location: QaErrorLocation {
                    line: item.source_line.0,
                    rubric_path: Some(vec![index]),
                    ..QaErrorLocation::default()
                },
            });
        }
        for (subindex, child) in parent.subitems.iter().enumerate() {
            if std::ptr::eq(child, item) {
                return Fail::Parse(QaParseError {
                    message,
                    location: QaErrorLocation {
                        line: item.source_line.0,
                        rubric_path: Some(vec![index, subindex]),
                        ..QaErrorLocation::default()
                    },
                });
            }
        }
    }
    unreachable!("a rubric error must refer to an item in the rubric")
}

fn rubric_effective_deltas(rubric: &[QaRubricItem], context: &str) -> Result<Vec<f64>, Fail> {
    let mut deltas = Vec::new();

    for item in rubric {
        if is_bonus(item) {
            continue;
        }
        if !item.subitems.is_empty() {
            let mut sub_deltas = Vec::new();
            for sub in &item.subitems {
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
                let total: f64 = sub_deltas.iter().sum();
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
    let points = points.value();

    let deltas = rubric_effective_deltas(rubric, context)?;
    if deltas.is_empty() {
        return Ok(());
    }

    for item in rubric.iter().filter(|item| !is_bonus(item)) {
        for criterion in std::iter::once(item).chain(item.subitems.iter()) {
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
    let options = flatten(rubric_items, &[]);
    let (bonus, base): (Vec<_>, Vec<_>) = options
        .into_iter()
        .partition(|option| option.kind == RubricOptionKind::Bonus);
    base.into_iter().chain(bonus).collect()
}

fn flatten(items: &[QaRubricItem], parent_labels: &[String]) -> Vec<QaRubricFlatOption> {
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
            options.extend(flatten(&item.subitems, &labels));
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
            label: labels.join(" - "),
            points_delta,
            kind,
            selection_mode: if checklist {
                RubricSelectionMode::Checklist
            } else {
                RubricSelectionMode::Exclusive
            },
            default_comment: item.default_comment.clone(),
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

    let leaf = |option: &QaRubricFlatOption, label: String| QaRubricItem {
        label,
        points_delta: Some(option.points_delta),
        notes: Vec::new(),
        subitems: Vec::new(),
        default_comment: option.default_comment.clone(),
        source_line: SourceLine::default(),
    };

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
            points_delta: None,
            notes: Vec::new(),
            subitems,
            default_comment: None,
            source_line: SourceLine::default(),
        });
    }

    rubric.push(leaf(incorrect[0], "Incorrect".to_string()));
    Ok(rubric)
}

fn partial_rubric_item(partial: &[&QaRubricFlatOption]) -> Result<QaRubricItem, Fail> {
    if let [option] = partial
        && canonical_rubric_category(strip(&option.label)) == Some("Partially Correct")
        && option.selection_mode == RubricSelectionMode::Exclusive
    {
        return Ok(QaRubricItem {
            label: "Partially Correct".to_string(),
            points_delta: Some(option.points_delta),
            notes: Vec::new(),
            subitems: Vec::new(),
            default_comment: option.default_comment.clone(),
            source_line: SourceLine::default(),
        });
    }

    let mut subitems = Vec::new();
    for option in partial {
        subitems.push(QaRubricItem {
            label: partial_subitem_label(&option.label)?,
            points_delta: Some(option.points_delta),
            notes: Vec::new(),
            subitems: Vec::new(),
            default_comment: option.default_comment.clone(),
            source_line: SourceLine::default(),
        });
    }
    Ok(QaRubricItem {
        label: "Partially Correct".to_string(),
        points_delta: None,
        notes: Vec::new(),
        subitems,
        default_comment: None,
        source_line: SourceLine::default(),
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
