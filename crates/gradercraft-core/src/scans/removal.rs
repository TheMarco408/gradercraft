//! Taking a submission off an assignment without losing it, and putting it
//! back.
//!
//! A removed submission is kept whole (its answers, grades, feedback job and
//! requests) in `removed_submissions`. A paper cut from a scan goes back to
//! that scan as loose pages, so Undo works until those pages are moved or
//! processed again.

use super::{
    ScanBatch, ScanError, ScanStatus, coordinate, get_batch, list_batches, require_assignment,
    save_changed,
};
use crate::course::{Course, CourseError};
use crate::qa::parse_qa_markdown;
use crate::registry::utc_now_iso;
use crate::submissions::{SubmissionDocument, UnusableGrade, carry_to_key, submission_event};
use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// The tables kept with a removed submission, and their columns. A request
/// keeps its number, so it is the same one after Undo.
const KEPT: [(&str, &[&str]); 4] = [
    (
        "feedback_jobs",
        &["generation", "status", "error", "artifact"],
    ),
    (
        "regrade_requests",
        &[
            "id",
            "question_id",
            "reason",
            "recorded_by",
            "recorded_at",
            "status",
            "reply",
            "closed_by",
            "closed_at",
        ],
    ),
    (
        "change_requests",
        &[
            "id",
            "question_id",
            "requested_by",
            "graded_by",
            "edit",
            "created",
            "status",
            "decided_by",
            "decided",
        ],
    ),
    (
        "student_suggestions",
        &[
            "id",
            "seen_name",
            "seen_id",
            "student_name",
            "student_id",
            "reason",
            "suggested_by",
            "created",
            "status",
            "decided_by",
            "decided",
        ],
    ),
];

const GONE: &str = "This submission was not removed, or it cannot be restored any more.";

/// What goes with a submission, for the dialog that asks (the contract's
/// `RemovalInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemovalInfo {
    pub submission_id: i64,
    pub student_name: String,
    pub student_id: String,
    pub answers: i64,
    pub graded: i64,
    pub open_regrades: i64,
    pub sent_to_canvas: bool,
    pub from_scan: bool,
}

/// A removed submission (the contract's `RemovedInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemovedInfo {
    pub submission_id: i64,
    pub student_name: String,
    pub student_id: String,
    pub graded: usize,
    pub removed_by: Option<String>,
    pub removed_at: String,
    pub from_scan: bool,
    pub can_undo: bool,
    pub why_not: String,
}

/// Where a removed paper's pages went.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ScanPlace {
    batch: String,
    group: String,
    pages: Vec<(u32, u16)>,
}

struct Removed {
    info: RemovedInfo,
    scan: Option<ScanPlace>,
}

fn corrupt(e: impl std::fmt::Display) -> CourseError {
    CourseError::Corrupt(format!("A removed submission could not be read: {e}"))
}

struct Paper {
    original: String,
    version: Option<String>,
    source_key: String,
    late: bool,
}

fn paper(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
) -> Result<Option<Paper>, CourseError> {
    Ok(db
        .query_row(
            "SELECT original, version, source_key, late FROM submissions WHERE assignment_id=?1 AND id=?2",
            (assignment_id, submission_id),
            |row| {
                Ok(Paper {
                    original: row.get(0)?,
                    version: row.get(1)?,
                    source_key: row.get(2)?,
                    late: row.get(3)?,
                })
            },
        )
        .optional()?)
}

fn no_submission() -> ScanError {
    ScanError::NotFound("Submission not found.".into())
}

pub fn removal_info(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
) -> Result<RemovalInfo, ScanError> {
    require_assignment(course, assignment_id)?;
    let found = course.read(|db| {
        let Some(paper) = paper(db, assignment_id, submission_id)? else {
            return Ok(None);
        };
        let original: SubmissionDocument =
            serde_json::from_str(&paper.original).map_err(corrupt)?;
        let key = (assignment_id, submission_id);
        let (answers, graded) = db.query_row(
            "SELECT count(*), coalesce(sum(json_extract(value, '$.points_awarded') IS NOT NULL), 0)
             FROM answers WHERE assignment_id=?1 AND submission_id=?2",
            key,
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let open_regrades = db.query_row(
            "SELECT count(*) FROM regrade_requests
             WHERE assignment_id=?1 AND submission_id=?2 AND status='open'",
            key,
            |row| row.get(0),
        )?;
        let student_id = original.student_id.trim().to_string();
        let sent_to_canvas = !student_id.is_empty()
            && db.query_row(
                "SELECT EXISTS (SELECT 1 FROM canvas_posts
                 WHERE assignment_id=?1 AND lower(trim(student_id))=?2)",
                (assignment_id, student_id.to_lowercase()),
                |row| row.get(0),
            )?;
        Ok(Some(RemovalInfo {
            submission_id,
            student_name: original.student_name,
            student_id,
            answers,
            graded,
            open_regrades,
            sent_to_canvas,
            from_scan: paper.source_key.starts_with("scan-"),
        }))
    })?;
    found.ok_or_else(no_submission)
}

