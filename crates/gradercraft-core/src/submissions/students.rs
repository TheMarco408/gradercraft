//! What people say about a paper itself: whose it is (chosen by a person, or
//! suggested from the roster) and whether it was turned in late.

use super::{SubmissionError, no_submission, refresh_feedback, submission_event, transact};
use crate::course::{Course, IdentityCandidate, Submission};
use rusqlite::{Connection, OptionalExtension};

const NAME_LIMIT: usize = 200;
const ID_LIMIT: usize = 100;

/// A student as someone wrote them down: a name and an ID.
#[derive(Debug, Clone, Copy)]
pub struct Named<'a> {
    pub name: &'a str,
    pub student_id: &'a str,
}

/// The name and ID with their spaces tidied, or why they cannot be kept.
pub(super) fn tidy(student: Named<'_>) -> Result<(String, String), SubmissionError> {
    let Named { name, student_id } = student;
    if name.chars().count() > NAME_LIMIT || student_id.chars().count() > ID_LIMIT {
        return Err(SubmissionError::Invalid(format!(
            "Names can have at most {NAME_LIMIT} characters, and student IDs {ID_LIMIT}."
        )));
    }
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok((name, student_id.trim().to_string()))
}

/// The name and ID a paper has now, both empty when it has no student;
/// `None` when there is no such paper.
pub(super) fn student_of(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
) -> Result<Option<(String, String)>, SubmissionError> {
    Ok(db
        .query_row(
            "SELECT coalesce(json_extract(original, '$.student_name'), ''),
             coalesce(json_extract(original, '$.student_id'), '')
             FROM submissions WHERE assignment_id=?1 AND id=?2",
            (assignment_id, submission_id),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

/// Write a person's choice of student: it has no match percentage and is not
/// changed by a later match.
pub(super) fn name_paper(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
    name: &str,
    student_id: &str,
) -> Result<(), SubmissionError> {
    let changed = db.execute(
        "UPDATE submissions SET original=json_set(original, '$.student_name', ?3,
         '$.student_id', ?4, '$.name_confidence', NULL, '$.id_confidence', NULL,
         '$.identity_read', json('false'), '$.id_candidates', json('[]'))
         WHERE assignment_id=?1 AND id=?2",
        (assignment_id, submission_id, name, student_id),
    )?;
    if changed == 0 {
        return Err(no_submission());
    }
    refresh_feedback(db, assignment_id, submission_id)?;
    submission_event(db, assignment_id, submission_id)?;
    Ok(())
}

/// Say whose paper it is, as an instructor may: any student, also over
/// another one.
pub fn set_student(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    name: &str,
    student_id: &str,
) -> Result<Submission, SubmissionError> {
    let (name, student_id) = tidy(Named { name, student_id })?;
    transact(course, |db| {
        name_paper(db, assignment_id, submission_id, &name, &student_id)
    })?;
    paper(course, assignment_id, submission_id)
}

/// Say whose paper it is, as a grader may: fill in what is missing, or confirm
/// the student that is there. Another student is refused, whoever chose the
/// present one and however recently, because a mistake would give someone
/// another student's grade. See [`super::suggest_other_student`].
pub fn fill_in_student(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    name: &str,
    student_id: &str,
) -> Result<Submission, SubmissionError> {
    let (name, student_id) = tidy(Named { name, student_id })?;
    transact(course, |db| {
        // Read in the same transaction as the write, so that a student chosen
        // a moment ago is seen.
        let (old_name, old_id) =
            student_of(db, assignment_id, submission_id)?.ok_or_else(no_submission)?;
        let keeps = |old: &str, new: &str| old.is_empty() || old == new;
        if !keeps(&old_name, &name) || !keeps(&old_id, &student_id) {
            return Err(SubmissionError::Conflict(
                "This paper already has a student. Suggest the other student instead, and an \
                 instructor decides."
                    .into(),
            ));
        }
        name_paper(db, assignment_id, submission_id, &name, &student_id)
    })?;
    paper(course, assignment_id, submission_id)
}

/// Mark a paper as turned in late, or take the mark off. The mark is a label
/// only: no answer or score is touched. Fails when there is no such paper.
pub fn set_late(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    late: bool,
) -> Result<Submission, SubmissionError> {
    transact(course, |db| {
        let changed = db.execute(
            "UPDATE submissions SET late=?3 WHERE assignment_id=?1 AND id=?2",
            (assignment_id, submission_id, late),
        )?;
        if changed == 0 {
            return Err(no_submission());
        }
        submission_event(db, assignment_id, submission_id)?;
        Ok(())
    })?;
    paper(course, assignment_id, submission_id)
}

/// One paper, as the Submissions page lists it.
fn paper(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
) -> Result<Submission, SubmissionError> {
    course
        .submissions(assignment_id)?
        .into_iter()
        .find(|submission| submission.id == submission_id)
        .ok_or_else(no_submission)
}

/// Who reading a paper says it belongs to: a roster match, or the students
/// it could be.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Suggestion {
    pub name: String,
    pub student_id: String,
    pub match_percent: Option<f64>,
    pub candidates: Vec<IdentityCandidate>,
}

/// Fill in a suggestion, unless a person (or an earlier match) already named
/// the paper. Returns whether it did.
pub fn suggest_student(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    found: &Suggestion,
) -> Result<bool, SubmissionError> {
    let candidates = super::to_json(&found.candidates)?;
    transact(course, |db| {
        let changed = db.execute(
            "UPDATE submissions SET original=json_set(original, '$.student_name', ?3,
             '$.student_id', ?4, '$.name_confidence', ?5, '$.id_confidence', NULL,
             '$.identity_read', json('false'), '$.id_candidates', json(?6))
             WHERE assignment_id=?1 AND id=?2
             AND (coalesce(json_extract(original, '$.student_name'), '') = ''
                  OR coalesce(json_extract(original, '$.identity_read'), 0))",
            (
                assignment_id,
                submission_id,
                &found.name,
                &found.student_id,
                found.match_percent,
                &candidates,
            ),
        )?;
        if changed > 0 {
            refresh_feedback(db, assignment_id, submission_id)?;
            submission_event(db, assignment_id, submission_id)?;
        }
        Ok(changed > 0)
    })
}
