//! Whose paper it is: chosen by a person, or suggested from the roster.

use super::{SubmissionError, no_submission, refresh_feedback, submission_event, transact};
use crate::course::{Course, IdentityCandidate, Submission};

const NAME_LIMIT: usize = 200;
const ID_LIMIT: usize = 100;

/// Say whose paper it is. Spaces are tidied; a person's choice has no match
/// percentage and is not changed by a later match.
pub fn set_student(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    name: &str,
    student_id: &str,
) -> Result<Submission, SubmissionError> {
    if name.chars().count() > NAME_LIMIT || student_id.chars().count() > ID_LIMIT {
        return Err(SubmissionError::Invalid(format!(
            "Names can have at most {NAME_LIMIT} characters, and student IDs {ID_LIMIT}."
        )));
    }
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let student_id = student_id.trim();
    transact(course, |db| {
        let changed = db.execute(
            "UPDATE submissions SET original=json_set(original, '$.student_name', ?3,
             '$.student_id', ?4, '$.name_confidence', NULL, '$.id_confidence', NULL,
             '$.identity_read', json('false'), '$.id_candidates', json('[]'))
             WHERE assignment_id=?1 AND id=?2",
            (assignment_id, submission_id, &name, student_id),
        )?;
        if changed == 0 {
            return Err(no_submission());
        }
        refresh_feedback(db, assignment_id, submission_id)?;
        submission_event(db, assignment_id, submission_id)?;
        Ok(())
    })?;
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