fn note_history(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
    actor: Option<&str>,
    (before, after): (&str, &str),
) -> Result<String, CourseError> {
    let actor = match actor {
        Some(actor) => actor.to_string(),
        None => db.query_row("SELECT actor FROM workspace", [], |row| row.get(0))?,
    };
    db.execute(
        "INSERT INTO history (assignment_id, submission_id, question_id, actor, timestamp, before, after)
         VALUES (?1, ?2, '', ?3, ?4, ?5, ?6)",
        (
            assignment_id,
            submission_id,
            &actor,
            utc_now_iso(),
            json!({ "submission": before }).to_string(),
            json!({ "submission": after }).to_string(),
        ),
    )?;
    Ok(actor)
}

/// Move a submission into `removed_submissions`. Returns whether it was marked
/// late, or `None` when there is no such submission.
fn set_aside(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
    actor: Option<&str>,
    scan: Option<&ScanPlace>,
) -> Result<Option<bool>, CourseError> {
    let key = (assignment_id, submission_id);
    let Some(paper) = paper(db, assignment_id, submission_id)? else {
        return Ok(None);
    };
    let mut snapshot = Map::new();
    snapshot.insert(
        "submission".into(),
        json!({
            "id": submission_id, "original": paper.original, "version": paper.version,
            "source_key": paper.source_key, "late": i64::from(paper.late),
        }),
    );
    let mut rows = |name: &str, columns: &[&str]| -> Result<(), CourseError> {
        let mut statement = db.prepare(&format!(
            "SELECT {} FROM {name} WHERE assignment_id=?1 AND submission_id=?2 ORDER BY rowid",
            columns.join(", ")
        ))?;
        let found = statement
            .query_map(key, |row| {
                let mut item = Map::new();
                for (index, column) in columns.iter().enumerate() {
                    let value = match row.get::<_, SqlValue>(index)? {
                        SqlValue::Null => Value::Null,
                        SqlValue::Integer(n) => json!(n),
                        SqlValue::Real(n) => json!(n),
                        SqlValue::Text(text) => json!(text),
                        SqlValue::Blob(_) => Value::Null,
                    };
                    item.insert((*column).into(), value);
                }
                Ok(Value::Object(item))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        snapshot.insert(name.into(), Value::Array(found));
        Ok(())
    };
    rows("answers", &["question_id", "value"])?;
    for (table, columns) in KEPT {
        rows(table, columns)?;
    }
    let actor = note_history(db, assignment_id, submission_id, actor, ("in", "removed"))?;
    db.execute(
        "INSERT OR REPLACE INTO removed_submissions (assignment_id, submission_id, source_key,
         snapshot, scan, removed_by, removed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        (
            assignment_id,
            submission_id,
            &paper.source_key,
            Value::Object(snapshot).to_string(),
            scan.map(serde_json::to_string)
                .transpose()
                .map_err(corrupt)?,
            &actor,
            utc_now_iso(),
        ),
    )?;
    // Nothing is left to cut again once the paper is off.
    for table in ["recuts", "answers"]
        .into_iter()
        .chain(KEPT.map(|(table, _)| table))
    {
        db.execute(
            &format!("DELETE FROM {table} WHERE assignment_id=?1 AND submission_id=?2"),
            key,
        )?;
    }
    db.execute(
        "DELETE FROM submissions WHERE assignment_id=?1 AND id=?2",
        key,
    )?;
    submission_event(db, assignment_id, submission_id)?;
    Ok(Some(paper.late))
}

/// `None` when it was put back; else why it cannot be.
fn put_back(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
    actor: Option<&str>,
) -> Result<Option<ScanError>, CourseError> {
    let key = (assignment_id, submission_id);
    let stored: Option<(String, String)> = db
        .query_row(
            "SELECT source_key, snapshot FROM removed_submissions
             WHERE assignment_id=?1 AND submission_id=?2",
            key,
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((source_key, snapshot)) = stored else {
        return Ok(Some(ScanError::NotFound(GONE.into())));
    };
    let taken: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM submissions WHERE assignment_id=?1 AND (id=?2 OR source_key=?3))",
        (assignment_id, submission_id, &source_key),
        |row| row.get(0),
    )?;
    if taken {
        return Ok(Some(ScanError::Conflict(
            "Another submission was made from this paper after it was removed.".into(),
        )));
    }
    let snapshot: Value = serde_json::from_str(&snapshot).map_err(corrupt)?;
    let insert = |table: &str, columns: &[&str], item: &Value| -> Result<(), CourseError> {
        let mut values = vec![
            SqlValue::Text(assignment_id.into()),
            SqlValue::Integer(submission_id),
        ];
        values.extend(columns.iter().map(|column| match &item[*column] {
            Value::Null => SqlValue::Null,
            Value::Bool(flag) => SqlValue::Integer(i64::from(*flag)),
            Value::Number(n) => n.as_i64().map_or_else(
                || SqlValue::Real(n.as_f64().unwrap_or_default()),
                SqlValue::Integer,
            ),
            Value::String(text) => SqlValue::Text(text.clone()),
            other => SqlValue::Text(other.to_string()),
        }));
        let id = if table == "submissions" {
            "id"
        } else {
            "submission_id"
        };
        let places = vec!["?"; values.len()].join(", ");
        db.execute(
            &format!(
                "INSERT INTO {table} (assignment_id, {id}, {}) VALUES ({places})",
                columns.join(", ")
            ),
            params_from_iter(values),
        )?;
        Ok(())
    };
    let mut submission = snapshot["submission"].clone();
    // A paper removed before submissions could be late has no mark saved.
    if submission["late"].is_null() {
        submission["late"] = json!(0);
    }
    insert(
        "submissions",
        &["original", "version", "source_key", "late"],
        &submission,
    )?;
    for (table, columns) in std::iter::once(("answers", &["question_id", "value"][..])).chain(KEPT)
    {
        for item in snapshot[table].as_array().into_iter().flatten() {
            insert(table, columns, item)?;
        }
    }
    db.execute(
        "DELETE FROM removed_submissions WHERE assignment_id=?1 AND submission_id=?2",
        key,
    )?;
    note_history(db, assignment_id, submission_id, actor, ("removed", "in"))?;
    submission_event(db, assignment_id, submission_id)?;
    Ok(None)
}

fn restore_row(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    actor: Option<&str>,
) -> Result<(), ScanError> {
    course.write_or_undo(|db| {
        if let Some(refusal) = put_back(db, assignment_id, submission_id, actor)? {
            return Err(refusal);
        }
        // The answer key may have changed while the paper was off. Its answers
        // still hold the old questions, so bring them up to the current key.
        let source: String = db.query_row(
            "SELECT source FROM assignments WHERE id=?1",
            [assignment_id],
            |row| row.get(0),
        )?;
        let key = parse_qa_markdown(&source).map_err(|e| ScanError::Invalid(e.message))?;
        carry_to_key(db, assignment_id, &key, None, UnusableGrade::Clear, actor)?;
        Ok(())
    })
}

/// The scan and group a removed paper's pages went back to (its place among
/// the groups), or why they cannot be found.
fn loose_group(
    course: &Course,
    assignment_id: &str,
    scan: &ScanPlace,
    submission_id: i64,
) -> Result<(ScanBatch, usize), &'static str> {
    let batch =
        get_batch(course, assignment_id, &scan.batch).map_err(|_| "Its scan was deleted.")?;
    let index = batch
        .groups
        .iter()
        .position(|group| {
            group.key == scan.group && group.removed_submission == Some(submission_id)
        })
        .ok_or("Its pages were moved or processed again.")?;
    let pages = batch.groups[index]
        .pages
        .iter()
        .map(|page| (page.number, page.rotation));
    if !pages.eq(scan.pages.iter().copied()) {
        return Err("Its pages were moved.");
    }
    if batch.status.busy() {
        return Err("Its scan is processing. Try again when it is done.");
    }
    Ok((batch, index))
}

