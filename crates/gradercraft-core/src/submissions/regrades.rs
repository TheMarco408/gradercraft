//! A student's request to regrade one answer, recorded by staff.
//! It is open until it is resolved (the new grade is saved the usual way) or
//! denied; a closed request never reopens.

use super::{SubmissionError, read, submission_event, transact};
use crate::course::Course;
use crate::registry::utc_now_iso;
use rusqlite::{Connection, OptionalExtension, Row};
use serde::Serialize;

const TEXT_LIMIT: usize = 4000;

/// The contract's `RegradeRequest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RegradeRequest {
    pub id: i64,
    pub assignment_id: String,
    pub submission_id: i64,
    pub question_id: String,
    pub reason: String,
    pub recorded_by: Option<String>,
    pub recorded_at: String,
    /// `open`, `resolved` or `denied`.
    pub status: String,
    pub reply: String,
    pub closed_by: Option<String>,
    pub closed_at: Option<String>,
}

pub fn record_regrade_request(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    question_id: &str,
    reason: &str,
    actor: Option<&str>,
) -> Result<RegradeRequest, SubmissionError> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(SubmissionError::Invalid(
            "Write the student's reason for the request.".into(),
        ));
    }
    if reason.chars().count() > TEXT_LIMIT {
        return Err(SubmissionError::Invalid(format!(
            "Write a reason of at most {TEXT_LIMIT} characters."
        )));
    }
    let recorded_at = utc_now_iso();
    transact(course, |db| {
        let there = |sql: &str| -> Result<bool, rusqlite::Error> {
            Ok(db
                .query_row(sql, (assignment_id, submission_id, question_id), |_| Ok(()))
                .optional()?
                .is_some())
        };
        if !there(
            "SELECT 1 FROM answers WHERE assignment_id=?1 AND submission_id=?2 AND question_id=?3",
        )? {
            return Err(SubmissionError::NotFound("Answer not found.".into()));
        }
        if there(
            "SELECT 1 FROM regrade_requests WHERE assignment_id=?1 AND submission_id=?2
             AND question_id=?3 AND status='open'",
        )? {
            return Err(SubmissionError::Conflict(
                "This answer already has an open regrade request.".into(),
            ));
        }
        let id = db.query_row(
            "INSERT INTO regrade_requests (assignment_id, submission_id, question_id, reason,
             recorded_by, recorded_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING id",
            (
                assignment_id,
                submission_id,
                question_id,
                reason,
                actor,
                &recorded_at,
            ),
            |row| row.get(0),
        )?;
        submission_event(db, assignment_id, submission_id)?;
        Ok(RegradeRequest {
            id,
            assignment_id: assignment_id.into(),
            submission_id,
            question_id: question_id.into(),
            reason: reason.into(),
            recorded_by: actor.map(str::to_string),
            recorded_at: recorded_at.clone(),
            status: "open".into(),
            reply: String::new(),
            closed_by: None,
            closed_at: None,
        })
    })
}

const COLUMNS: &str = "id, assignment_id, submission_id, question_id, reason, recorded_by, \
     recorded_at, status, reply, closed_by, closed_at";

fn request(row: &Row<'_>) -> rusqlite::Result<RegradeRequest> {
    Ok(RegradeRequest {
        id: row.get(0)?,
        assignment_id: row.get(1)?,
        submission_id: row.get(2)?,
        question_id: row.get(3)?,
        reason: row.get(4)?,
        recorded_by: row.get(5)?,
        recorded_at: row.get(6)?,
        status: row.get(7)?,
        reply: row.get(8)?,
        closed_by: row.get(9)?,
        closed_at: row.get(10)?,
    })
}

/// An assignment's requests: the open ones first, then the newest.
pub fn regrade_requests(
    course: &Course,
    assignment_id: &str,
) -> Result<Vec<RegradeRequest>, SubmissionError> {
    read(course, |db| {
        let mut statement = db.prepare(&format!(
            "SELECT {COLUMNS} FROM regrade_requests WHERE assignment_id=?1
             ORDER BY status != 'open', id DESC"
        ))?;
        let rows = statement.query_map([assignment_id], request)?;
        Ok(rows.collect::<Result<_, _>>()?)
    })
}

/// How a request is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegradeDecision {
    Resolved,
    Denied,
}

/// Close an open request with a reply to the student, which denying needs.
/// One that someone else closed meanwhile is refused.
pub fn close_regrade_request(
    course: &Course,
    assignment_id: &str,
    request_id: i64,
    decision: RegradeDecision,
    reply: &str,
    actor: Option<&str>,
) -> Result<RegradeRequest, SubmissionError> {
    let reply = reply.trim();
    if decision == RegradeDecision::Denied && reply.is_empty() {
        return Err(SubmissionError::Invalid(
            "Write a reply to the student before denying the request.".into(),
        ));
    }
    if reply.chars().count() > TEXT_LIMIT {
        return Err(SubmissionError::Invalid(format!(
            "Write a reply of at most {TEXT_LIMIT} characters."
        )));
    }
    let status = match decision {
        RegradeDecision::Resolved => "resolved",
        RegradeDecision::Denied => "denied",
    };
    let find = |db: &Connection| {
        let sql =
            format!("SELECT {COLUMNS} FROM regrade_requests WHERE id=?1 AND assignment_id=?2");
        let found = db.query_row(&sql, (request_id, assignment_id), request);
        found
            .optional()?
            .ok_or_else(|| SubmissionError::NotFound("Regrade request not found.".into()))
    };
    transact(course, |db| {
        let before = find(db)?;
        if before.status != "open" {
            return Err(SubmissionError::Conflict(format!(
                "This request was already {}.",
                before.status
            )));
        }
        db.execute(
            "UPDATE regrade_requests SET status=?1, reply=?2, closed_by=?3, closed_at=?4
             WHERE id=?5",
            (status, reply, actor, utc_now_iso(), request_id),
        )?;
        submission_event(db, assignment_id, before.submission_id)?;
        find(db)
    })
}
