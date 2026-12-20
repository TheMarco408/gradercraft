//! Changes to a grade someone else gave, waiting for an instructor: an AI
//! assistant's work may grade what nobody graded, but anything else it would
//! change becomes a request, approved or dismissed here.

use super::{GradeEdit, ScoreMode, SubmissionError, corrupt, read, save_grade, transact};
use crate::course::Course;
use crate::registry::utc_now_iso;
use rusqlite::{OptionalExtension, Row};
use serde::{Deserialize, Serialize};

/// The contract's `ChangeRequest`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChangeRequest {
    pub id: i64,
    pub assignment_id: String,
    pub submission_id: i64,
    pub question_id: String,
    pub requested_by: String,
    pub graded_by: String,
    pub created: String,
    /// `pending`, `approved` or `dismissed`.
    pub status: String,
    #[serde(flatten)]
    edit: RequestedEdit,
    pub current_rubric_labels: Vec<String>,
    pub current_points: Option<f64>,
    pub decided_by: Option<String>,
}

/// The grade asked for, as the course keeps it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct RequestedEdit {
    rubric_labels: Vec<String>,
    points_awarded: Option<f64>,
    score_mode: ScoreMode,
    analysis: String,
}

const COLUMNS: &str = "r.id, r.assignment_id, r.submission_id, r.question_id, r.requested_by, \
     r.graded_by, r.created, r.status, r.decided_by, r.edit, a.value \
     FROM change_requests r JOIN answers a ON a.assignment_id=r.assignment_id \
     AND a.submission_id=r.submission_id AND a.question_id=r.question_id";

/// A request, still with its edit and the current answer as stored JSON.
fn stored(row: &Row<'_>) -> rusqlite::Result<(ChangeRequest, String, String)> {
    let request = ChangeRequest {
        id: row.get(0)?,
        assignment_id: row.get(1)?,
        submission_id: row.get(2)?,
        question_id: row.get(3)?,
        requested_by: row.get(4)?,
        graded_by: row.get(5)?,
        created: row.get(6)?,
        status: row.get(7)?,
        decided_by: row.get(8)?,
        edit: RequestedEdit::default(),
        current_rubric_labels: Vec::new(),
        current_points: None,
    };
    Ok((request, row.get(9)?, row.get(10)?))
}

fn complete(
    (mut request, edit, answer): (ChangeRequest, String, String),
) -> Result<ChangeRequest, SubmissionError> {
    let answer: super::Answer = serde_json::from_str(&answer).map_err(corrupt)?;
    request.edit = serde_json::from_str(&edit).map_err(corrupt)?;
    request.current_rubric_labels = answer.rubric_labels;
    request.current_points = answer.points_awarded;
    Ok(request)
}

/// The requests still waiting, oldest first.
pub fn change_requests(
    course: &Course,
    assignment_id: &str,
) -> Result<Vec<ChangeRequest>, SubmissionError> {
    read(course, |db| {
        let mut statement = db.prepare(&format!(
            "SELECT {COLUMNS} WHERE r.assignment_id=?1 AND r.status='pending' ORDER BY r.id"
        ))?;
        let rows = statement.query_map([assignment_id], stored)?;
        rows.map(|row| complete(row?)).collect()
    })
}

/// Ask to change a grade `graded_by` gave. A newer request for the same
/// answer from the same grader replaces the one still waiting.
pub(super) fn request_change(
    course: &Course,
    (assignment_id, submission_id, question_id): (&str, i64, &str),
    edit: &GradeEdit,
    requested_by: &str,
    graded_by: &str,
) -> Result<(), SubmissionError> {
    let edit = super::to_json(&RequestedEdit {
        rubric_labels: edit.rubric_labels.clone(),
        points_awarded: edit.points_awarded,
        score_mode: edit.score_mode,
        analysis: edit.analysis.clone(),
    })?;
    transact(course, |db| {
        db.execute(
            "DELETE FROM change_requests WHERE assignment_id=?1 AND submission_id=?2
             AND question_id=?3 AND requested_by=?4 AND status='pending'",
            (assignment_id, submission_id, question_id, requested_by),
        )?;
        db.execute(
            "INSERT INTO change_requests (assignment_id, submission_id, question_id,
             requested_by, graded_by, edit, created, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending')",
            (
                assignment_id,
                submission_id,
                question_id,
                requested_by,
                graded_by,
                edit,
                utc_now_iso(),
            ),
        )?;
        super::submission_event(db, assignment_id, submission_id)?;
        Ok(())
    })
}

/// Approve a waiting request, which saves its grade as `actor` (`None` for the
/// owner), or dismiss it.
pub fn decide_change(
    course: &Course,
    assignment_id: &str,
    request_id: i64,
    approve: bool,
    actor: Option<&str>,
) -> Result<ChangeRequest, SubmissionError> {
    let gone = || SubmissionError::NotFound("That request is no longer waiting.".into());
    let find = |db: &rusqlite::Connection| {
        let sql = format!("SELECT {COLUMNS} WHERE r.assignment_id=?1 AND r.id=?2");
        let row = db.query_row(&sql, (assignment_id, request_id), stored);
        row.optional()?.map(complete).transpose()
    };
    let pending = read(course, find)?
        .filter(|request| request.status == "pending")
        .ok_or_else(gone)?;
    if approve {
        let (paper, question) = (pending.submission_id, &pending.question_id);
        let current = super::answer(course, assignment_id, paper, question)?;
        let edit = GradeEdit {
            request_id: uuid::Uuid::new_v4(),
            expected_context_revision: current.context_revision,
            expected_revision: current.revision,
            rubric_labels: pending.edit.rubric_labels,
            analysis: pending.edit.analysis,
            score_mode: pending.edit.score_mode,
            points_awarded: pending.edit.points_awarded,
            confirm_assigned: false,
        };
        save_grade(course, assignment_id, paper, question, &edit, actor)?;
    }
    transact(course, |db| {
        let by = super::actor_or_owner(db, actor)?;
        let status = if approve { "approved" } else { "dismissed" };
        let decided = db.execute(
            "UPDATE change_requests SET status=?1, decided_by=?2, decided=?3
             WHERE id=?4 AND status='pending'",
            (status, &by, utc_now_iso(), request_id),
        )?;
        if decided == 0 {
            return Err(gone());
        }
        find(db)?.ok_or_else(gone)
    })
}
