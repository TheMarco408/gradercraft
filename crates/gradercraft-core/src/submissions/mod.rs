//! Student papers: what is kept of each one, and how a new one joins an
//! assignment.
//!
//! A paper is one row of `submissions`, whose `original` is the
//! [`SubmissionDocument`] as it was read from the scan, and one row of
//! `answers` per graded question, whose `value` is the [`Answer`] graders
//! work on. Its pictures and its PDF are course assets.

mod agent;
mod change_requests;
mod grading;
mod hand_back;
mod key_change;
mod model;
mod needs_look;
pub(crate) mod paper_boxes;
mod places;
mod regrades;
mod student_suggestions;
mod students;

pub use agent::{
    AgentGrade, AgentGrades, AgentGradesResult, AgentReading, GradeOutcome, ReadingOutcome,
    merge_agent_work,
};
pub(crate) use agent::{is_graded, last_grader};
pub use change_requests::{ChangeRequest, change_requests, decide_change};
pub use grading::{
    GradeEdit, GradeSaveResult, Reading, ScoreMode, save_grade, save_reading, score_by_key,
};
pub(crate) use grading::{points_for, score_answers_by_key};
pub use hand_back::{
    HandBackCheck, HandBackExample, HandBackProblem, HandBackReason, ProblemKind,
    ready_to_hand_back,
};
pub(crate) use key_change::{UnusableGrade, carry_to_key};
pub use model::{
    Answer, MARKED_CHOICE, Question, QuestionCode, QuestionImage, READ_BY_AI, READ_ROUGHLY,
    RubricClash, RubricOption, SourceSegment, SubmissionDocument, SubmissionQuestion,
    context_revision, graded_questions, rubric_clash,
};
pub use needs_look::{LookReason, NeedsLook, Severity, needs_look};
pub use paper_boxes::{
    PaperBoxes, PaperBoxesUpdate, PaperBoxesView, QuestionBoxes, paper_boxes, save_paper_boxes,
};
pub use places::{PaperPlaces, paper_places};
pub use regrades::{
    RegradeDecision, RegradeRequest, close_regrade_request, record_regrade_request,
    regrade_requests,
};
pub use student_suggestions::{
    StudentSuggestion, decide_student, student_suggestions, suggest_other_student,
};
pub use students::{Named, Suggestion, fill_in_student, set_late, set_student, suggest_student};

use crate::assignment_pdf::TemplateError;
use crate::assignments::AssignmentError;
use crate::course::{Course, CourseError};
use crate::course_service;
use crate::crop::PictureSizes;
use crate::qa::{QaDocument, QaQuestion, parse_qa_markdown};
use regex::Regex;
use rusqlite::{Connection, OptionalExtension};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::LazyLock;

/// How long a grade change waits before its feedback PDF is made; another
/// change to the same paper pushes it back.
const FEEDBACK_DELAY_SECONDS: f64 = 3.0;

#[derive(Debug, thiserror::Error)]
pub enum SubmissionError {
    /// 404.
    #[error("{0}")]
    NotFound(String),
    /// 422.
    #[error("{0}")]
    Invalid(String),
    /// 409.
    #[error("{0}")]
    Conflict(String),
    /// 409: the answer was saved by someone else since; `current` is how it
    /// is now.
    #[error("{message}")]
    Changed {
        message: String,
        current: Box<Answer>,
    },
    /// 409: the question is another person's to grade.
    #[error("This question is assigned to {0}.")]
    Assigned(String),
    /// 500.
    #[error("{0}")]
    Failed(String),
    #[error(transparent)]
    Course(#[from] CourseError),
}

impl From<rusqlite::Error> for SubmissionError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Course(CourseError::Database(e))
    }
}

impl From<AssignmentError> for SubmissionError {
    fn from(e: AssignmentError) -> Self {
        match e {
            AssignmentError::NotFound => Self::NotFound("Assignment not found.".into()),
            AssignmentError::Conflict(message) => Self::Conflict(message),
            AssignmentError::Course(e) => Self::Course(e),
            other => Self::Invalid(other.to_string()),
        }
    }
}

/// Saving an answer key also changes papers; a refusal there is reported as one
/// of the assignment, with the same message and the same HTTP status.
impl From<SubmissionError> for AssignmentError {
    fn from(e: SubmissionError) -> Self {
        match e {
            SubmissionError::Course(e) => Self::Course(e),
            SubmissionError::Invalid(message) => Self::Invalid(message),
            SubmissionError::Failed(message) => Self::Course(CourseError::Corrupt(message)),
            other => Self::Conflict(other.to_string()),
        }
    }
}

