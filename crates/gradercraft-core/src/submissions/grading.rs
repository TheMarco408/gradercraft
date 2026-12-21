//! Saving a grade: checked against the rubric, recorded in the history, and
//! refused when the answer changed meanwhile.

use super::{
    Answer, MARKED_CHOICE, Question, SubmissionError, actor_or_owner, context_revision,
    queue_feedback, stored_answer, to_json, transact,
};
use crate::ai_work::tag;
use crate::course::Course;
use crate::qa::question_types::QuestionType;
use crate::qa::scoring::{
    RubricOptionKind, RubricSelectionMode, awarded_points_for_rubric_selection,
};
use crate::registry::utc_now_iso;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;

/// Who a grade given by the answer key alone is recorded as.
pub(super) const ACTOR_BY_KEY: &str = "automated-grading";

const ANALYSIS_LIMIT: usize = 50_000;

/// Whether `actor` is a person rather than a program. Programs save under
/// fixed names: the answer key as `automated-grading`, the AI as
/// `automated-grading:` and a role (for example `automated-grading:llm`),
/// and an assistant as `agent:` and a name. A person is a signed-in
/// account's email or the course's owner, which cannot take those forms.
fn by_a_person(actor: &str) -> bool {
    let automated = actor
        .strip_prefix(ACTOR_BY_KEY)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'));
    !automated && !super::agent::is_agent(actor)
}

/// Whether two versions of an answer give the same grade: the same points
/// and the same rubric items, in any order. The comment does not count.
fn same_grade(before: &Answer, after: &Answer) -> bool {
    let items = |answer: &Answer| {
        let mut labels = answer.rubric_labels.clone();
        labels.sort();
        labels
    };
    before.points_awarded == after.points_awarded && items(before) == items(after)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScoreMode {
    #[default]
    Rubric,
    Manual,
}

/// The contract's `GradeEdit`: a grade, and the answer it was made against.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradeEdit {
    /// Made once per edit: the same save sent twice is one save.
    pub request_id: uuid::Uuid,
    pub expected_context_revision: String,
    pub expected_revision: String,
    pub rubric_labels: Vec<String>,
    pub analysis: String,
    #[serde(default)]
    pub score_mode: ScoreMode,
    #[serde(default)]
    pub points_awarded: Option<f64>,
    /// The person confirmed grading a question assigned to someone else.
    #[serde(default, skip_serializing)]
    pub confirm_assigned: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradeSaveResult {
    pub answer: Answer,
}

/// The points an edit gives; `None` is ungraded.
fn grade_points(question: &Question, edit: &GradeEdit) -> Result<Option<f64>, SubmissionError> {
    let refuse = |message: &str| Err(SubmissionError::Invalid(message.into()));
    let labels: HashSet<&String> = edit.rubric_labels.iter().collect();
    let options = &question.rubric;
    if labels.len() != edit.rubric_labels.len()
        || labels
            .iter()
            .any(|label| !options.iter().any(|option| option.label == **label))
    {
        return refuse("Choose rubric items from the current question.");
    }
    let (bonus, base): (Vec<_>, Vec<_>) = options
        .iter()
        .filter(|option| labels.contains(&option.label))
        .partition(|option| option.kind == RubricOptionKind::Bonus);
    if base.len() > 1
        && base
            .iter()
            .any(|option| option.selection_mode == RubricSelectionMode::Exclusive)
    {
        return refuse("An exclusive rubric item cannot be combined with other base items.");
    }
    if edit.score_mode == ScoreMode::Manual {
        if !labels.is_empty() {
            return refuse("Clear rubric selections before entering a manual score.");
        }
        if edit.points_awarded.is_some_and(|points| points < 0.0) {
            return refuse("Enter a score of zero or more.");
        }
        return Ok(edit.points_awarded);
    }
    if base.is_empty() && bonus.is_empty() {
        return Ok(None);
    }
    let points = |options: &[&super::RubricOption]| -> Vec<f64> {
        options.iter().map(|option| option.points_delta).collect()
    };
    let every_base: Vec<f64> = options
        .iter()
        .filter(|option| option.kind != RubricOptionKind::Bonus)
        .map(|option| option.points_delta)
        .collect();
    Ok(Some(awarded_points_for_rubric_selection(
        question.possible_points,
        &points(&base),
        &every_base,
        &points(&bonus),
    )))
}

/// What choosing these rubric options gives.
pub(crate) fn points_for(
    question: &Question,
    labels: &[String],
) -> Result<Option<f64>, SubmissionError> {
    let edit = GradeEdit {
        request_id: uuid::Uuid::nil(),
        expected_context_revision: String::new(),
        expected_revision: String::new(),
        rubric_labels: labels.to_vec(),
        analysis: String::new(),
        score_mode: ScoreMode::Rubric,
        points_awarded: None,
        confirm_assigned: false,
    };
    grade_points(question, &edit)
}

/// Store a changed answer, with its history and its place in the change feed.
pub(super) fn record(
    db: &Connection,
    assignment_id: &str,
    before: &Answer,
    after: &Answer,
    actor: &str,
) -> Result<(), SubmissionError> {
    let (submission_id, question_id) = (after.submission_id, &after.question.id);
    let stored = to_json(after)?;
    db.execute(
        "UPDATE answers SET value=?4 WHERE assignment_id=?1 AND submission_id=?2 AND question_id=?3",
        (assignment_id, submission_id, question_id, &stored),
    )?;
    db.execute(
        "INSERT INTO history (assignment_id, submission_id, question_id, actor, timestamp, before, after)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        (
            assignment_id,
            submission_id,
            question_id,
            actor,
            utc_now_iso(),
            to_json(before)?,
            &stored,
        ),
    )?;
    db.execute(
        "INSERT INTO events (assignment_id, submission_id, question_id, revision)
         VALUES (?1, ?2, ?3, ?4)",
        (assignment_id, submission_id, question_id, &after.revision),
    )?;
    Ok(())
}

