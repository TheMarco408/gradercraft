//! Saving the answer key of an assignment and changing its versions.
//!
//! A key may change after papers are graded, as long as it keeps the same
//! questions and the same printed page. The saved answers then take the new
//! key and their grades follow it; [`crate::submissions`] has those rules.

use crate::assignments::{AssignmentError, record_event, title_of};
use crate::course::Course;
use crate::outline::{
    AssignmentOutline, add_version, assignment_outline, moved_questions, outline_lock,
    question_structure, remove_version,
};
use crate::qa::answers::{AnswerField, answer_fields, clean_answers};
use crate::qa::{
    QaDocument, QaQuestion, QaRubricItem, QuestionEdit, Space, edit_qa_markdown, find_qa_question,
    parse_qa_markdown, render_qa_markdown,
};
use crate::question_moves::require_same_places;
use crate::submissions::{UnusableGrade, carry_to_key};
use crate::template::{PrintedKey, own_pdf_versions, print_key, refresh_generated, store_printed};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

/// The contract's `AnswerKeyReplaced`: how many saved answers took the new
/// key and how many grades changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct AnswerKeyReplaced {
    pub refreshed: u32,
    pub regraded: u32,
}

/// The contract's `RubricEditResult`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RubricEditResult {
    pub changed: bool,
    pub regraded: u32,
    pub problems: Vec<String>,
}

fn stored_source(db: &Connection, assignment_id: &str) -> Result<Option<String>, AssignmentError> {
    Ok(db
        .query_row(
            "SELECT source FROM assignments WHERE id=?1",
            [assignment_id],
            |row| row.get(0),
        )
        .optional()?)
}