fn every_removed(course: &Course, assignment_id: &str) -> Result<Vec<Removed>, ScanError> {
    type Row = (i64, String, Option<String>, Option<String>, String);
    let rows: Vec<Row> = course.read(|db| {
        let mut statement = db.prepare(
            "SELECT submission_id, snapshot, scan, removed_by, removed_at FROM removed_submissions
             WHERE assignment_id=?1 ORDER BY removed_at DESC, submission_id DESC",
        )?;
        let rows = statement.query_map([assignment_id], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    })?;
    rows.into_iter()
        .map(|(submission_id, snapshot, scan, removed_by, removed_at)| {
            let snapshot: Value = serde_json::from_str(&snapshot).map_err(corrupt)?;
            let original: SubmissionDocument =
                serde_json::from_str(snapshot["submission"]["original"].as_str().unwrap_or("{}"))
                    .map_err(corrupt)?;
            let graded = snapshot["answers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|answer| serde_json::from_str::<Value>(answer["value"].as_str()?).ok())
                .filter(|answer| !answer["points_awarded"].is_null())
                .count();
            let scan: Option<ScanPlace> = scan
                .map(|scan| serde_json::from_str(&scan))
                .transpose()
                .map_err(corrupt)?;
            let why_not = scan
                .as_ref()
                .and_then(|scan| loose_group(course, assignment_id, scan, submission_id).err())
                .unwrap_or_default();
            Ok(Removed {
                info: RemovedInfo {
                    submission_id,
                    student_name: original.student_name,
                    student_id: original.student_id,
                    graded,
                    removed_by,
                    removed_at,
                    from_scan: scan.is_some(),
                    can_undo: why_not.is_empty(),
                    why_not: why_not.into(),
                },
                scan,
            })
        })
        .collect()
}

/// The assignment's removed submissions, the last removed first.
pub fn removed(course: &Course, assignment_id: &str) -> Result<Vec<RemovedInfo>, ScanError> {
    let _guard = coordinate();
    require_assignment(course, assignment_id)?;
    Ok(every_removed(course, assignment_id)?
        .into_iter()
        .map(|item| item.info)
        .collect())
}

/// Take a submission off the assignment. `actor` is the signed-in person,
/// `None` for the course's owner.
pub fn remove(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    actor: Option<&str>,
) -> Result<RemovedInfo, ScanError> {
    let _guard = coordinate();
    require_assignment(course, assignment_id)?;
    let found = list_batches(course, assignment_id)?
        .into_iter()
        .find_map(|batch| {
            let index = batch
                .groups
                .iter()
                .position(|group| group.submission_id == Some(submission_id))?;
            Some((batch, index))
        });
    if found.as_ref().is_some_and(|(batch, _)| batch.status.busy()) {
        return Err(ScanError::Conflict(
            "Wait for this paper's scan to finish processing before removing it.".into(),
        ));
    }
    let scan = found.as_ref().map(|(batch, index)| ScanPlace {
        batch: batch.id.clone(),
        group: batch.groups[*index].key.clone(),
        pages: batch.groups[*index]
            .pages
            .iter()
            .map(|page| (page.number, page.rotation))
            .collect(),
    });
    let late = course
        .write(|db| set_aside(db, assignment_id, submission_id, actor, scan.as_ref()))?
        .ok_or_else(no_submission)?;
    if let Some((mut batch, index)) = found {
        let group = &mut batch.groups[index];
        group.submission_id = None;
        group.removed_submission = Some(submission_id);
        // Making the submission again from these pages keeps the mark as it
        // was last set.
        group.late = late;
        group.error.clear();
        if batch.status != ScanStatus::Removed {
            batch.status = ScanStatus::Review;
        }
        batch.message = "A submission was removed. Its pages are back here: move them to another paper, create the submission again, or leave them out.".into();
        if save_changed(course, assignment_id, &mut batch).is_err() {
            restore_row(course, assignment_id, submission_id, actor)?;
            return Err(ScanError::Failed(
                "Could not return the pages to the scan.".into(),
            ));
        }
    }
    every_removed(course, assignment_id)?
        .into_iter()
        .map(|item| item.info)
        .find(|info| info.submission_id == submission_id)
        .ok_or_else(no_submission)
}

/// Put a removed submission back as it was. Returns its removal's record.
pub fn restore(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    actor: Option<&str>,
) -> Result<RemovedInfo, ScanError> {
    let _guard = coordinate();
    require_assignment(course, assignment_id)?;
    let item = every_removed(course, assignment_id)?
        .into_iter()
        .find(|item| item.info.submission_id == submission_id)
        .ok_or_else(|| ScanError::NotFound(GONE.into()))?;
    let found = match &item.scan {
        None => None,
        Some(scan) => Some(
            loose_group(course, assignment_id, scan, submission_id)
                .map_err(|why| ScanError::Conflict(format!("{why} It cannot be restored.")))?,
        ),
    };
    restore_row(course, assignment_id, submission_id, actor)?;
    if let Some((mut batch, index)) = found {
        batch.groups[index].submission_id = Some(submission_id);
        batch.groups[index].removed_submission = None;
        if batch.status == ScanStatus::Review
            && batch
                .groups
                .iter()
                .all(|group| group.submission_id.is_some())
        {
            batch.status = ScanStatus::Ready;
        }
        batch.message = "Submission restored.".into();
        save_changed(course, assignment_id, &mut batch)?;
    }
    Ok(item.info)
}
