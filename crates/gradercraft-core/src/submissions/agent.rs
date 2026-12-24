//! Taking an AI assistant's work into the course. The assistant is a grader
//! of its own: it fills in what nobody graded or  and may replace what
//! it gave last. A grade from anyone else stays; the assistant's becomes a
//! request the teacher approves or dismisses.

use super::change_requests::request_change;
use super::{
    Answer, GradeEdit, READ_BY_AI, READ_ROUGHLY, Reading, ScoreMode, SubmissionError, points_for,
    save_grade, save_reading,
};
use crate::ai_work::tag::awaiting_review;
use crate::assistant::PROVIDER;
use crate::course::{Course, CourseError};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

/// The contract's `AgentGrade`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AgentGrade {
    pub submission_id: i64,
    pub question_id: String,
    pub rubric_labels: Vec<String>,
    #[serde(default)]
    pub score_mode: ScoreMode,
    #[serde(default)]
    pub points_awarded: Option<f64>,
    #[serde(default)]
    pub analysis: String,
}

/// The contract's `AgentReading`: what the student wrote, as the assistant
/// read it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AgentReading {
    pub submission_id: i64,
    pub question_id: String,
    pub text: String,
}

/// The contract's `AgentGrades`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AgentGrades {
    /// `agent:<copy>`.
    pub actor: String,
    #[serde(default)]
    pub grades: Vec<AgentGrade>,
    #[serde(default)]
    pub readings: Vec<AgentReading>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GradeOutcome {
    Saved,
    /// Someone else graded it: the teacher decides.
    Requested,
    /// The answer changed at that moment; it can be tried again.
    Changed,
    /// The grade does not fit the question as it is now.
    Refused,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ReadingOutcome {
    Saved,
    /// A person's or another AI's reading stays.
    Kept,
    Changed,
    Missing,
}

/// What became of one grade or reading.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Merged<T> {
    pub submission_id: i64,
    pub question_id: String,
    pub outcome: T,
    pub message: String,
}

/// The contract's `AgentGradesResult`, in the order the work was given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AgentGradesResult {
    pub outcomes: Vec<Merged<GradeOutcome>>,
    pub readings: Vec<Merged<ReadingOutcome>>,
}

pub(crate) fn is_graded(answer: &Answer) -> bool {
    answer.points_awarded.is_some()
        || !answer.rubric_labels.is_empty()
        || !answer.analysis.trim().is_empty()
}

/// Who gave an answer the grade it has; `None` when it came with the paper.
pub(crate) fn last_grader(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    question_id: &str,
) -> Result<Option<String>, CourseError> {
    course.read(|db| {
        // A reading leaves the grade as it was.
        Ok(db
            .query_row(
                "SELECT actor FROM history
                 WHERE assignment_id=?1 AND submission_id=?2 AND question_id=?3
                 AND before->>'$.response_text' IS after->>'$.response_text'
                 AND before->>'$.response_source' IS after->>'$.response_source'
                 ORDER BY id DESC LIMIT 1",
                (assignment_id, submission_id, question_id),
                |row| row.get(0),
            )
            .optional()?)
    })
}

/// Whether an actor is an assistant's: `agent:` and a plain name.
pub(super) fn is_agent(actor: &str) -> bool {
    actor.chars().count() <= 200
        && actor.strip_prefix("agent:").is_some_and(|name| {
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '-'))
        })
}