impl From<TemplateError> for SubmissionError {
    fn from(e: TemplateError) -> Self {
        match e {
            TemplateError::Course(e) => Self::Course(e),
            TemplateError::Assignment(e) => e.into(),
            TemplateError::NotFound(message) => Self::NotFound(message),
            TemplateError::Conflict(message) => Self::Conflict(message),
            TemplateError::Invalid(message) => Self::Invalid(message),
            TemplateError::Internal(message) => Self::Failed(message),
        }
    }
}

fn corrupt(e: impl std::fmt::Display) -> CourseError {
    CourseError::Corrupt(format!("A stored submission could not be read: {e}"))
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<String, CourseError> {
    serde_json::to_string(value).map_err(corrupt)
}

pub(crate) fn no_submission() -> SubmissionError {
    SubmissionError::NotFound("Submission not found.".into())
}

/// Write in one transaction. A refusal leaves the course as it was.
fn transact<T>(
    course: &Course,
    f: impl FnOnce(&Connection) -> Result<T, SubmissionError>,
) -> Result<T, SubmissionError> {
    course.write_or_undo(f)
}

/// Who a change is recorded as: the person given, else the course's owner.
fn actor_or_owner(db: &Connection, actor: Option<&str>) -> Result<String, CourseError> {
    match actor {
        Some(actor) => Ok(actor.to_string()),
        None => Ok(db.query_row("SELECT actor FROM workspace", [], |row| row.get(0))?),
    }
}

/// Note a change to one paper in the course's change feed.
pub(crate) fn submission_event(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
) -> Result<(), CourseError> {
    db.execute(
        "INSERT INTO events (assignment_id, submission_id, question_id, revision, kind)
         VALUES (?1, ?2, '', '', 'submission')",
        (assignment_id, submission_id),
    )?;
    Ok(())
}

/// Seconds since 1970 at which a change made now may be rendered.
fn feedback_due() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        + FEEDBACK_DELAY_SECONDS
}

/// Make (again) the paper's feedback PDF: a grade changed.
pub(crate) fn queue_feedback(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
) -> Result<(), CourseError> {
    db.execute(
        "INSERT INTO feedback_jobs (assignment_id, submission_id, generation, status, not_before)
         VALUES (?1, ?2, 1, 'pending', ?3)
         ON CONFLICT(assignment_id, submission_id) DO UPDATE SET
         generation=generation+1, status='pending', error='', not_before=excluded.not_before",
        (assignment_id, submission_id, feedback_due()),
    )?;
    Ok(())
}

/// Make the feedback PDF again if the paper has one: what it shows changed,
/// but no grade did.
pub(crate) fn refresh_feedback(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
) -> Result<(), CourseError> {
    db.execute(
        "UPDATE feedback_jobs SET generation=generation+1, status='pending', error='', not_before=?3
         WHERE assignment_id=?1 AND submission_id=?2",
        (assignment_id, submission_id, feedback_due()),
    )?;
    Ok(())
}

/// The file of a course asset kept as `assets/<name>`.
pub(crate) fn asset_path(course: &Course, relative: &str) -> Option<PathBuf> {
    course_service::asset(course, relative.strip_prefix("assets/")?)
}

// ----- Reading -----

fn stored_document(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
) -> Result<SubmissionDocument, SubmissionError> {
    let original: Option<String> = db
        .query_row(
            "SELECT original FROM submissions WHERE assignment_id=?1 AND id=?2",
            (assignment_id, submission_id),
            |row| row.get(0),
        )
        .optional()?;
    let original = original.ok_or_else(no_submission)?;
    Ok(serde_json::from_str(&original).map_err(corrupt)?)
}

fn stored_answer(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
    question_id: &str,
) -> Result<Answer, SubmissionError> {
    let value: Option<String> = db
        .query_row(
            "SELECT value FROM answers WHERE assignment_id=?1 AND submission_id=?2 AND question_id=?3",
            (assignment_id, submission_id, question_id),
            |row| row.get(0),
        )
        .optional()?;
    let value = value.ok_or_else(|| SubmissionError::NotFound("Answer not found.".into()))?;
    Ok(serde_json::from_str(&value).map_err(corrupt)?)
}

fn stored_answers(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
) -> Result<Vec<Answer>, CourseError> {
    let mut statement = db.prepare(
        "SELECT value FROM answers WHERE assignment_id=?1 AND submission_id=?2 ORDER BY rowid",
    )?;
    let rows = statement.query_map((assignment_id, submission_id), |row| {
        row.get::<_, String>(0)
    })?;
    rows.map(|value| serde_json::from_str(&value?).map_err(corrupt))
        .collect()
}

