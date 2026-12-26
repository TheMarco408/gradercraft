//! Read-only questions about a parsed answer key: find a question, its type,
//! its rubric options, its outcomes and points.

use super::error::QaLookupError;
use super::model::{OrderedMap, QaDocument, QaItem, QaQuestion, QaRubricFlatOption};
use super::numeric::parse_numeric_answers;
use super::question_types::QuestionType;
use super::rubric::flatten_rubric_options;
use super::text::quoted;

/// The questions of `version`; the first version when `version` is `None`;
/// the plain questions when the key has no versions.
pub fn questions_for_version<'a>(
    document: &'a QaDocument,
    version: Option<&str>,
) -> Result<&'a [QaQuestion], QaLookupError> {
    if document.version_questions.is_empty() {
        return Ok(&document.questions);
    }

    let selected = match version {
        Some(version) => version.to_string(),
        None => document
            .versions
            .first()
            .or_else(|| document.version_questions.keys().next())
            .cloned()
            .unwrap_or_default(),
    };

    match document.version_questions.get(&selected) {
        Some(questions) => Ok(questions),
        None => {
            let available: Vec<&str> = document
                .version_questions
                .keys()
                .map(String::as_str)
                .collect();
            Err(QaLookupError(format!(
                "version {} not found in QA file. Available versions: {}",
                quoted(&selected),
                available.join(", ")
            )))
        }
    }
}

/// The question or part with this id.
pub fn find_qa_question<'a>(
    document: &'a QaDocument,
    question_id: &str,
    version: Option<&str>,
) -> Result<QaItem<'a>, QaLookupError> {
    for question in questions_for_version(document, version)? {
        if question.id == question_id {
            return Ok(QaItem::Question(question));
        }
        for subquestion in &question.subquestions {
            if subquestion.id == question_id {
                return Ok(QaItem::Subquestion(subquestion));
            }
        }
    }
    Err(QaLookupError(format!(
        "question not found in QA file: {question_id}"
    )))
}

/// How a question is answered: select-all, one choice, a number or free text.
pub fn qa_question_type(question: QaItem<'_>) -> QuestionType {
    if question.select_all() || !question.correct_choice_labels().is_empty() {
        return QuestionType::MultipleAnswer;
    }
    if !question.choices().is_empty() || question.correct_choice_label().is_some() {
        return QuestionType::MultipleChoice;
    }
    if question.has_subquestions() {
        return QuestionType::FreeResponse;
    }
    if parse_numeric_answers(question.answers()).is_some() {
        return QuestionType::Numeric;
    }
    QuestionType::FreeResponse
}

/// The rubric options of a question or part, as the sidebar lists them.
pub fn qa_rubric_options_for_question(
    document: &QaDocument,
    question_id: &str,
    version: Option<&str>,
) -> Result<Vec<QaRubricFlatOption>, QaLookupError> {
    let question = find_qa_question(document, question_id, version)?;
    Ok(flatten_rubric_options(question.rubric()))
}

fn every_question(document: &QaDocument) -> impl Iterator<Item = &QaQuestion> {
    document
        .questions
        .iter()
        .chain(document.version_questions.values().flatten())
}

/// The outcomes of every graded id (a question without parts, or each part),
/// merged over all versions. Ids without outcomes are left out.
pub fn outcomes_by_question(document: &QaDocument) -> OrderedMap<Vec<String>> {
    let mut merged: OrderedMap<Vec<String>> = OrderedMap::new();
    for question in every_question(document) {
        let ids: Vec<&str> = if question.subquestions.is_empty() {
            vec![question.id.as_str()]
        } else {
            question
                .subquestions
                .iter()
                .map(|sub| sub.id.as_str())
                .collect()
        };
        for graded_id in ids {
            let outcomes = question.outcomes_for(graded_id);
            if outcomes.is_empty() {
                continue;
            }
            let mut existing = merged.get(graded_id).cloned().unwrap_or_default();
            for outcome in outcomes {
                if !existing.contains(&outcome) {
                    existing.push(outcome);
                }
            }
            merged.insert(graded_id.to_string(), existing);
        }
    }
    merged
}

/// The points of every graded id (first one seen wins over versions).
pub fn possible_points_by_question(document: &QaDocument) -> OrderedMap<f64> {
    let mut points: OrderedMap<f64> = OrderedMap::new();
    for question in every_question(document) {
        if question.subquestions.is_empty() {
            if !points.contains_key(&question.id) {
                points.insert(question.id.clone(), question.points.value());
            }
            continue;
        }
        for sub in &question.subquestions {
            if !points.contains_key(&sub.id) {
                points.insert(sub.id.clone(), sub.points.value());
            }
        }
    }
    points
}