/// Save an assistant's readings, then its grades. Each is decided as it is
/// written, so one that does not fit never holds up the others.
pub fn merge_agent_work(
    course: &Course,
    assignment_id: &str,
    work: &AgentGrades,
) -> Result<AgentGradesResult, SubmissionError> {
    if !is_agent(&work.actor) {
        return Err(SubmissionError::Invalid(
            "The actor must be \"agent:\" and a name.".into(),
        ));
    }
    let owner: String =
        course.read(|db| Ok(db.query_row("SELECT actor FROM workspace", [], |row| row.get(0))?))?;
    let mut result = AgentGradesResult::default();
    for reading in &work.readings {
        let (outcome, message) = merge_reading(course, assignment_id, reading, &work.actor)?;
        result.readings.push(Merged {
            submission_id: reading.submission_id,
            question_id: reading.question_id.clone(),
            outcome,
            message,
        });
    }
    for grade in &work.grades {
        let (outcome, message) = merge_grade(course, assignment_id, grade, &work.actor, &owner)?;
        result.outcomes.push(Merged {
            submission_id: grade.submission_id,
            question_id: grade.question_id.clone(),
            outcome,
            message,
        });
    }
    // Last, so that the assistant's own grade for an answer it just read comes
    // first: after the key's grade it would only be a change request.
    for reading in &result.readings {
        if reading.outcome == ReadingOutcome::Saved {
            let read = super::answer(
                course,
                assignment_id,
                reading.submission_id,
                &reading.question_id,
            )?;
            super::score_answers_by_key(course, assignment_id, &[read])?;
        }
    }
    Ok(result)
}

fn merge_reading(
    course: &Course,
    assignment_id: &str,
    reading: &AgentReading,
    actor: &str,
) -> Result<(ReadingOutcome, String), SubmissionError> {
    let (paper, question, text) = (
        reading.submission_id,
        reading.question_id.as_str(),
        reading.text.trim(),
    );
    let saved = super::answer(course, assignment_id, paper, question).and_then(|current| {
        let rough = current.response_source.as_deref() == Some(READ_ROUGHLY);
        if text.is_empty() || !(rough || current.response_text.trim().is_empty()) {
            return Ok(false);
        }
        let reading = Reading {
            text,
            source: READ_BY_AI,
            provider: PROVIDER,
        };
        save_reading(
            course,
            assignment_id,
            paper,
            question,
            reading,
            &current.revision,
            actor,
        )
        .map(|_| true)
    });
    Ok(match saved {
        Ok(true) => (ReadingOutcome::Saved, String::new()),
        Ok(false) => (
            ReadingOutcome::Kept,
            "The answer already has text from a person or another AI.".into(),
        ),
        Err(SubmissionError::NotFound(why)) => (ReadingOutcome::Missing, why),
        Err(SubmissionError::Changed { message, .. }) => (ReadingOutcome::Changed, message),
        Err(e) => return Err(e),
    })
}

fn merge_grade(
    course: &Course,
    assignment_id: &str,
    grade: &AgentGrade,
    actor: &str,
    owner: &str,
) -> Result<(GradeOutcome, String), SubmissionError> {
    let (paper, question) = (grade.submission_id, grade.question_id.as_str());
    let saved = super::answer(course, assignment_id, paper, question).and_then(|current| {
        let edit = GradeEdit {
            request_id: uuid::Uuid::new_v4(),
            expected_context_revision: current.context_revision.clone(),
            expected_revision: current.revision.clone(),
            rubric_labels: grade.rubric_labels.clone(),
            // The grade waits for a person whatever comment the assistant
            // sent: without that tag it would pass for a person's grade and
            // reach Canvas unseen.
            analysis: awaiting_review(&grade.analysis, &format!("assistant ({PROVIDER})")),
            score_mode: grade.score_mode,
            points_awarded: grade.points_awarded,
            confirm_assigned: true,
        };
        if is_graded(&current) {
            let by = last_grader(course, assignment_id, paper, question)?;
            if by.as_deref() != Some(actor) {
                // A request that could never be approved is no use.
                points_for(&current.question, &edit.rubric_labels)?;
                let by = by.unwrap_or_else(|| owner.to_string());
                request_change(course, (assignment_id, paper, question), &edit, actor, &by)?;
                return Ok((GradeOutcome::Requested, by));
            }
        }
        save_grade(course, assignment_id, paper, question, &edit, Some(actor))?;
        Ok((GradeOutcome::Saved, String::new()))
    });
    match saved {
        Ok(done) => Ok(done),
        Err(SubmissionError::NotFound(why)) => Ok((GradeOutcome::Missing, why)),
        Err(SubmissionError::Invalid(why)) => Ok((GradeOutcome::Refused, why)),
        Err(SubmissionError::Changed { message, .. } | SubmissionError::Conflict(message)) => {
            Ok((GradeOutcome::Changed, message))
        }
        Err(e) => Err(e),
    }
}