/// One answer, as it is now.
pub fn answer(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    question_id: &str,
) -> Result<Answer, SubmissionError> {
    read(course, |db| {
        stored_answer(db, assignment_id, submission_id, question_id)
    })
}

/// A paper's answers, in the order of its questions.
pub fn answers(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
) -> Result<Vec<Answer>, SubmissionError> {
    Ok(course.read(|db| stored_answers(db, assignment_id, submission_id))?)
}

/// A paper as it was read, with its answers as they are graded now.
pub fn document(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
) -> Result<SubmissionDocument, SubmissionError> {
    read(course, |db| {
        let mut document = stored_document(db, assignment_id, submission_id)?;
        let mut answers: HashMap<String, Answer> =
            stored_answers(db, assignment_id, submission_id)?
                .into_iter()
                .map(|answer| (answer.question.id.clone(), answer))
                .collect();
        document.questions.retain_mut(|question| {
            let Some(answer) = answers.remove(&question.question_id) else {
                return false;
            };
            question.possible_points = Some(answer.question.possible_points);
            question.response_text = answer.response_text;
            question.points_awarded = answer.points_awarded;
            question.rubric_labels = answer.rubric_labels;
            question.analysis = answer.analysis;
            true
        });
        Ok(document)
    })
}

/// A paper's scanned PDF and the name to offer it under.
pub fn paper_pdf(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
) -> Result<(Vec<u8>, String), SubmissionError> {
    let missing = || SubmissionError::NotFound("This submission has no scanned PDF.".into());
    let document = document(course, assignment_id, submission_id)?;
    if document.source_pdf.is_empty() {
        return Err(missing());
    }
    let path = asset_path(course, &document.source_pdf).ok_or_else(missing)?;
    let bytes = std::fs::read(path)
        .map_err(|e| SubmissionError::Failed(format!("Could not read this PDF: {e}")))?;
    let name = document
        .student_name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let name = if name.is_empty() {
        format!("Submission {submission_id}")
    } else {
        name
    };
    Ok((bytes, format!("{name}.pdf")))
}

fn read<T>(
    course: &Course,
    f: impl FnOnce(&Connection) -> Result<T, SubmissionError>,
) -> Result<T, SubmissionError> {
    course.read(|db| match f(db) {
        Ok(value) => Ok(Ok(value)),
        Err(SubmissionError::Course(e)) => Err(e),
        Err(refusal) => Ok(Err(refusal)),
    })?
}

/// The submission made from `source_key`, if it is (still) there.
pub fn submission_for_source(
    course: &Course,
    assignment_id: &str,
    source_key: &str,
) -> Result<Option<i64>, CourseError> {
    course.read(|db| {
        Ok(db
            .query_row(
                "SELECT id FROM submissions WHERE assignment_id=?1 AND source_key=?2",
                (assignment_id, source_key),
                |row| row.get(0),
            )
            .optional()?)
    })
}

/// Who is to grade a question, when someone was named.
pub fn assigned_grader(
    course: &Course,
    assignment_id: &str,
    question_id: &str,
) -> Result<Option<String>, CourseError> {
    course.read(|db| {
        Ok(db
            .query_row(
                "SELECT grader FROM question_assignments WHERE assignment_id=?1 AND question_id=?2",
                (assignment_id, question_id),
                |row| row.get(0),
            )
            .optional()?)
    })
}

// ----- Publishing -----

/// Which of the key's versions a paper is, and the questions to show for it.
/// When it cannot be told, the version is `None` and the questions are the
/// first version's (every version has the same question ids).
fn version_of<'a>(
    key: &'a QaDocument,
    paper: &SubmissionDocument,
) -> (Option<String>, &'a [QaQuestion]) {
    static MARKER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[([A-Za-z0-9]+)\]|\(([A-Za-z0-9]+)\)").expect("version marker regex")
    });
    let versions: Vec<&String> = key.version_questions.keys().collect();
    let Some(first) = versions.first() else {
        return (None, &key.questions);
    };
    let questions = |version: &str| {
        key.version_questions
            .get(version)
            .map_or(&[][..], Vec::as_slice)
    };
    let named = |text: &str| {
        let text = text.trim().to_lowercase();
        versions
            .iter()
            .copied()
            .find(|version| version.trim().to_lowercase() == text)
    };
    let found = if versions.len() == 1 {
        Some(*first)
    } else if let Some(version) = paper.assignment_version.as_deref().and_then(named) {
        Some(version)
    } else {
        let printed: BTreeSet<&String> = std::iter::once(paper.assignment_title.as_str())
            .chain(paper.questions.iter().map(|q| q.prompt.as_str()))
            .flat_map(|text| MARKER.captures_iter(text))
            .filter_map(|found| named(found.get(1).or(found.get(2))?.as_str()))
            .collect();
        printed.first().copied().filter(|_| printed.len() == 1)
    };
    match found {
        Some(version) => (Some(version.clone()), questions(version)),
        None => (None, questions(first)),
    }
}

