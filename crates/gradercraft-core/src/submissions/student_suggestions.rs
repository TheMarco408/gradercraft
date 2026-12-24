//! Another student suggested for a paper that already has one.
//!
//! Putting the wrong student on a paper gives them someone else's grade, so a
//! grader does not change it alone: the change is kept here, the paper stays
//! as it is, and an instructor approves or dismisses it. A paper without a
//! student needs none of this, see [`super::fill_in_student`].

use super::students::{Named, name_paper, tidy};
use super::{SubmissionError, actor_or_owner, no_submission, read, submission_event, transact};
use crate::course::Course;
use crate::registry::utc_now_iso;
use rusqlite::{Connection, OptionalExtension, Row};
use serde::Serialize;

const REASON_LIMIT: usize = 4000;

/// The contract's `StudentSuggestion`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StudentSuggestion {
    pub id: i64,
    pub assignment_id: String,
    pub submission_id: i64,
    /// The student the paper has now.
    pub current_name: String,
    pub current_id: String,
    /// The student suggested instead.
    pub student_name: String,
    pub student_id: String,
    pub reason: String,
    pub suggested_by: String,
    pub created: String,
    /// `pending`, `approved` or `dismissed`.
    pub status: String,
    pub decided_by: Option<String>,
    /// The paper got another student since this was suggested, so it can no
    /// longer be approved.
    pub outdated: bool,
}

/// The suggestion, and beside it the student its paper has now.
const COLUMNS: &str = "g.id, g.assignment_id, g.submission_id, \
     coalesce(json_extract(s.original, '$.student_name'), ''), \
     coalesce(json_extract(s.original, '$.student_id'), ''), \
     g.student_name, g.student_id, g.reason, g.suggested_by, g.created, g.status, g.decided_by, \
     g.seen_name, g.seen_id \
     FROM student_suggestions g JOIN submissions s \
     ON s.assignment_id=g.assignment_id AND s.id=g.submission_id";

fn suggestion(row: &Row<'_>) -> rusqlite::Result<StudentSuggestion> {
    let (current_name, current_id): (String, String) = (row.get(3)?, row.get(4)?);
    let (seen_name, seen_id): (String, String) = (row.get(12)?, row.get(13)?);
    Ok(StudentSuggestion {
        id: row.get(0)?,
        assignment_id: row.get(1)?,
        submission_id: row.get(2)?,
        outdated: (&current_name, &current_id) != (&seen_name, &seen_id),
        current_name,
        current_id,
        student_name: row.get(5)?,
        student_id: row.get(6)?,
        reason: row.get(7)?,
        suggested_by: row.get(8)?,
        created: row.get(9)?,
        status: row.get(10)?,
        decided_by: row.get(11)?,
    })
}

fn find(
    db: &Connection,
    assignment_id: &str,
    id: i64,
) -> Result<Option<StudentSuggestion>, SubmissionError> {
    let sql = format!("SELECT {COLUMNS} WHERE g.assignment_id=?1 AND g.id=?2");
    Ok(db
        .query_row(&sql, (assignment_id, id), suggestion)
        .optional()?)
}

/// The suggestions still waiting, oldest first: all of them, or only those
/// `by` made.
pub fn student_suggestions(
    course: &Course,
    assignment_id: &str,
    by: Option<&str>,
) -> Result<Vec<StudentSuggestion>, SubmissionError> {
    read(course, |db| {
        let mut statement = db.prepare(&format!(
            "SELECT {COLUMNS} WHERE g.assignment_id=?1 AND g.status='pending'
             AND (?2 IS NULL OR g.suggested_by=?2) ORDER BY g.id"
        ))?;
        let rows = statement.query_map((assignment_id, by), suggestion)?;
        Ok(rows.collect::<Result<_, _>>()?)
    })
}

/// Suggest another student for a paper that has one. A newer suggestion by
/// the same person for the same paper replaces the one still waiting.
/// `actor` is the signed-in person, `None` for the course's owner.
pub fn suggest_other_student(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    student: Named<'_>,
    reason: &str,
    actor: Option<&str>,
) -> Result<StudentSuggestion, SubmissionError> {
    let (name, student_id) = tidy(student)?;
    let invalid = |message: &str| Err(SubmissionError::Invalid(message.into()));
    if name.is_empty() {
        return invalid("Enter the student's name.");
    }
    let reason = reason.trim();
    if reason.is_empty() {
        return invalid("Say why this paper is another student's.");
    }
    if reason.chars().count() > REASON_LIMIT {
        return Err(SubmissionError::Invalid(format!(
            "Write a reason of at most {REASON_LIMIT} characters."
        )));
    }
    transact(course, |db| {
        let (seen_name, seen_id) = super::students::student_of(db, assignment_id, submission_id)?
            .ok_or_else(no_submission)?;
        if seen_name.is_empty() && seen_id.is_empty() {
            return Err(SubmissionError::Conflict(
                "This paper has no student yet, so you can choose one directly.".into(),
            ));
        }
        if (&seen_name, &seen_id) == (&name, &student_id) {
            return invalid("This paper already has that student.");
        }
        let actor = actor_or_owner(db, actor)?;
        db.execute(
            "DELETE FROM student_suggestions WHERE assignment_id=?1 AND submission_id=?2
             AND suggested_by=?3 AND status='pending'",
            (assignment_id, submission_id, &actor),
        )?;
        let id: i64 = db.query_row(
            "INSERT INTO student_suggestions (assignment_id, submission_id, seen_name, seen_id,
             student_name, student_id, reason, suggested_by, created, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending') RETURNING id",
            (
                assignment_id,
                submission_id,
                &seen_name,
                &seen_id,
                &name,
                &student_id,
                reason,
                &actor,
                utc_now_iso(),
            ),
            |row| row.get(0),
        )?;
        submission_event(db, assignment_id, submission_id)?;
        find(db, assignment_id, id)?.ok_or_else(no_submission)
    })
}

/// Approve a waiting suggestion, which names the paper as if the instructor
/// had chosen the student, or dismiss it, which changes nothing else.
///
/// Approving is refused when the paper's student changed since: the instructor
/// would overwrite a choice the suggestion knew nothing about.
pub fn decide_student(
    course: &Course,
    assignment_id: &str,
    suggestion_id: i64,
    approve: bool,
    actor: Option<&str>,
) -> Result<StudentSuggestion, SubmissionError> {
    transact(course, |db| {
        let pending = find(db, assignment_id, suggestion_id)?
            .filter(|found| found.status == "pending")
            .ok_or_else(|| {
                SubmissionError::NotFound("That suggestion is no longer waiting.".into())
            })?;
        if approve {
            if pending.outdated {
                return Err(SubmissionError::Conflict(
                    "This paper's student changed after this was suggested. Look at the paper, \
                     then dismiss the suggestion or choose the student yourself."
                        .into(),
                ));
            }
            let (name, id) = (&pending.student_name, &pending.student_id);
            name_paper(db, assignment_id, pending.submission_id, name, id)?;
        }
        db.execute(
            "UPDATE student_suggestions SET status=?1, decided_by=?2, decided=?3 WHERE id=?4",
            (
                if approve { "approved" } else { "dismissed" },
                actor_or_owner(db, actor)?,
                utc_now_iso(),
                suggestion_id,
            ),
        )?;
        submission_event(db, assignment_id, pending.submission_id)?;
        let decided = find(db, assignment_id, suggestion_id)?.ok_or_else(no_submission)?;
        // The paper has the suggested student now; that is not a change made
        // behind the suggestion's back.
        Ok(StudentSuggestion {
            outdated: false,
            ..decided
        })
    })
}