/// Save a grade, its history, its receipt and its feedback work together.
/// `actor` is the signed-in person, `None` for the course's owner.
pub fn save_grade(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    question_id: &str,
    edit: &GradeEdit,
    actor: Option<&str>,
) -> Result<GradeSaveResult, SubmissionError> {
    if edit.analysis.chars().count() > ANALYSIS_LIMIT {
        return Err(SubmissionError::Invalid(
            "Write a comment of at most 50,000 characters.".into(),
        ));
    }
    let request_id = edit.request_id.to_string();
    let command = json!([assignment_id, submission_id, question_id, edit]).to_string();
    transact(course, |db| {
        let actor = actor_or_owner(db, actor)?;
        let receipt: Option<(String, String, String)> = db
            .query_row(
                "SELECT command, actor, result FROM receipts WHERE request_id=?1",
                [&request_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        if let Some((earlier, by, result)) = receipt {
            if earlier != command || by != actor {
                return Err(SubmissionError::Conflict(
                    "This save request ID was already used for a different edit.".into(),
                ));
            }
            return Ok(serde_json::from_str(&result).map_err(super::corrupt)?);
        }
        let before = stored_answer(db, assignment_id, submission_id, question_id)?;
        if before.revision != edit.expected_revision
            || before.context_revision != edit.expected_context_revision
        {
            return Err(SubmissionError::Changed {
                message: "This answer changed. Your draft is preserved; review the saved answer before retrying.".into(),
                current: Box::new(before),
            });
        }
        let revision: i64 = before.revision.parse().map_err(super::corrupt)?;
        let mut after = Answer {
            revision: (revision + 1).to_string(),
            points_awarded: grade_points(&before.question, edit)?,
            score_mode: edit.score_mode,
            rubric_labels: edit.rubric_labels.clone(),
            analysis: edit.analysis.clone(),
            page_changed: false,
            key_changed: false,
            ..before.clone()
        };
        // A person who saves another score or other rubric items than an
        // unreviewed AI grade had has made the grade their own: the AI tag
        // is marked `overridden`, so the paper may go to Canvas. Saving the
        // same grade, with only the comment changed or nothing at all, is
        // not a review, and the tag keeps waiting for Confirm. The AI and
        // an assistant never review their own grades this way.
        if by_a_person(&actor)
            && tag::unreviewed(&before.analysis)
            && !same_grade(&before, &after)
            && let Some(marked) = tag::overridden(&after.analysis)
        {
            after.analysis = marked;
        }
        record(db, assignment_id, &before, &after, &actor)?;
        queue_feedback(db, assignment_id, submission_id)?;
        let result = GradeSaveResult { answer: after };
        db.execute(
            "INSERT INTO receipts VALUES (?1, ?2, ?3, ?4)",
            (&request_id, &actor, &command, to_json(&result)?),
        )?;
        Ok(result)
    })
}

/// What was read in an answer's picture, and by what.
#[derive(Debug, Clone, Copy)]
pub struct Reading<'a> {
    pub text: &'a str,
    pub source: &'a str,
    /// The service that read it.
    pub provider: &'a str,
}

/// Keep what was read in an answer's picture, unless the answer changed
/// since `expected_revision`. Its grade stays as it is.
pub fn save_reading(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    question_id: &str,
    reading: Reading<'_>,
    expected_revision: &str,
    actor: &str,
) -> Result<Answer, SubmissionError> {
    transact(course, |db| {
        let before = stored_answer(db, assignment_id, submission_id, question_id)?;
        if before.revision != expected_revision {
            return Err(SubmissionError::Changed {
                message: "This answer changed while it was being read.".into(),
                current: Box::new(before),
            });
        }
        let revision: i64 = before.revision.parse().map_err(super::corrupt)?;
        let after = Answer {
            revision: (revision + 1).to_string(),
            context_revision: context_revision(&before.question, reading.text),
            response_text: reading.text.to_string(),
            response_source: Some(reading.source.to_string()),
            response_provider: Some(reading.provider.to_string()),
            ..before.clone()
        };
        record(db, assignment_id, &before, &after, actor)?;
        Ok(after)
    })
}

/// A choice as people write it: "b)", " B. " and "B" are one.
fn normal_choice(text: &str) -> String {
    text.trim()
        .trim_end_matches(['.', ')', ':'])
        .trim()
        .to_uppercase()
}

/// The grade the key gives a choice read from the student's mark, if any.
pub(super) fn key_grade(answer: &Answer) -> Option<GradeEdit> {
    let question = &answer.question;
    if answer.response_source.as_deref() != Some(MARKED_CHOICE)
        || question.question_type != QuestionType::MultipleChoice
        || question.expected_answers.is_empty()
        || answer.response_text.trim().is_empty()
        || answer.points_awarded.is_some()
        || !answer.rubric_labels.is_empty()
    {
        return None;
    }
    let given = normal_choice(&answer.response_text);
    let correct = question
        .expected_answers
        .iter()
        .any(|expected| normal_choice(expected) == given);
    let kind = if correct {
        RubricOptionKind::Correct
    } else {
        RubricOptionKind::Incorrect
    };
    let option = question.rubric.iter().find(|option| option.kind == kind);
    Some(GradeEdit {
        request_id: uuid::Uuid::new_v4(),
        expected_context_revision: answer.context_revision.clone(),
        expected_revision: answer.revision.clone(),
        rubric_labels: option.iter().map(|option| option.label.clone()).collect(),
        analysis: String::new(),
        score_mode: if option.is_some() {
            ScoreMode::Rubric
        } else {
            ScoreMode::Manual
        },
        points_awarded: option.is_none().then_some(if correct {
            question.possible_points
        } else {
            0.0
        }),
        confirm_assigned: false,
    })
}

/// Score a new paper's circled choices by the key; how many were scored. A
/// grader changes such a grade like any other.
pub fn score_marked_choices(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
) -> Result<usize, SubmissionError> {
    let mut scored = 0;
    for answer in super::answers(course, assignment_id, submission_id)? {
        let Some(edit) = key_grade(&answer) else {
            continue;
        };
        match save_grade(
            course,
            assignment_id,
            submission_id,
            &answer.question.id,
            &edit,
            Some(ACTOR_BY_KEY),
        ) {
            Ok(_) => scored += 1,
            // Someone graded it meanwhile: theirs stands.
            Err(SubmissionError::Changed { .. } | SubmissionError::Conflict(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(scored)
}