fn has_submissions(db: &Connection, assignment_id: &str) -> Result<bool, AssignmentError> {
    Ok(db
        .query_row(
            "SELECT 1 FROM submissions WHERE assignment_id=?1 LIMIT 1",
            [assignment_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Whether work on the papers has started: scans count, as submissions do.
pub fn has_papers(course: &Course, assignment_id: &str) -> Result<bool, AssignmentError> {
    if crate::assignments::scanned(course, assignment_id)? {
        return Ok(true);
    }
    Ok(course.read(|db| has_submissions(db, assignment_id).map_err(into_course))?)
}

/// Write the key and its title, and note the change in the course's feed.
fn write_key(
    db: &Connection,
    assignment_id: &str,
    source: &str,
    document: &QaDocument,
) -> Result<(), AssignmentError> {
    db.execute(
        "UPDATE assignments SET source=?1, title=?2 WHERE id=?3",
        [source, &title_of(document), assignment_id],
    )?;
    record_event(db, assignment_id, "assignment")?;
    Ok(())
}

/// Store `source` as the answer key of an assignment with no submissions, and
/// the outlines of the PDFs GraderCraft makes from it (`printed`).
/// On a PDF the teacher uploaded the questions must stay the same, so its
/// boxes stay with them.
fn store_key(
    db: &Connection,
    assignment_id: &str,
    stored: &str,
    source: &str,
    printed: &PrintedKey,
) -> Result<(), AssignmentError> {
    let document = parse_qa_markdown(source)?;
    let own = own_pdf_versions(db, assignment_id)?;
    if !own.is_empty() {
        require_same_places(&parse_qa_markdown(stored)?, &document, &own)?;
    }
    write_key(db, assignment_id, source, &document)?;
    store_printed(db, assignment_id, printed)?;
    Ok(())
}

/// Each version's writing space and page breaks: what the papers were printed
/// with, besides the questions themselves.
fn printed_layout(document: &QaDocument) -> Vec<(Option<Space>, bool)> {
    let lists: Vec<&[QaQuestion]> = if document.version_questions.is_empty() {
        vec![&document.questions]
    } else {
        document
            .version_questions
            .values()
            .map(Vec::as_slice)
            .collect()
    };
    lists
        .into_iter()
        .flatten()
        .flat_map(|question| {
            let parts = question.subquestions.iter();
            std::iter::once((question.space, question.new_page))
                .chain(parts.map(|part| (part.space, part.new_page)))
        })
        .collect()
}

/// Refuse a key that no longer fits the papers already printed and scanned.
/// Grades and answer boxes are tied to a question's place on the page, so the
/// questions, their order and their layout have to stay.
fn require_same_paper(before: &QaDocument, after: &QaDocument) -> Result<(), AssignmentError> {
    let refuse = |message: String| Err(AssignmentError::Conflict(message));
    if question_structure(before) != question_structure(after) {
        return refuse(
            "The answer key now has different questions. Questions cannot be added, removed, \
             renumbered or reordered once there are scans or submissions."
                .into(),
        );
    }
    let moved = moved_questions(before, after);
    if !moved.is_empty() {
        return refuse(format!(
            "{} moved to another place, but grades and answer boxes stay with each place. \
             Questions cannot be reordered once there are scans or submissions; duplicate the \
             assignment to change the order.",
            moved.join(", ")
        ));
    }
    if printed_layout(before) != printed_layout(after) {
        return refuse(
            "These papers are already printed and scanned, so answer space and page breaks \
             cannot change. Duplicate the assignment to change its layout."
                .into(),
        );
    }
    Ok(())
}

/// Why a save is refused when the last paper went while it was made: trying
/// again saves it with its outline.
const PAPERS_GONE: &str = "Submissions were removed while this was being saved. Save again.";

/// `PUT .../answer-key`: replace a whole answer key. `expected` is the key
/// the caller started from; `actor` is the signed-in person, `None` for the
/// course's owner. With papers, their grades follow the new key.
pub fn replace_key(
    course: &Course,
    assignment_id: &str,
    source: &str,
    expected: &str,
    actor: Option<&str>,
) -> Result<AnswerKeyReplaced, AssignmentError> {
    // With papers the printed page stays, so there is nothing to print. A key
    // that does not read is refused below, in the order callers rely on.
    let printed = match parse_qa_markdown(source) {
        Ok(document) if !has_papers(course, assignment_id)? => {
            Some(print_key(course, Some(assignment_id), &document)?)
        }
        _ => None,
    };
    // Held until the key is stored, so no scan is accepted in between and split
    // by the pages of the old outline.
    let _guard = crate::scans::coordinate();
    // Scans count as started work, as submissions do.
    let scanned = crate::assignments::scanned(course, assignment_id)?;
    course.write_or_undo(|db| {
        let stored = stored_source(db, assignment_id)?.ok_or(AssignmentError::NotFound)?;
        // A key that does not read is refused first, with where it is.
        let document = parse_qa_markdown(source)?;
        if stored != expected {
            return Err(AssignmentError::Conflict(
                "The answer key changed since this edit started. Read it again and retry.".into(),
            ));
        }
        if !scanned && !has_submissions(db, assignment_id)? {
            // The last paper was removed since the check above.
            let Some(printed) = &printed else {
                return Err(AssignmentError::Conflict(PAPERS_GONE.into()));
            };
            store_key(db, assignment_id, &stored, source, printed)?;
            return Ok(AnswerKeyReplaced::default());
        }
        require_same_paper(&parse_qa_markdown(&stored)?, &document)?;
        let done = carry_to_key(
            db,
            assignment_id,
            &document,
            None,
            UnusableGrade::Refuse,
            actor,
        )?;
        write_key(db, assignment_id, source, &document)?;
        Ok(done)
    })
}

/// A database failure inside a write closure, as the course error it is.
fn into_course(e: AssignmentError) -> crate::course::CourseError {
    match e {
        AssignmentError::Course(e) => e,
        other => crate::course::CourseError::Corrupt(other.to_string()),
    }
}

/// One question's rubric as an editor leaves it.
#[derive(Debug, Clone)]
pub struct RubricChange {
    pub version: Option<String>,
    pub rubric: Vec<QaRubricItem>,
    pub expected_rubric: Vec<QaRubricItem>,
    pub expected_answers: Option<Vec<String>>,
}

/// `PUT .../questions/{id}/rubric`: save one question's rubric. Saved grades
/// follow a reworded item and are scored again; `actor` is the signed-in
/// person, `None` for the course's owner.
pub fn edit_rubric(
    course: &Course,
    assignment_id: &str,
    question_id: &str,
    change: &RubricChange,
    actor: Option<&str>,
) -> Result<RubricEditResult, AssignmentError> {
    let done =
        course.write_or_undo(|db| edit_rubric_in(db, assignment_id, question_id, change, actor))?;
    if done.changed {
        // A rubric is not printed, so this only makes an outline that is
        // missing. The rubric is saved either way: a failure is not its error.
        let _ = refresh_generated(course, assignment_id);
    }
    Ok(done)
}

fn edit_rubric_in(
    db: &Connection,
    assignment_id: &str,
    question_id: &str,
    change: &RubricChange,
    actor: Option<&str>,
) -> Result<RubricEditResult, AssignmentError> {
    let text = stored_source(db, assignment_id)?.ok_or(AssignmentError::NotFound)?;
    let document = parse_qa_markdown(&text)?;
    let version = change.version.as_deref().filter(|v| !v.is_empty());
    let question = find_qa_question(&document, question_id, version)
        .map_err(|e| AssignmentError::Invalid(e.to_string()))?;
    if question.has_subquestions() {
        return Err(AssignmentError::Invalid(format!(
            "Question {question_id} is graded by its parts; edit the rubric of a part instead."
        )));
    }
    if question.rubric() != change.expected_rubric.as_slice() {
        return Err(AssignmentError::Conflict(
            "This rubric was changed somewhere else since you opened it. Close this and open it \
             again to see the current rubric."
                .into(),
        ));
    }
    if let Some(expected) = &change.expected_answers {
        let fields = answer_fields(&text)?;
        let field: &AnswerField = fields
            .iter()
            .find(|f| f.key == question_id && (f.version.as_str()) == version.unwrap_or(""))
            .ok_or_else(|| {
                AssignmentError::Invalid(format!("question not found in QA file: {question_id}"))
            })?;
        let cleaned = clean_answers(field, expected).map_err(AssignmentError::Invalid)?;
        if field.answers != cleaned {
            return Err(AssignmentError::Conflict(
                "These answers were changed somewhere else since you opened them. Close this and \
                 open it again to see the current answers."
                    .into(),
            ));
        }
    }
    if change.rubric == question.rubric() {
        return Ok(RubricEditResult::default());
    }
    let edit = QuestionEdit {
        source_line: question.source_line().map_or(-1, |line| line as i64),
        prompt: question.prompt().to_string(),
        points: question.points(),
        answers: question.answers().to_vec(),
        rubric: change.rubric.clone(),
        version: version.map(str::to_string),
        ..QuestionEdit::default()
    };
    let edited = edit_qa_markdown(&text, &[edit], None)?;
    // Parsing is the validation: a rubric the answer-key format does not
    // allow is refused here, before anything is saved.
    let document = parse_qa_markdown(&edited)?;
    let place = Some((version, question_id));
    let done = carry_to_key(
        db,
        assignment_id,
        &document,
        place,
        UnusableGrade::Refuse,
        actor,
    )?;
    write_key(db, assignment_id, &edited, &document)?;
    Ok(RubricEditResult {
        changed: true,
        regraded: done.regraded,
        problems: Vec::new(),
    })
}

/// Why an assignment's versions cannot change now.
fn require_unlocked(course: &Course, assignment_id: &str) -> Result<(), AssignmentError> {
    match outline_lock(course, assignment_id)? {
        Some(lock) => Err(AssignmentError::Conflict(lock.reason)),
        None => Ok(()),
    }
}

/// Save a key whose versions changed, keeping each outline with its version
/// and making those of the PDFs GraderCraft prints again.
fn change_versions(
    course: &Course,
    assignment_id: &str,
    document: &QaDocument,
    expected: &str,
    renamed: &[(&str, &str)],
    removed: Option<&str>,
) -> Result<(), AssignmentError> {
    let source = &render_qa_markdown(document);
    let printed = print_key(course, Some(assignment_id), document)?;
    // As in `replace_key`: no scan may arrive between this check and the write.
    let _guard = crate::scans::coordinate();
    let scanned = crate::assignments::scanned(course, assignment_id)?;
    course.write(|db| {
        let Some(stored) = stored_source(db, assignment_id).map_err(into_course)? else {
            return Ok(Err(AssignmentError::NotFound));
        };
        if stored != expected {
            return Ok(Err(AssignmentError::Conflict(
                "This assignment changed. Reopen it before saving.".into(),
            )));
        }
        if has_submissions(db, assignment_id).map_err(into_course)? {
            return Ok(Err(AssignmentError::Conflict(
                "Assignments with submissions cannot change their versions.".into(),
            )));
        }
        db.execute(
            "UPDATE assignments SET source=?1 WHERE id=?2",
            [source, assignment_id],
        )?;
        if let Some(version) = removed {
            for table in ["outlines", "area_checks"] {
                db.execute(
                    &format!("DELETE FROM {table} WHERE assignment_id=?1 AND version=?2"),
                    [assignment_id, version],
                )?;
            }
        }
        for (before, after) in renamed {
            for table in ["outlines", "area_checks"] {
                db.execute(
                    &format!("UPDATE {table} SET version=?1 WHERE assignment_id=?2 AND version=?3"),
                    [after, assignment_id, before],
                )?;
            }
        }
        // Scanned papers were printed already: their outline has to stay.
        if !scanned {
            store_printed(db, assignment_id, &printed)?;
        }
        record_event(db, assignment_id, "assignment")?;
        Ok(Ok(()))
    })?
}

/// `POST .../versions`: add a version, empty or a copy of another.
pub fn create_version(
    course: &Course,
    assignment_id: &str,
    label: &str,
    copy_from: Option<&str>,
) -> Result<AssignmentOutline, AssignmentError> {
    let source = crate::assignments::source(course, assignment_id)?;
    require_unlocked(course, assignment_id)?;
    let document = parse_qa_markdown(&source)?;
    let updated = add_version(&document, label, copy_from).map_err(AssignmentError::Invalid)?;
    let renamed: Vec<(&str, &str)> = if document.version_questions.is_empty() {
        vec![("", updated.versions[0].as_str())]
    } else {
        Vec::new()
    };
    change_versions(course, assignment_id, &updated, &source, &renamed, None)?;
    let last = updated.versions.last().cloned();
    assignment_outline(course, assignment_id, last.as_deref())
}

/// `DELETE .../versions/{version}`: remove a version and its outline.
pub fn delete_version(
    course: &Course,
    assignment_id: &str,
    version: &str,
) -> Result<AssignmentOutline, AssignmentError> {
    let source = crate::assignments::source(course, assignment_id)?;
    require_unlocked(course, assignment_id)?;
    let document = parse_qa_markdown(&source)?;
    let updated = remove_version(&document, version).map_err(AssignmentError::Invalid)?;
    change_versions(course, assignment_id, &updated, &source, &[], Some(version))?;
    assignment_outline(course, assignment_id, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assignments;

    const KEY: &str =
        "---\ntitle: Quiz 1\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n";

    fn course_with_quiz() -> (tempfile::TempDir, Course, String) {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
        let made = assignments::create(&course, KEY).unwrap();
        (dir, course, made.id)
    }

    fn add_paper(course: &Course, id: &str) {
        course
            .write(|db| {
                db.execute(
                    "INSERT INTO submissions (assignment_id, id, original, version, source_key) \
                     VALUES (?1, 1, '{}', NULL, 'scan-1')",
                    [id],
                )?;
                Ok(())
            })
            .unwrap();
    }

    fn rubric(labels: &[(&str, f64)]) -> Vec<QaRubricItem> {
        labels
            .iter()
            .map(|(label, delta)| QaRubricItem {
                label: (*label).to_string(),
                points_delta: Some(*delta),
                ..QaRubricItem::default()
            })
            .collect()
    }

    #[test]
    fn a_key_is_replaced_from_the_key_it_started_from() {
        let (_dir, course, id) = course_with_quiz();
        let changed = KEY.replace("Quiz 1", "Quiz 2");
        assert_eq!(
            replace_key(&course, &id, &changed, KEY, None).unwrap(),
            AnswerKeyReplaced::default()
        );
        assert_eq!(assignments::source(&course, &id).unwrap(), changed);
        assert_eq!(course.assignments().unwrap()[0].title, "Quiz 2");
        assert!(matches!(
            replace_key(&course, &id, KEY, KEY, None),
            Err(AssignmentError::Conflict(m)) if m.starts_with("The answer key changed")
        ));
        assert!(matches!(
            replace_key(&course, "nope", KEY, KEY, None),
            Err(AssignmentError::NotFound)
        ));
        assert!(matches!(
            replace_key(&course, &id, "just words", &changed, None),
            Err(AssignmentError::Parse(_))
        ));
    }

    /// A scan uploaded for the assignment, not processed.
    fn add_scan(course: &Course, id: &str) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/Course Assignment Scan/Entire Course Submission Scan.pdf");
        let pdf = crate::pdf::split_range(&std::fs::read(path).unwrap(), 0..1).unwrap();
        let mut upload = crate::scans::ScanUpload::new(course).unwrap();
        upload.write(&pdf).unwrap();
        crate::scans::accept(course, id, upload, "scan.pdf").unwrap();
    }

    #[test]
    fn a_key_with_scans_keeps_its_questions_and_layout() {
        // Scans count as started work: the paper is printed.
        let (_dir, course, id) = course_with_quiz();
        add_scan(&course, &id);
        let reworded = KEY.replace("What is", "What's");
        replace_key(&course, &id, &reworded, KEY, None).unwrap();
        let more = format!("{reworded}\n- (1 point) And 2 + 2?\n");
        assert!(matches!(
            replace_key(&course, &id, &more, &reworded, None),
            Err(AssignmentError::Conflict(m)) if m.contains("different questions")
        ));
        assert_eq!(assignments::source(&course, &id).unwrap(), reworded);
    }

    #[test]
    fn a_rubric_and_versions_still_change_with_scans_but_no_papers() {
        // Only scans being processed and submissions stop these.
        let (_dir, course, id) = course_with_quiz();
        add_scan(&course, &id);
        let change = RubricChange {
            version: None,
            rubric: rubric(&[
                ("Correct", 0.0),
                ("Partially Correct", -1.0),
                ("Incorrect", -2.0),
            ]),
            expected_rubric: Vec::new(),
            expected_answers: None,
        };
        assert!(
            edit_rubric(&course, &id, "q1", &change, None)
                .unwrap()
                .changed
        );
        create_version(&course, &id, "B", None).unwrap();
        delete_version(&course, &id, "B").unwrap();
    }

    #[test]
    fn a_rubric_is_written_into_the_key_and_nothing_else_moves() {
        let (_dir, course, id) = course_with_quiz();
        let change = RubricChange {
            version: None,
            rubric: rubric(&[
                ("Correct", 0.0),
                ("Partially Correct", -1.0),
                ("Incorrect", -2.0),
            ]),
            expected_rubric: Vec::new(),
            expected_answers: None,
        };
        let result = edit_rubric(&course, &id, "q1", &change, None).unwrap();
        assert!(result.changed);
        let saved = assignments::source(&course, &id).unwrap();
        let document = parse_qa_markdown(&saved).unwrap();
        assert_eq!(document.questions[0].rubric.len(), 3);
        assert_eq!(document.questions[0].answers, ["2"]);
        // Saving the same rubric again changes nothing.
        let again = RubricChange {
            expected_rubric: change.rubric.clone(),
            ..change.clone()
        };
        assert_eq!(
            edit_rubric(&course, &id, "q1", &again, None).unwrap(),
            RubricEditResult::default()
        );
        assert_eq!(assignments::source(&course, &id).unwrap(), saved);
        // An editor that opened an older rubric is refused.
        assert!(matches!(
            edit_rubric(&course, &id, "q1", &change, None),
            Err(AssignmentError::Conflict(m)) if m.contains("changed somewhere else")
        ));
        assert!(matches!(
            edit_rubric(&course, &id, "q7", &change, None),
            Err(AssignmentError::Invalid(_))
        ));
    }

    #[test]
    fn accepted_answers_are_checked_against_what_the_editor_opened() {
        let (_dir, course, id) = course_with_quiz();
        let change = |expected: &[&str]| RubricChange {
            version: None,
            rubric: Vec::new(),
            expected_rubric: Vec::new(),
            expected_answers: Some(expected.iter().map(|a| (*a).to_string()).collect()),
        };
        assert!(edit_rubric(&course, &id, "q1", &change(&["2"]), None).is_ok());
        assert!(matches!(
            edit_rubric(&course, &id, "q1", &change(&["3"]), None),
            Err(AssignmentError::Conflict(m)) if m.contains("answers were changed")
        ));
    }

    #[test]
    fn versions_are_added_and_removed_with_their_outlines() {
        let (_dir, course, id) = course_with_quiz();
        // The teacher's own outline of the unversioned key follows it to version A.
        course
            .write(|db| {
                db.execute(
                    "INSERT OR REPLACE INTO outlines (assignment_id, version, template, regions) VALUES (?1, '', 't.pdf', \
                     '{\"source\": {\"filename\": \"t.pdf\", \"sha256\": \"ab\", \"pages\": 2}, \
                     \"fields\": {\"name\": {\"page\": 1, \"bbox\": [0.1, 0.1, 0.5, 0.1]}}, \
                     \"questions\": [{\"id\": \"q1\", \"number\": 1, \"page\": 1, \
                     \"bbox\": [0.1, 0.3, 0.8, 0.2], \"continuations\": [{\"page\": 2, \"bbox\": [0, 0, 1, 0.5]}]}]}')",
                    [&id],
                )?;
                Ok(())
            })
            .unwrap();
        let outline = create_version(&course, &id, "B", Some("A")).unwrap();
        assert_eq!(outline.version, "B");
        assert_eq!(outline.versions, ["A", "B"]);
        // Version B has a PDF of its own at once, printed from its questions.
        assert_eq!(outline.versions_with_template, ["A", "B"]);
        assert_eq!(outline.versions_with_regions, ["A", "B"]);
        assert_eq!(outline.versions_with_own_pdf, ["A"]);
        assert_eq!(outline.template.unwrap().filename, "template-B.pdf");
        assert_eq!(outline.outline.questions.len(), 1);
        let first = assignment_outline(&course, &id, Some("A")).unwrap();
        assert_eq!(first.template.unwrap().page_count, 2);
        assert_eq!(first.outline.questions[0].boxes.len(), 2);
        assert!(first.outline.name_box.is_some());
        assert!(first.can_find_areas);
        assert!(matches!(
            assignment_outline(&course, &id, Some("Z")),
            Err(AssignmentError::Invalid(m)) if m == "Choose an available assignment version."
        ));

        let outline = delete_version(&course, &id, "A").unwrap();
        assert_eq!(outline.versions, ["B"]);
        assert_eq!(outline.versions_with_template, ["B"]);
        assert!(outline.versions_with_own_pdf.is_empty());
        assert!(matches!(
            delete_version(&course, &id, "B"),
            Err(AssignmentError::Invalid(m)) if m == "An assignment needs at least one version."
        ));
    }

    #[test]
    fn papers_fix_the_versions() {
        let (_dir, course, id) = course_with_quiz();
        add_paper(&course, &id);
        assert!(matches!(
            create_version(&course, &id, "B", None),
            Err(AssignmentError::Conflict(m)) if m.contains("submissions")
        ));
        assert!(matches!(
            create_version(&course, "nope", "B", None),
            Err(AssignmentError::NotFound)
        ));
    }
}

/// Changing the key of an assignment whose papers are graded.
#[cfg(test)]
mod graded_tests {
    use super::*;
    use crate::assignments;
    use crate::submissions::{
        Answer, GradeEdit, MARKED_CHOICE, ScoreMode, SubmissionDocument, SubmissionQuestion,
        answer, publish, save_grade, score_by_key,
    };
    use std::collections::HashMap;

    /// q1 is a choice the key can score, q2 has a rubric, q3 has none.
    const KEY: &str = "---\ntitle: Quiz\n---\n\n- (2 points) Pick one\n  - **Choices**\n    - A) Red\n    - B) Blue\n  - **Correct**\n    - B\n\n- (6 points) Sketch it\n  - **Space**\n    - 6 lines\n  - **Rubric**\n    - Correct (+6)\n    - Partially Correct (+4)\n    - Incorrect (+0)\n\n- (3 points) Explain\n";

    struct Graded {
        _dir: tempfile::TempDir,
        course: Course,
        id: String,
        paper: i64,
    }

    impl Graded {
        /// A course with one paper, whose first answer is the circled "B".
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
            let id = assignments::create(&course, KEY).unwrap().id;
            let read = SubmissionDocument {
                questions: vec![SubmissionQuestion {
                    question_id: "q1".into(),
                    response_text: "B".into(),
                    response_source: Some(MARKED_CHOICE.into()),
                    ..SubmissionQuestion::default()
                }],
                ..SubmissionDocument::default()
            };
            let paper = publish(&course, &id, read, &HashMap::new(), "scan-1").unwrap();
            Self {
                _dir: dir,
                course,
                id,
                paper,
            }
        }

        fn answer(&self, question: &str) -> Answer {
            answer(&self.course, &self.id, self.paper, question).unwrap()
        }

        /// Grade by rubric items, or with a typed score when `typed` is given.
        fn grade(&self, question: &str, labels: &[&str], typed: Option<f64>) -> Answer {
            let before = self.answer(question);
            let edit = GradeEdit {
                request_id: uuid::Uuid::new_v4(),
                expected_context_revision: before.context_revision,
                expected_revision: before.revision,
                rubric_labels: labels.iter().map(|l| (*l).to_string()).collect(),
                analysis: String::new(),
                score_mode: if typed.is_some() {
                    ScoreMode::Manual
                } else {
                    ScoreMode::Rubric
                },
                points_awarded: typed,
                confirm_assigned: false,
            };
            save_grade(&self.course, &self.id, self.paper, question, &edit, None)
                .unwrap()
                .answer
        }

        fn source(&self) -> String {
            assignments::source(&self.course, &self.id).unwrap()
        }

        /// Save the stored key with `from` replaced by `to`.
        fn change(&self, from: &str, to: &str) -> Result<AnswerKeyReplaced, AssignmentError> {
            let source = self.source();
            assert!(source.contains(from), "{source}");
            let changed = source.replace(from, to);
            replace_key(&self.course, &self.id, &changed, &source, Some("ta"))
        }

        fn rubric(&self) -> Vec<QaRubricItem> {
            parse_qa_markdown(&self.source()).unwrap().questions[1]
                .rubric
                .clone()
        }

        /// Save the second question's rubric as `change` leaves it.
        fn edit_rubric(
            &self,
            change: impl FnOnce(&mut Vec<QaRubricItem>),
        ) -> Result<RubricEditResult, AssignmentError> {
            let expected_rubric = self.rubric();
            let mut rubric = expected_rubric.clone();
            change(&mut rubric);
            let change = RubricChange {
                version: None,
                rubric,
                expected_rubric,
                expected_answers: None,
            };
            edit_rubric(&self.course, &self.id, "q2", &change, None)
        }

        /// Who changed grades, oldest first.
        fn actors(&self) -> Vec<String> {
            self.course
                .read(|db| {
                    let mut rows = db.prepare("SELECT actor FROM history ORDER BY id")?;
                    let found = rows.query_map([], |row| row.get(0))?;
                    Ok(found.collect::<Result<_, _>>()?)
                })
                .unwrap()
        }

        /// How often the paper's feedback PDF was asked for.
        fn feedback_asked(&self) -> i64 {
            self.course
                .read(|db| {
                    Ok(db.query_row(
                        "SELECT coalesce(sum(generation), 0) FROM feedback_jobs",
                        [],
                        |row| row.get(0),
                    )?)
                })
                .unwrap()
        }
    }

    #[test]
    fn a_rubric_grade_is_scored_again_when_the_points_change() {
        let graded = Graded::new();
        graded.grade("q2", &["Correct"], None);
        let asked = graded.feedback_asked();
        let before = graded.answer("q2");
        // Both the question's points and the rubric item go from 6 to 8.
        let source = graded.source();
        let eight = source
            .replace("(6 points)", "(8 points)")
            .replace("(+6)", "(+8)");
        let done = replace_key(&graded.course, &graded.id, &eight, &source, Some("ta")).unwrap();
        assert_eq!((done.refreshed, done.regraded), (1, 1));
        let after = graded.answer("q2");
        assert_eq!(after.points_awarded, Some(8.0));
        assert_eq!(after.question.possible_points, 8.0);
        assert!(!after.key_changed);
        assert_ne!(after.revision, before.revision);
        assert_ne!(after.context_revision, before.context_revision);
        assert_eq!(graded.actors(), ["teacher", "ta"]);
        assert_eq!(graded.feedback_asked(), asked + 1);

        // Undo is saving the earlier key again.
        replace_key(&graded.course, &graded.id, &source, &eight, None).unwrap();
        assert_eq!(graded.answer("q2").points_awarded, Some(6.0));
    }

    /// Grades keep their items through every way the editor can arrange them:
    /// into groups, under another group name, and out again.
    #[test]
    fn a_grade_follows_its_criteria_into_and_out_of_groups() {
        let graded = Graded::new();
        let criterion = |label: &str, points: f64| QaRubricItem {
            label: label.into(),
            points_delta: Some(points),
            ..QaRubricItem::default()
        };
        let group = |label: &str, pick_one: bool, subitems: Vec<QaRubricItem>| QaRubricItem {
            label: label.into(),
            group: true,
            pick_one,
            subitems,
            ..QaRubricItem::default()
        };
        let save = |criteria: Vec<QaRubricItem>| {
            graded.edit_rubric(|rubric| {
                rubric[1].points_delta = None;
                rubric[1].subitems = criteria;
            })
        };
        let flat = || vec![criterion("Semicolon", 1.0), criterion("Loop", 2.0)];
        save(flat()).unwrap();
        let chosen = ["Partially Correct - Semicolon", "Partially Correct - Loop"];
        graded.grade("q2", &chosen, None);
        let labels = || {
            let answer = graded.answer("q2");
            assert_eq!(answer.points_awarded, Some(3.0));
            answer.rubric_labels
        };

        save(vec![
            group("Syntax", false, vec![criterion("Semicolon", 1.0)]),
            group("Logic", false, vec![criterion("Loop", 2.0)]),
        ])
        .unwrap();
        assert_eq!(
            labels(),
            [
                "Partially Correct - Syntax - Semicolon",
                "Partially Correct - Logic - Loop"
            ]
        );
        // In one group to pick one from, the grade would break the rule: the
        // change is refused and nothing is touched.
        let error = save(vec![group("Work", true, flat())]).unwrap_err();
        assert!(error.to_string().contains("Choose only one"), "{error}");
        assert_eq!(labels().len(), 2);
        save(flat()).unwrap();
        assert_eq!(labels(), chosen);
    }

    #[test]
    fn a_typed_score_stays_and_is_marked_until_it_is_saved_again() {
        let graded = Graded::new();
        graded.grade("q3", &[], Some(2.5));
        let asked = graded.feedback_asked();
        let done = graded.change("(3 points)", "(5 points)").unwrap();
        assert_eq!((done.refreshed, done.regraded), (1, 0));
        let after = graded.answer("q3");
        assert_eq!((after.points_awarded, after.key_changed), (Some(2.5), true));
        // The PDF says "2.5 / 5" now, so it is made again.
        assert_eq!(graded.feedback_asked(), asked + 1);
        assert!(!graded.grade("q3", &[], Some(4.0)).key_changed);
    }

    #[test]
    fn a_choice_the_key_scored_is_scored_by_the_new_key() {
        let graded = Graded::new();
        score_by_key(&graded.course, &graded.id, graded.paper).unwrap();
        assert_eq!(graded.answer("q1").points_awarded, Some(2.0));
        let (b, a) = ("**Correct**\n    - B", "**Correct**\n    - A");
        assert_eq!(graded.change(b, a).unwrap().regraded, 1);
        assert_eq!(graded.answer("q1").points_awarded, Some(0.0));
        // Still the key's grade, so changing it back scores it again.
        assert_eq!(graded.change(a, b).unwrap().regraded, 1);
        assert_eq!(graded.answer("q1").points_awarded, Some(2.0));
        assert!(graded.actors().iter().all(|by| by == "automated-grading"));

        // A person's grade is theirs: a new key leaves it.
        graded.grade("q1", &["Incorrect"], None);
        assert_eq!(graded.change(b, a).unwrap().regraded, 0);
        assert_eq!(graded.answer("q1").rubric_labels, ["Incorrect"]);
    }

    #[test]
    fn text_that_no_longer_matches_the_key_is_ungraded_again() {
        let key = "---\ntitle: Quiz\n---\n\n- (2 points) Why?\n  - **Correct**\n    - rain\n";
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
        let id = assignments::create(&course, key).unwrap().id;
        let read = SubmissionDocument {
            questions: vec![SubmissionQuestion {
                question_id: "q1".into(),
                response_text: "Rain".into(),
                ..SubmissionQuestion::default()
            }],
            ..SubmissionDocument::default()
        };
        let paper = publish(&course, &id, read, &HashMap::new(), "scan-1").unwrap();
        let points = || answer(&course, &id, paper, "q1").unwrap().points_awarded;
        assert_eq!(score_by_key(&course, &id, paper).unwrap(), 1);
        assert_eq!(points(), Some(2.0));
        let source = assignments::source(&course, &id).unwrap();
        let other = source.replace("- rain", "- snow");
        replace_key(&course, &id, &other, &source, None).unwrap();
        assert_eq!(points(), None);
        // Undo is saving the earlier key again, which scores it again.
        replace_key(&course, &id, &source, &other, None).unwrap();
        assert_eq!(points(), Some(2.0));
    }

    #[test]
    fn a_reworded_rubric_item_is_followed_by_the_grades_that_use_it() {
        let graded = Graded::new();
        let part = |label: &str, points| QaRubricItem {
            label: label.into(),
            points_delta: Some(points),
            ..QaRubricItem::default()
        };
        // Split the partial credit in two, as a teacher grading by checklist.
        graded
            .edit_rubric(|rubric| {
                rubric[1].points_delta = None;
                rubric[1].subitems = vec![part("Vertex", 4.0), part("Intercepts", 2.0)];
            })
            .unwrap();
        graded.grade("q2", &["Partially Correct - Vertex"], None);
        let result = graded
            .edit_rubric(|rubric| {
                rubric[1].subitems[0] = part("Vertex only", 5.0);
                rubric[1].subitems[1].points_delta = Some(1.0);
            })
            .unwrap();
        assert_eq!((result.changed, result.regraded), (true, 1));
        let after = graded.answer("q2");
        assert_eq!(after.rubric_labels, ["Partially Correct - Vertex only"]);
        assert_eq!(after.points_awarded, Some(5.0));

        // An item a grade uses cannot go; one nobody used can.
        let refused = graded
            .edit_rubric(|rubric| {
                rubric[1].subitems = vec![part("Intercepts", 6.0)];
            })
            .unwrap_err();
        let message = refused.to_string();
        assert!(matches!(refused, AssignmentError::Invalid(_)), "{message}");
        assert!(
            message.starts_with("1 saved grade uses") && message.contains("Vertex only"),
            "{message}"
        );
        assert_eq!(graded.answer("q2"), after);
        graded
            .edit_rubric(|rubric| {
                rubric[1].subitems = vec![part("Vertex only", 6.0)];
            })
            .unwrap();
        assert_eq!(graded.answer("q2").points_awarded, Some(6.0));
    }

    #[test]
    fn a_refused_key_changes_nothing() {
        let graded = Graded::new();
        graded.grade("q2", &["Partially Correct"], None);
        let before = (graded.source(), graded.answer("q2"));
        for (from, to, message) in [
            ("- (3 points) Explain\n", "", "different questions"),
            ("6 lines", "9 lines", "answer space and page breaks"),
        ] {
            assert!(matches!(
                graded.change(from, to),
                Err(AssignmentError::Conflict(m)) if m.contains(message)
            ));
        }
        // Two questions that swap their wording would leave their grades behind.
        let source = graded.source();
        let swapped = source
            .replace("Sketch it", "@")
            .replace("Explain", "Sketch it")
            .replace('@', "Explain");
        assert!(matches!(
            replace_key(&graded.course, &graded.id, &swapped, &source, None),
            Err(AssignmentError::Conflict(m)) if m.starts_with("Question 2, Question 3 moved")
        ));
        assert_eq!((graded.source(), graded.answer("q2")), before);
    }

    #[test]
    fn a_paper_of_an_unknown_version_follows_the_first_version() {
        let graded = Graded::new();
        graded.grade("q3", &["Correct"], None);
        // The key gets versions behind the paper, which then has none of its own.
        let document = parse_qa_markdown(KEY).unwrap();
        let two = add_version(&document, "B", Some("A")).unwrap();
        let two = render_qa_markdown(&two);
        graded
            .course
            .write(|db| {
                db.execute("UPDATE assignments SET source=?1", [&two])?;
                Ok(())
            })
            .unwrap();
        let first_only = two.replacen("(3 points)", "(5 points)", 1);
        replace_key(&graded.course, &graded.id, &first_only, &two, None).unwrap();
        assert_eq!(graded.answer("q3").points_awarded, Some(5.0));
    }

    #[test]
    fn a_paper_put_back_after_a_key_change_takes_the_new_key() {
        use crate::scans::removal;
        let graded = Graded::new();
        graded.grade("q2", &["Partially Correct"], None);
        graded.grade("q3", &["Correct"], None);
        removal::remove(&graded.course, &graded.id, graded.paper, None).unwrap();
        // No paper uses the item now, so it may be split into two new ones.
        let source = graded.source();
        let changed = source.replace("(3 points)", "(5 points)").replace(
            "Partially Correct (+4)",
            "Partially Correct\n      - Vertex (+4)\n      - Intercepts (+2)",
        );
        replace_key(&graded.course, &graded.id, &changed, &source, None).unwrap();
        removal::restore(&graded.course, &graded.id, graded.paper, None).unwrap();

        assert_eq!(graded.answer("q3").points_awarded, Some(5.0));
        // Its rubric item is gone: ungraded, for a person to grade again.
        let cleared = graded.answer("q2");
        assert!(cleared.rubric_labels.is_empty());
        assert_eq!(cleared.points_awarded, None);
        assert_eq!(cleared.question.rubric.len(), 4);
    }

    /// What makes B the correct choice of q1.
    const CORRECT_B: &str = "  - **Correct**\n    - B\n";

    impl Graded {
        /// As `new`, but q1 has no correct choice yet and three students
        /// circled B, circled A, and wrote "B" that was read poorly.
        fn open() -> (Self, i64, i64) {
            let mut graded = Self::new();
            let open = KEY.replace(CORRECT_B, "");
            // A new assignment, so that its papers come in with the open key.
            graded.id = assignments::create(&graded.course, &open).unwrap().id;
            let publish_one = |text: &str, source: &str, sure: f64, name: &str| {
                let read = SubmissionDocument {
                    questions: vec![SubmissionQuestion {
                        question_id: "q1".into(),
                        response_text: text.into(),
                        response_source: Some(source.into()),
                        response_confidence: Some(sure),
                        ..SubmissionQuestion::default()
                    }],
                    ..SubmissionDocument::default()
                };
                publish(&graded.course, &graded.id, read, &HashMap::new(), name).unwrap()
            };
            let right = publish_one("B", MARKED_CHOICE, 90.0, "one");
            let wrong = publish_one("A", MARKED_CHOICE, 90.0, "two");
            let poor = publish_one("B", crate::submissions::READ_BY_AI, 5.0, "three");
            graded.paper = right;
            (graded, wrong, poor)
        }

        fn points(&self, paper: i64) -> Option<f64> {
            answer(&self.course, &self.id, paper, "q1")
                .unwrap()
                .points_awarded
        }

        /// Try to grade q1 of `paper` as `actor`.
        fn grade_as(&self, paper: i64, labels: &[&str], actor: Option<&str>) -> Result<(), String> {
            let before = answer(&self.course, &self.id, paper, "q1").unwrap();
            let edit = GradeEdit {
                request_id: uuid::Uuid::new_v4(),
                expected_context_revision: before.context_revision,
                expected_revision: before.revision,
                rubric_labels: labels.iter().map(|l| (*l).to_string()).collect(),
                analysis: String::new(),
                score_mode: ScoreMode::Rubric,
                points_awarded: None,
                confirm_assigned: false,
            };
            save_grade(&self.course, &self.id, paper, "q1", &edit, actor)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
    }

    #[test]
    fn a_question_without_a_correct_choice_is_scored_only_by_a_person() {
        let (graded, wrong, poor) = Graded::open();
        for paper in [graded.paper, wrong, poor] {
            assert_eq!(score_by_key(&graded.course, &graded.id, paper).unwrap(), 0);
            assert_eq!(graded.points(paper), None);
        }
        // Not by the key, an AI or an assistant, whatever they think.
        for actor in ["automated-grading", "automated-grading:llm", "agent:copy"] {
            for label in ["Correct", "Incorrect"] {
                let refused = graded.grade_as(wrong, &[label], Some(actor)).unwrap_err();
                assert!(refused.contains("no correct choice yet"), "{refused}");
            }
        }
        assert_eq!(graded.points(wrong), None);
        graded.grade_as(wrong, &["Incorrect"], None).unwrap();
        assert_eq!(graded.points(wrong), Some(0.0));
    }

    #[test]
    fn the_answer_chosen_later_scores_the_papers_already_read() {
        let (graded, wrong, poor) = Graded::open();
        let choices = "    - B) Blue\n";
        let done = graded
            .change(choices, &format!("{choices}{CORRECT_B}"))
            .unwrap();
        assert_eq!((done.refreshed, done.regraded), (3, 2));
        assert_eq!(graded.points(graded.paper), Some(2.0));
        assert_eq!(graded.points(wrong), Some(0.0));
        // Read too poorly to give points for, as on a new paper.
        assert_eq!(graded.points(poor), None);
        assert!(graded.actors().iter().all(|by| by == "automated-grading"));

        // Another answer scores them again, as any changed key does.
        graded
            .change("**Correct**\n    - B", "**Correct**\n    - A")
            .unwrap();
        assert_eq!(graded.points(graded.paper), Some(0.0));
        assert_eq!(graded.points(wrong), Some(2.0));

        // Taken away again, nobody is left marked wrong or right by it.
        graded.change("  - **Correct**\n    - A\n", "").unwrap();
        for paper in [graded.paper, wrong, poor] {
            let now = answer(&graded.course, &graded.id, paper, "q1").unwrap();
            assert_eq!((now.points_awarded, now.rubric_labels.len()), (None, 0));
        }
        // And back, they are scored once more.
        graded
            .change(choices, &format!("{choices}{CORRECT_B}"))
            .unwrap();
        assert_eq!(graded.points(graded.paper), Some(2.0));
        assert_eq!(graded.points(wrong), Some(0.0));
    }

    #[test]
    fn choosing_the_answer_later_leaves_what_a_person_decided() {
        let (graded, wrong, _) = Graded::open();
        // One grade given, and one given and taken back.
        graded.grade_as(graded.paper, &["Incorrect"], None).unwrap();
        graded.grade_as(wrong, &["Correct"], None).unwrap();
        graded.grade_as(wrong, &[], None).unwrap();
        let choices = "    - B) Blue\n";
        let done = graded
            .change(choices, &format!("{choices}{CORRECT_B}"))
            .unwrap();
        assert_eq!(done.regraded, 0);
        assert_eq!(graded.points(graded.paper), Some(0.0));
        assert_eq!(graded.points(wrong), None);
    }

    #[test]
    fn a_circled_choice_is_not_left_scored_when_several_become_correct() {
        let graded = Graded::new();
        score_by_key(&graded.course, &graded.id, graded.paper).unwrap();
        assert_eq!(graded.points(graded.paper), Some(2.0));
        // One mark is not the whole answer any more, so a person looks.
        graded
            .change(CORRECT_B, "  - **Correct**\n    - A\n    - B\n")
            .unwrap();
        assert_eq!(graded.points(graded.paper), None);
        // Marked select all with that one choice correct, it is right again.
        graded
            .change(
                "  - **Correct**\n    - A\n    - B\n",
                "  - **Type**\n    - select all\n  - **Correct**\n    - B\n",
            )
            .unwrap();
        assert_eq!(graded.points(graded.paper), Some(2.0));
    }
}