/// Add a paper to the assignment, once: a paper already there under
/// `source_key` is left as it is, so a retry never replaces saved grades.
///
/// The document's pictures and PDF are already course assets; `sizes` gives
/// each answer picture's width and height in pixels.
pub fn publish(
    course: &Course,
    assignment_id: &str,
    paper: SubmissionDocument,
    sizes: &PictureSizes,
    source_key: &str,
) -> Result<i64, SubmissionError> {
    publish_marked(course, assignment_id, paper, sizes, source_key, false)
}

/// Like [`publish`], for a paper that may have been turned in late. The mark is
/// written together with the paper, so it cannot be lost in between.
pub(crate) fn publish_marked(
    course: &Course,
    assignment_id: &str,
    mut paper: SubmissionDocument,
    sizes: &PictureSizes,
    source_key: &str,
    late: bool,
) -> Result<i64, SubmissionError> {
    let source = crate::assignments::source(course, assignment_id)?;
    let key = parse_qa_markdown(&source).map_err(|e| SubmissionError::Invalid(e.message))?;
    let workspace_id = course.info()?.id;
    let (version, questions) = version_of(&key, &paper);
    let mut answers = Vec::new();
    for question in graded_questions(questions) {
        let index = paper
            .questions
            .iter()
            .position(|response| response.question_id == question.id);
        let index = index.unwrap_or_else(|| {
            // A question nothing was read for stays visible, ungraded.
            paper.questions.push(SubmissionQuestion {
                question_id: question.id.clone(),
                prompt: question.prompt.clone(),
                possible_points: Some(question.possible_points),
                question_type: question.question_type,
                ..SubmissionQuestion::default()
            });
            paper.questions.len() - 1
        });
        let response = &paper.questions[index];
        let read = !response.response_text.trim().is_empty();
        let size = sizes.get(&question.id).copied();
        answers.push(Answer {
            workspace_id: workspace_id.clone(),
            context_revision: context_revision(&question, &response.response_text),
            revision: "0".into(),
            submission_id: 0,
            version: version.clone(),
            response_text: response.response_text.clone(),
            response_source: response.response_source.clone().filter(|_| read),
            response_provider: response.response_provider.clone().filter(|_| read),
            response_image_url: crate::course::asset_url(response.response_image_path.as_deref()),
            response_image_width: size.map(|(width, _)| width),
            response_image_height: size.map(|(_, height)| height),
            score_mode: if !response.rubric_labels.is_empty() || response.points_awarded.is_none() {
                ScoreMode::Rubric
            } else {
                ScoreMode::Manual
            },
            points_awarded: response.points_awarded,
            rubric_labels: response.rubric_labels.clone(),
            analysis: response.analysis.clone(),
            page_changed: false,
            key_changed: false,
            question,
        });
    }
    let original = to_json(&paper)?;
    transact(course, |db| {
        let existing: Option<i64> = db
            .query_row(
                "SELECT id FROM submissions WHERE assignment_id=?1 AND source_key=?2",
                (assignment_id, source_key),
                |row| row.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            return Ok(id);
        }
        let current: Option<String> = db
            .query_row(
                "SELECT source FROM assignments WHERE id=?1",
                [assignment_id],
                |row| row.get(0),
            )
            .optional()?;
        if current.as_deref() != Some(source.as_str()) {
            return Err(SubmissionError::Conflict(
                "The assignment changed during extraction. Run extraction again.".into(),
            ));
        }
        // Numbers are never used again, even after a submission is deleted.
        let id: i64 = db.query_row(
            "INSERT INTO submission_sequence DEFAULT VALUES RETURNING id",
            [],
            |row| row.get(0),
        )?;
        db.execute(
            "INSERT INTO submissions (assignment_id, id, original, version, source_key, late)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            (assignment_id, id, &original, &version, source_key, late),
        )?;
        for answer in &mut answers {
            answer.submission_id = id;
            db.execute(
                "INSERT INTO answers VALUES (?1, ?2, ?3, ?4)",
                (assignment_id, id, &answer.question.id, to_json(answer)?),
            )?;
        }
        // No grade yet, no PDF: the first grade queues one.
        if answers
            .iter()
            .any(|a| a.points_awarded.is_some() || !a.rubric_labels.is_empty())
        {
            queue_feedback(db, assignment_id, id)?;
        }
        submission_event(db, assignment_id, id)?;
        Ok(id)
    })
}

#[cfg(test)]
mod tests;
