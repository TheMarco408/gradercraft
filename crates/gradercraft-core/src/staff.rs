//! A course's staff: who may sign in to it, as a grader or an instructor,
//! and which questions each of them grades. Server admins are instructors in
//! every course and are set in the server's settings, not here.

use crate::accounts::normalize_email;
use crate::assignments::{self, record_event};
use crate::course::{Course, CourseError};
use crate::qa::{QaQuestion, parse_qa_markdown};
use crate::settings::ServerSettings;
use crate::submissions::graded_questions;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StaffRole {
    Instructor,
    Grader,
}

impl StaffRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::Instructor => "instructor",
            Self::Grader => "grader",
        }
    }
}

/// The contract's `StaffMember`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffMember {
    pub email: String,
    pub role: StaffRole,
}

/// The contract's `Staff`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Staff {
    /// Where addresses must be; empty allows any.
    pub domains: BTreeSet<String>,
    pub admins: BTreeSet<String>,
    /// Everyone on the staff list who is not an admin, by email.
    pub staff: Vec<StaffMember>,
}

#[derive(Debug, thiserror::Error)]
pub enum StaffError {
    /// 422; the message is for the person.
    #[error("{0}")]
    Refused(String),
    /// 404.
    #[error("Assignment not found.")]
    NoAssignment,
    #[error(transparent)]
    Course(#[from] CourseError),
}

fn refuse<T>(message: String) -> Result<T, StaffError> {
    Err(StaffError::Refused(message))
}

fn members(course: &Course) -> Result<Vec<StaffMember>, CourseError> {
    course.read(|db| {
        let mut statement = db.prepare("SELECT email, role FROM staff ORDER BY email")?;
        let rows = statement.query_map([], |row| {
            let role: String = row.get(1)?;
            Ok(StaffMember {
                email: row.get(0)?,
                // The table allows only the two.
                role: match role.as_str() {
                    "instructor" => StaffRole::Instructor,
                    _ => StaffRole::Grader,
                },
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    })
}

pub fn staff(course: &Course, settings: &ServerSettings) -> Result<Staff, StaffError> {
    let mut staff = members(course)?;
    staff.retain(|member| !settings.admins.contains(&member.email));
    Ok(Staff {
        domains: settings.allowed_domains.clone(),
        admins: settings.admins.clone(),
        staff,
    })
}

/// Put someone on the staff list.
pub fn add(
    course: &Course,
    settings: &ServerSettings,
    member: &StaffMember,
) -> Result<(), StaffError> {
    let email = normalize_email(&member.email);
    if !settings.allows(&email) {
        return refuse(format!(
            "Enter one email address sign-in allows ({}).",
            settings.domains_text()
        ));
    }
    if settings.admins.contains(&email) {
        return refuse(format!(
            "{email} is an admin, so they're already an instructor."
        ));
    }
    let added = course.write(|db| {
        Ok(db.execute(
            "INSERT OR IGNORE INTO staff (email, role) VALUES (?1, ?2)",
            (&email, member.role.as_str()),
        )?)
    })?;
    if added == 0 {
        return refuse(format!("{email} is already on the staff."));
    }
    Ok(())
}

/// The address of someone whose access `by` may change: not their own, so a
/// course cannot lose its last instructor by a slip, and not an admin's.
fn editable(
    settings: &ServerSettings,
    email: &str,
    by: Option<&str>,
) -> Result<String, StaffError> {
    let email = normalize_email(email);
    if by == Some(email.as_str()) {
        return refuse("You can't change your own access. Ask another instructor.".into());
    }
    if settings.admins.contains(&email) {
        return refuse(format!(
            "{email} is an admin. Admins are set in the server settings."
        ));
    }
    Ok(email)
}

/// Change someone's role. `by` is the signed-in person, `None` for the owner.
pub fn change_role(
    course: &Course,
    settings: &ServerSettings,
    member: &StaffMember,
    by: Option<&str>,
) -> Result<(), StaffError> {
    let email = editable(settings, &member.email, by)?;
    let changed = course.write(|db| {
        Ok(db.execute(
            "UPDATE staff SET role=?2 WHERE email=?1",
            (&email, member.role.as_str()),
        )?)
    })?;
    if changed == 0 {
        return refuse(format!("{email} isn't on the staff."));
    }
    Ok(())
}

/// Take someone off the staff list. Their questions become unassigned; the
/// grades they gave stay.
pub fn remove(
    course: &Course,
    settings: &ServerSettings,
    email: &str,
    by: Option<&str>,
) -> Result<(), StaffError> {
    let email = editable(settings, email, by)?;
    let removed = course.write(|db| {
        let removed = db.execute("DELETE FROM staff WHERE email=?1", [&email])?;
        if removed > 0 {
            db.execute("DELETE FROM question_assignments WHERE grader=?1", [&email])?;
        }
        Ok(removed)
    })?;
    if removed == 0 {
        return refuse(format!("{email} isn't on the staff."));
    }
    Ok(())
}

// ----- Dividing grading -----

/// The contract's `QuestionAssignments`: question id to the person who
/// grades it; unassigned questions are left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuestionAssignments {
    pub assignments: BTreeMap<String, String>,
    /// Who a question can be assigned to: the staff and the admins.
    pub people: BTreeSet<String>,
}

fn people(course: &Course, settings: &ServerSettings) -> Result<BTreeSet<String>, CourseError> {
    let staff = members(course)?.into_iter().map(|member| member.email);
    Ok(staff.chain(settings.admins.iter().cloned()).collect())
}

fn assignment_source(course: &Course, assignment_id: &str) -> Result<String, StaffError> {
    assignments::source(course, assignment_id).map_err(|e| match e {
        assignments::AssignmentError::Course(e) => StaffError::Course(e),
        _ => StaffError::NoAssignment,
    })
}

pub fn question_assignments(
    course: &Course,
    settings: &ServerSettings,
    assignment_id: &str,
) -> Result<QuestionAssignments, StaffError> {
    assignment_source(course, assignment_id)?;
    let assignments = course.read(|db| {
        let mut statement = db.prepare(
            "SELECT question_id, grader FROM question_assignments WHERE assignment_id=?1",
        )?;
        let rows = statement.query_map([assignment_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    })?;
    Ok(QuestionAssignments {
        assignments,
        people: people(course, settings)?,
    })
}

/// Replace who grades which question of an assignment. Nothing changes when
/// one of them is refused.
pub fn assign_questions(
    course: &Course,
    settings: &ServerSettings,
    assignment_id: &str,
    wanted: &BTreeMap<String, String>,
) -> Result<(), StaffError> {
    let key = parse_qa_markdown(&assignment_source(course, assignment_id)?)
        .map_err(|e| StaffError::Refused(e.message))?;
    let ids = |questions: &[QaQuestion]| -> Vec<String> {
        let questions = graded_questions(questions).into_iter();
        questions.map(|question| question.id).collect()
    };
    let known: BTreeSet<String> = ids(&key.questions)
        .into_iter()
        .chain(key.version_questions.values().flat_map(|q| ids(q)))
        .collect();
    let people = people(course, settings)?;
    for (question, grader) in wanted {
        if !known.contains(question) {
            return refuse(format!("This assignment has no question {question}."));
        }
        if !people.contains(grader) {
            return refuse(format!(
                "{grader} is not on the staff, so cannot be assigned questions."
            ));
        }
    }
    course.write(|db| {
        db.execute(
            "DELETE FROM question_assignments WHERE assignment_id=?1",
            [assignment_id],
        )?;
        for (question, grader) in wanted {
            db.execute(
                "INSERT INTO question_assignments VALUES (?1, ?2, ?3)",
                [assignment_id, question, grader],
            )?;
        }
        record_event(db, assignment_id, "assignment")
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, Course, ServerSettings) {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
        course
            .write(|db| {
                db.execute(
                    "INSERT INTO assignments VALUES ('a', 'Quiz', ?1)",
                    ["---\ntitle: Quiz\n---\n\n- (2 points) One\n\n- (4 points) Two\n  - (2 points) x\n  - (2 points) y\n"],
                )?;
                Ok(())
            })
            .unwrap();
        let settings = ServerSettings {
            allowed_domains: ["school.edu".to_string()].into(),
            admins: ["boss@school.edu".to_string()].into(),
            ..ServerSettings::default()
        };
        (dir, course, settings)
    }

    fn member(email: &str, role: StaffRole) -> StaffMember {
        StaffMember {
            email: email.into(),
            role,
        }
    }

    fn refusal<T: std::fmt::Debug>(done: Result<T, StaffError>) -> String {
        match done.unwrap_err() {
            StaffError::Refused(message) => message,
            other => panic!("{other}"),
        }
    }

    #[test]
    fn staff_are_added_changed_and_removed() {
        let (_dir, course, settings) = setup();
        let grader = StaffRole::Grader;
        add(&course, &settings, &member(" TA@School.edu ", grader)).unwrap();
        let listed = staff(&course, &settings).unwrap();
        assert_eq!(listed.staff, [member("ta@school.edu", grader)]);

        let again = add(&course, &settings, &member("ta@school.edu", grader));
        assert!(refusal(again).contains("already on the staff"));
        let outside = add(&course, &settings, &member("ta@other.edu", grader));
        assert!(refusal(outside).contains("@school.edu"));
        let admin = add(&course, &settings, &member("boss@school.edu", grader));
        assert!(refusal(admin).contains("is an admin"));

        let promoted = member("ta@school.edu", StaffRole::Instructor);
        change_role(&course, &settings, &promoted, None).unwrap();
        assert_eq!(staff(&course, &settings).unwrap().staff[0], promoted);
        let own = change_role(&course, &settings, &promoted, Some("ta@school.edu"));
        assert!(refusal(own).contains("your own access"));
        let own = remove(&course, &settings, "TA@school.edu", Some("ta@school.edu"));
        assert!(refusal(own).contains("your own access"));
        remove(&course, &settings, "ta@school.edu", None).unwrap();
        assert!(staff(&course, &settings).unwrap().staff.is_empty());
        assert!(refusal(remove(&course, &settings, "ta@school.edu", None)).contains("isn't on"));
    }

    #[test]
    fn questions_go_to_staff_and_come_back_when_someone_leaves() {
        let (_dir, course, settings) = setup();
        for email in ["ta@school.edu", "tb@school.edu"] {
            add(&course, &settings, &member(email, StaffRole::Grader)).unwrap();
        }
        let assign = |pairs: &[(&str, &str)]| {
            let wanted = pairs.iter().map(|(q, g)| (q.to_string(), g.to_string()));
            assign_questions(&course, &settings, "a", &wanted.collect())
        };
        assign(&[("q1", "ta@school.edu"), ("q2b", "tb@school.edu")]).unwrap();
        assert!(refusal(assign(&[("q9", "ta@school.edu")])).contains("no question q9"));
        // A question with parts is graded by its parts.
        assert!(refusal(assign(&[("q2", "ta@school.edu")])).contains("no question q2"));
        assert!(refusal(assign(&[("q1", "who@school.edu")])).contains("not on the staff"));

        let now = question_assignments(&course, &settings, "a").unwrap();
        assert_eq!(now.assignments.len(), 2);
        assert_eq!(now.people.len(), 3);
        remove(&course, &settings, "ta@school.edu", None).unwrap();
        let now = question_assignments(&course, &settings, "a").unwrap();
        assert_eq!(
            now.assignments,
            BTreeMap::from([("q2b".to_string(), "tb@school.edu".to_string())])
        );
        assert!(matches!(
            question_assignments(&course, &settings, "none"),
            Err(StaffError::NoAssignment)
        ));
    }
}
