//! A course's assignments: checking an answer key, and creating, saving and
//! deleting assignments.

use crate::course::{Assignment, Course, CourseError};
use crate::qa::editing::{DocumentEdit, QuestionEdit, QuestionEdits, edit_qa_markdown};
use crate::qa::error::QaEditError;
use crate::qa::{
    QaDocument, QaErrorLocation, QaImage, QaLineNote, QaParseError, QaQuestion, parse_qa_markdown,
    qa_line_notes, quoted,
};
use crate::question_moves::{REOPEN, carried_regions, require_same_places};
use crate::template::{own_pdf_versions, print_key, refresh_generated, store_printed};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::collections::BTreeSet;

/// The title of an assignment whose answer key names none.
pub const UNTITLED: &str = "Untitled assignment";

/// An answer key as the editor shows it (the contract's `QAPreview`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QaPreview {
    pub document: QaDocument,
    /// Things that will not print as the teacher expects.
    pub warnings: Vec<String>,
    pub notes: Vec<QaLineNote>,
}

#[derive(Debug, thiserror::Error)]
pub enum AssignmentError {
    /// The answer key cannot be read; the location says where.
    #[error(transparent)]
    Parse(#[from] QaParseError),
    /// The answer key reads but cannot be used (422).
    #[error("{0}")]
    Invalid(String),
    #[error("Assignment not found.")]
    NotFound,
    /// The request clashes with what is stored (409).
    #[error("{0}")]
    Conflict(String),
    #[error(transparent)]
    Course(#[from] CourseError),
}

impl From<QaEditError> for AssignmentError {
    fn from(e: QaEditError) -> Self {
        match e {
            QaEditError::Parse(e) => Self::Parse(e),
            other => Self::Invalid(other.to_string()),
        }
    }
}

impl From<rusqlite::Error> for AssignmentError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Course(CourseError::Database(e))
    }
}

/// Every picture an answer key names: by its heading and instructions, and
/// with its questions, parts and answers, in all versions.
pub fn pictures(document: &QaDocument) -> Vec<&QaImage> {
    let lists: Vec<&Vec<QaQuestion>> = if document.version_questions.is_empty() {
        vec![&document.questions]
    } else {
        document.version_questions.values().collect()
    };
    let placed = document.instructions_image.as_ref();
    let printed_once = document
        .heading_image
        .iter()
        .chain(placed.map(|placed| &placed.image));
    let with_questions = lists.into_iter().flatten().flat_map(|question| {
        let parts = question
            .subquestions
            .iter()
            .flat_map(|part| part.images.iter().chain(&part.answer_images));
        question
            .images
            .iter()
            .chain(&question.answer_images)
            .chain(parts)
    });
    printed_once.chain(with_questions).collect()
}

/// What the editor says about a picture that will not print.
fn picture_warning(src: &str) -> String {
    format!("{src} isn't in this course yet. Remove it and add the picture again with Add image.")
}

/// The same about the formula sheet.
fn formula_sheet_warning(src: &str) -> String {
    format!("The formula sheet {src} isn't in this course yet. Remove it and add the PDF again.")
}

impl QaPreview {
    /// Warn about pictures that look like the course's own (`assets/…`) but
    /// are not there, as after pasting another course's key. Reading a key
    /// alone cannot tell, because it does not see the course.
    #[must_use]
    pub fn with_missing_pictures(mut self, course: &Course) -> Self {
        let missing: BTreeSet<&str> = pictures(&self.document)
            .into_iter()
            .map(|image| image.src.as_str())
            .filter(|src| src.starts_with("assets/"))
            .filter(|src| crate::styles::asset_path(course, src).is_err())
            .collect();
        let warnings: Vec<String> = missing.into_iter().map(picture_warning).collect();
        self.warnings.extend(warnings);
        let sheet = self.document.formula_sheet.as_deref();
        if let Some(src) = sheet.filter(|src| src.starts_with("assets/"))
            && crate::styles::asset_path(course, src).is_err()
        {
            self.warnings.push(formula_sheet_warning(src));
        }
        self
    }
}

/// Read an answer key for the editor: the document, a warning for each
/// picture outside the course's folder of pictures, and notes on lines the
/// reader joined or ignored. See also [`QaPreview::with_missing_pictures`].
pub fn parse_preview(content: &str) -> Result<QaPreview, QaParseError> {
    let document = parse_qa_markdown(content)?;
    let outside: BTreeSet<&str> = pictures(&document)
        .into_iter()
        .map(|image| image.src.as_str())
        .filter(|src| !src.starts_with("assets/"))
        .collect();
    let sheet = document.formula_sheet.as_deref();
    let warnings = outside
        .into_iter()
        .map(picture_warning)
        .chain(
            sheet
                .filter(|src| !src.starts_with("assets/"))
                .map(formula_sheet_warning),
        )
        .collect();
    let notes = qa_line_notes(content)?;
    Ok(QaPreview {
        document,
        warnings,
        notes,
    })
}

/// [`parse_preview`], refusing a key with nothing to grade: every version
/// needs at least one question.
pub fn preview_qa(content: &str) -> Result<QaPreview, AssignmentError> {
    let preview = parse_preview(content)?;
    match question_validation_error(&preview.document) {
        Some(message) => Err(AssignmentError::Invalid(message)),
        None => Ok(preview),
    }
}

/// Why an answer key cannot be graded although it reads: a version (or the
/// key) without questions. `None` when it can.
pub fn question_validation_error(document: &QaDocument) -> Option<String> {
    if document.version_questions.is_empty() {
        if document.questions.is_empty() {
            return Some("No grading questions found.".into());
        }
        return None;
    }
    for (version, questions) in document.version_questions.iter() {
        if questions.is_empty() {
            let suffix = if version.is_empty() {
                String::new()
            } else {
                format!(" in version {}", quoted(version))
            };
            return Some(format!("No grading questions found{suffix}."));
        }
    }
    None
}

/// What the question editor gets back for a change (`/drafts/edit`, the
/// contract's `VisualEditResult`): the edited answer key and either its
/// preview or why it cannot be used yet. An incomplete draft is not an
/// error; it comes back with `validation_error` set.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VisualEditResult {
    pub qa_markdown: String,
    pub preview: Option<QaPreview>,
    pub validation_error: Option<String>,
    pub validation_location: Option<QaErrorLocation>,
}

/// Apply the question editor's `edits` (and title, versions and order in
/// `metadata`) to `source`, then read the result back. Fails only when the
/// edits cannot be applied (`source` unreadable, an edit naming a line that
/// is not a question).
pub fn edit_draft(
    source: &str,
    edits: &[QuestionEdit],
    metadata: Option<&DocumentEdit>,
) -> Result<VisualEditResult, AssignmentError> {
    let qa_markdown = edit_qa_markdown(source, edits, metadata)?;
    Ok(match parse_preview(&qa_markdown) {
        Err(error) => {
            // Only a problem the reader could place carries a location.
            let location = (error.location != QaErrorLocation::default()).then_some(error.location);
            VisualEditResult {
                qa_markdown,
                preview: None,
                validation_error: Some(error.message),
                validation_location: location,
            }
        }
        Ok(preview) => VisualEditResult {
            validation_error: question_validation_error(&preview.document),
            qa_markdown,
            preview: Some(preview),
            validation_location: None,
        },
    })
}

pub fn title_of(document: &QaDocument) -> String {
    document
        .title
        .clone()
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| UNTITLED.to_string())
}

/// Note a change in the course's change feed.
pub fn record_event(db: &Connection, assignment_id: &str, kind: &str) -> Result<(), CourseError> {
    db.execute(
        "INSERT INTO events (assignment_id, submission_id, question_id, revision, kind) \
         VALUES (?1, 0, '', '', ?2)",
        [assignment_id, kind],
    )?;
    Ok(())
}

/// The answer key of an assignment, as stored.
pub fn source(course: &Course, assignment_id: &str) -> Result<String, AssignmentError> {
    course
        .read(|db| source_in(db, assignment_id))?
        .ok_or(AssignmentError::NotFound)
}

/// [`source`] inside a transaction that reads more; `None` when there is no
/// such assignment.
pub(crate) fn source_in(
    db: &Connection,
    assignment_id: &str,
) -> Result<Option<String>, CourseError> {
    Ok(db
        .query_row(
            "SELECT source FROM assignments WHERE id=?1",
            [assignment_id],
            |row| row.get(0),
        )
        .optional()?)
}

/// Add an assignment with the answer key `source` (check it with
/// [`preview_qa`] first), with the PDF and outline of every version.
pub fn create(course: &Course, source: &str) -> Result<Assignment, AssignmentError> {
    let document = parse_qa_markdown(source)?;
    let assignment = Assignment {
        id: uuid::Uuid::new_v4().to_string(),
        title: title_of(&document),
    };
    // Before the transaction, so that nobody waits for the PDFs to be made.
    let printed = print_key(course, None, &document)?;
    course.write(|db| {
        db.execute(
            "INSERT INTO assignments (id, title, source) VALUES (?1, ?2, ?3)",
            [&assignment.id, &assignment.title, source],
        )?;
        store_printed(db, &assignment.id, &printed)?;
        record_event(db, &assignment.id, "assignment")
    })?;
    Ok(assignment)
}

/// Why a plain save is refused when a scan or a paper arrived while it was made:
/// trying again saves it the way that carries the grades along.
pub const PAPERS_ARRIVED: &str =
    "Scans or submissions were added while this was being saved. Save again.";

/// Whether the assignment has scans, removed ones too. An assignment with
/// scans counts as started, as one with submissions does.
pub(crate) fn scanned(course: &Course, assignment_id: &str) -> Result<bool, AssignmentError> {
    crate::scans::has_batches(course, assignment_id).map_err(|e| match e {
        crate::scans::ScanError::Course(e) => AssignmentError::Course(e),
        other => AssignmentError::Course(CourseError::Corrupt(other.to_string())),
    })
}

/// Replace the answer key of an assignment that has no scans or submissions yet.
/// Once it has some, use `answer_key::replace_key`. `expected` is the key the
/// editor started from: if the stored one differs, someone else saved in
/// between and nothing is written.
///
/// The outline of a PDF GraderCraft makes is made again when the printed page
/// changed, in the same transaction as the key.
///
/// On a PDF the teacher uploaded, `edits` (what the question editor changed to
/// make `source`) lets questions be added, removed or reordered, their answer
/// boxes moving with them. Without `edits`, every question must keep its place.
pub fn update(
    course: &Course,
    assignment_id: &str,
    source: &str,
    expected: &str,
    edits: Option<&QuestionEdits>,
) -> Result<Assignment, AssignmentError> {
    let document = parse_qa_markdown(source)?;
    let assignment = Assignment {
        id: assignment_id.to_string(),
        title: title_of(&document),
    };
    let printed = print_key(course, Some(assignment_id), &document)?;
    // Held until the key is stored, so no scan is accepted in between and split
    // by the pages of the old outline.
    let _guard = crate::scans::coordinate();
    let scanned = scanned(course, assignment_id)?;
    // Any refusal undoes the whole save, so the key and the boxes always match.
    course.write_or_undo(|db| {
        let stored: String = db
            .query_row(
                "SELECT source FROM assignments WHERE id=?1",
                [assignment_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(AssignmentError::NotFound)?;
        if stored != expected {
            return Err(AssignmentError::Conflict(REOPEN.into()));
        }
        if scanned || exists(db, "submissions", assignment_id)? {
            return Err(AssignmentError::Conflict(PAPERS_ARRIVED.into()));
        }
        let own = own_pdf_versions(db, assignment_id)?;
        if !own.is_empty() {
            match edits {
                Some(edits) => move_boxes(db, assignment_id, &own, &stored, source, edits)?,
                None => {
                    let before = parse_qa_markdown(&stored)?;
                    // A key without questions yet (a blank PDF just uploaded)
                    // has no answer boxes that could be left behind, so a
                    // whole answer key may be imported into it. Not one with
                    // versions: the template would belong to none of them.
                    let first_questions = before.questions.is_empty()
                        && before.version_questions.is_empty()
                        && document.version_questions.is_empty();
                    if !first_questions {
                        require_same_places(&before, &document, &own)?;
                    }
                }
            }
        }
        db.execute(
            "UPDATE assignments SET title=?1, source=?2 WHERE id=?3",
            [&assignment.title, source, assignment_id],
        )?;
        store_printed(db, assignment_id, &printed)?;
        record_event(db, assignment_id, "assignment")?;
        Ok(())
    })?;
    Ok(assignment)
}

/// Store the answer boxes of `versions` under the names their questions have
/// once `edits` turned the key `stored` into `source`.
fn move_boxes(
    db: &Connection,
    assignment_id: &str,
    versions: &[String],
    stored: &str,
    source: &str,
    edits: &QuestionEdits,
) -> Result<(), AssignmentError> {
    let rows: Vec<(String, String)> = db
        .prepare("SELECT version, regions FROM outlines WHERE assignment_id=?1")?
        .query_map([assignment_id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let regions = rows
        .into_iter()
        .filter(|(version, _)| versions.contains(version))
        .map(|(version, regions)| {
            serde_json::from_str(&regions)
                .map(|regions| (version, regions))
                .map_err(|e| CourseError::Corrupt(format!("An outline could not be read: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    for (version, map) in carried_regions(stored, source, edits, &regions)? {
        db.execute(
            "UPDATE outlines SET regions=?1 WHERE assignment_id=?2 AND version=?3",
            [&map.to_string(), assignment_id, &version],
        )?;
    }
    Ok(())
}

fn exists(db: &Connection, table: &str, assignment_id: &str) -> Result<bool, CourseError> {
    Ok(db
        .query_row(
            &format!("SELECT 1 FROM {table} WHERE assignment_id=?1 LIMIT 1"),
            [assignment_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Every table that holds rows of an assignment, by its `assignment_id`.
const ASSIGNMENT_TABLES: [&str; 15] = [
    "recuts",
    "feedback_jobs",
    "answers",
    "change_requests",
    "student_suggestions",
    "submissions",
    "history",
    "outlines",
    "area_checks",
    "assignment_scan",
    "question_assignments",
    "regrade_requests",
    "canvas_posts",
    "removed_submissions",
    "assignment_styles",
];

/// Delete an assignment and everything recorded for it, in one transaction,
/// then its working folder (`.gradercraft/assignments/<id>`).
pub fn delete(course: &Course, assignment_id: &str) -> Result<(), AssignmentError> {
    // Not between a scan job's check that its scan is there and its write.
    let _guard = crate::scans::coordinate();
    let found = course.write(|db| {
        let known = db
            .query_row(
                "SELECT 1 FROM assignments WHERE id=?1",
                [assignment_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !known {
            return Ok(false);
        }
        for table in ASSIGNMENT_TABLES {
            db.execute(
                &format!("DELETE FROM {table} WHERE assignment_id=?1"),
                [assignment_id],
            )?;
        }
        db.execute("DELETE FROM assignments WHERE id=?1", [assignment_id])?;
        db.execute("DELETE FROM assignment_inputs WHERE id=?1", [assignment_id])?;
        record_event(db, assignment_id, "assignment")?;
        Ok(true)
    })?;
    if !found {
        return Err(AssignmentError::NotFound);
    }
    // The id comes from the database, but never let it name a path outside
    // the assignments folder.
    let simple = !assignment_id.is_empty()
        && assignment_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
    if simple {
        let folder = course
            .root()
            .join(".gradercraft/assignments")
            .join(assignment_id);
        let _ = std::fs::remove_dir_all(folder);
    }
    Ok(())
}

/// The name suggested for a copy.
pub fn duplicate_title(title: &str) -> String {
    format!("{title} (copy)")
}

/// Copy an assignment as a new one named `title`, in one transaction: the
/// answer key (renamed), its outlines, style and scan settings. The PDF shows
/// the title, so a PDF GraderCraft makes is then made again for the copy. Scans,
/// submissions and grades stay behind; pictures are course assets that no
/// assignment owns, so the copy keeps showing them.
pub fn duplicate(
    course: &Course,
    assignment_id: &str,
    title: &str,
) -> Result<Assignment, AssignmentError> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err(AssignmentError::Invalid("Enter an assignment name.".into()));
    }
    let copy = course.write(|db| copy_assignment(db, db, assignment_id, &title))??;
    // The copy is there whatever happens here, so a failure is not an error of
    // copying: the PDF and boxes it came with still belong together.
    let _ = refresh_generated(course, &copy.id);
    Ok(copy)
}

/// Copy `assignment_id` from the database `old` into `new` as a new
/// assignment named `title` (both may be one connection, in one
/// transaction): the answer key with its title changed, outlines, style and
/// scan settings. A style it uses must already be in `new`; assets are the
/// caller's concern. The outer error is the database's, the inner one the
/// request's.
pub fn copy_assignment(
    old: &Connection,
    new: &Connection,
    assignment_id: &str,
    title: &str,
) -> Result<Result<Assignment, AssignmentError>, CourseError> {
    let original: Option<String> = old
        .query_row(
            "SELECT source FROM assignments WHERE id=?1",
            [assignment_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(original) = original else {
        return Ok(Err(AssignmentError::NotFound));
    };
    let renamed = parse_qa_markdown(&original)
        .map_err(AssignmentError::from)
        .and_then(|document| {
            let edit = DocumentEdit {
                title: title.to_string(),
                instructions: document.instructions.unwrap_or_default(),
                ..DocumentEdit::default()
            };
            Ok(edit_qa_markdown(&original, &[], Some(&edit))?)
        });
    let source = match renamed {
        Ok(source) => source,
        Err(e) => return Ok(Err(e)),
    };
    let outlines: Vec<(String, String, String)> = old
        .prepare("SELECT version, template, regions FROM outlines WHERE assignment_id=?1")?
        .query_map([assignment_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<Result<_, _>>()?;
    let style: Option<String> = old
        .query_row(
            "SELECT style_id FROM assignment_styles WHERE assignment_id=?1",
            [assignment_id],
            |row| row.get(0),
        )
        .optional()?;
    let scan: Option<String> = old
        .query_row(
            "SELECT settings FROM assignment_scan WHERE assignment_id=?1",
            [assignment_id],
            |row| row.get(0),
        )
        .optional()?;

    let id = uuid::Uuid::new_v4().to_string();
    new.execute(
        "INSERT INTO assignments (id, title, source) VALUES (?1, ?2, ?3)",
        [&id, title, &source],
    )?;
    for (version, template, regions) in outlines {
        // The printed header shows the assignment's title.
        let regions = match serde_json::from_str::<serde_json::Value>(&regions) {
            Ok(serde_json::Value::Object(mut map)) => {
                map.insert("assignment_title".into(), title.into());
                serde_json::Value::Object(map).to_string()
            }
            _ => regions,
        };
        new.execute(
            "INSERT INTO outlines (assignment_id, version, template, regions) VALUES (?1, ?2, ?3, ?4)",
            [&id, &version, &template, &regions],
        )?;
    }
    if let Some(style) = style {
        new.execute(
            "INSERT INTO assignment_styles (assignment_id, style_id) VALUES (?1, ?2)",
            [&id, &style],
        )?;
    }
    if let Some(scan) = scan {
        new.execute(
            "INSERT INTO assignment_scan (assignment_id, settings) VALUES (?1, ?2)",
            [&id, &scan],
        )?;
    }
    record_event(new, &id, "assignment")?;
    Ok(Ok(Assignment {
        id,
        title: title.to_string(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str =
        "---\ntitle: Quiz 1\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n";

    fn new_course() -> (tempfile::TempDir, Course) {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
        (dir, course)
    }

    fn events(course: &Course) -> Vec<String> {
        crate::course_service::events(course, 0)
            .unwrap()
            .into_iter()
            .map(|e| format!("{}:{}", e.kind, e.assignment_id))
            .collect()
    }

    #[test]
    fn a_key_is_previewed_with_warnings_and_refused_without_questions() {
        let preview = preview_qa(KEY).unwrap();
        assert_eq!(preview.document.title.as_deref(), Some("Quiz 1"));
        assert!(preview.warnings.is_empty());
        let with_picture = format!("{KEY}  - **Image**\n    - ![graph](images/graph.png)\n");
        let preview = preview_qa(&with_picture).unwrap();
        assert_eq!(
            preview.warnings,
            vec![
                "images/graph.png isn't in this course yet. Remove it and add the picture again with Add image."
            ]
        );
        let (_dir, course) = new_course();
        let assets = course.root().join(crate::course_service::ASSETS);
        std::fs::create_dir_all(&assets).unwrap();
        std::fs::write(assets.join("here.png"), b"x").unwrap();
        let named = format!(
            "{KEY}  - **Image**\n    - ![a](assets/here.png)\n    - ![b](assets/gone.png)\n"
        );
        let preview = preview_qa(&named).unwrap();
        assert!(preview.warnings.is_empty());
        let warnings = preview.with_missing_pictures(&course).warnings;
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].starts_with("assets/gone.png isn't in this course yet."));
        assert!(matches!(
            preview_qa("---\ntitle: Empty\n---\n"),
            Err(AssignmentError::Invalid(m)) if m == "No grading questions found."
        ));
        assert!(matches!(
            preview_qa("- (2 points) What?\n  - **Bogus**\n  -"),
            Err(AssignmentError::Parse(_))
        ));
    }

    #[test]
    fn a_draft_edit_comes_back_with_its_preview_or_why_it_does_not_read() {
        let question = &parse_qa_markdown(KEY).unwrap().questions[0];
        let edit = |prompt: &str| QuestionEdit {
            source_line: question.source_line.0.unwrap() as i64,
            prompt: prompt.into(),
            points: question.points,
            answers: question.answers.clone(),
            rubric: question.rubric.clone(),
            ..QuestionEdit::default()
        };
        let result = edit_draft(KEY, &[edit("What is 2 + 2?")], None).unwrap();
        assert!(result.qa_markdown.contains("What is 2 + 2?"));
        assert_eq!(result.validation_error, None);
        assert_eq!(
            result.preview.unwrap().document.questions[0].prompt,
            "What is 2 + 2?"
        );

        // Removing the only question leaves a draft that reads but cannot
        // be graded: no location, the preview still comes back.
        let removed = QuestionEdit {
            remove: true,
            ..edit("")
        };
        let result = edit_draft(KEY, &[removed], None).unwrap();
        assert_eq!(
            result.validation_error.as_deref(),
            Some("No grading questions found.")
        );
        assert!(result.preview.is_some() && result.validation_location.is_none());

        // An edit naming a line that is not a question is refused.
        let stray = QuestionEdit {
            source_line: 2,
            ..edit("x")
        };
        assert!(edit_draft(KEY, &[stray], None).is_err());
    }

    #[test]
    fn assignments_are_created_saved_and_deleted() {
        let (_dir, course) = new_course();
        let made = create(&course, KEY).unwrap();
        assert_eq!(made.title, "Quiz 1");
        assert_eq!(course.assignments().unwrap(), vec![made.clone()]);
        assert_eq!(source(&course, &made.id).unwrap(), KEY);

        let changed = KEY.replace("Quiz 1", "Quiz 2");
        // Saved by someone else in between: refused, nothing written.
        assert!(matches!(
            update(&course, &made.id, &changed, "something else", None),
            Err(AssignmentError::Conflict(m)) if m == "This assignment changed. Reopen it before saving."
        ));
        let saved = update(&course, &made.id, &changed, KEY, None).unwrap();
        assert_eq!(saved.title, "Quiz 2");
        assert_eq!(source(&course, &made.id).unwrap(), changed);
        assert!(matches!(
            update(&course, "nope", &changed, KEY, None),
            Err(AssignmentError::NotFound)
        ));

        let folder = course
            .root()
            .join(".gradercraft/assignments")
            .join(&made.id);
        std::fs::create_dir_all(&folder).unwrap();
        delete(&course, &made.id).unwrap();
        assert!(course.assignments().unwrap().is_empty());
        assert!(!folder.exists());
        assert!(matches!(
            source(&course, &made.id),
            Err(AssignmentError::NotFound)
        ));
        assert!(matches!(
            delete(&course, &made.id),
            Err(AssignmentError::NotFound)
        ));
        let id = made.id;
        assert_eq!(
            events(&course),
            vec![
                format!("assignment:{id}"),
                format!("assignment:{id}"),
                format!("assignment:{id}")
            ]
        );
    }

    #[test]
    fn an_assignment_with_an_outline_saves_rewording_but_not_new_questions() {
        let (_dir, course) = new_course();
        let made = create(&course, KEY).unwrap();
        course
            .write(|db| {
                // Whatever the outline holds, its presence is what matters.
                let columns: Vec<String> = db
                    .prepare(
                        "SELECT name, \"notnull\", dflt_value FROM pragma_table_info('outlines')",
                    )?
                    .query_map([], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, bool>(1)?,
                            r.get::<_, Option<String>>(2)?,
                        ))
                    })?
                    .filter_map(Result::ok)
                    .filter(|(name, required, default)| {
                        *required && default.is_none() && name != "assignment_id"
                    })
                    .map(|(name, _, _)| name)
                    .collect();
                let names = std::iter::once("assignment_id".to_string())
                    .chain(columns.iter().cloned())
                    .collect::<Vec<_>>()
                    .join(", ");
                let marks = std::iter::once("?1".to_string())
                    .chain(columns.iter().map(|_| "''".to_string()))
                    .collect::<Vec<_>>()
                    .join(", ");
                db.execute(
                    &format!("INSERT OR REPLACE INTO outlines ({names}) VALUES ({marks})"),
                    [&made.id],
                )?;
                Ok(())
            })
            .unwrap();
        // Rewording keeps the questions: saved.
        let reworded = KEY.replace("What is 1 + 1?", "What is one plus one?");
        update(&course, &made.id, &reworded, KEY, None).unwrap();
        assert_eq!(source(&course, &made.id).unwrap(), reworded);
        // A new question would leave the boxes behind: refused, nothing written.
        let added = format!("{reworded}- (1 points) And 2 + 2?\n  - **Answer**\n    - 4\n");
        assert!(matches!(
            update(&course, &made.id, &added, &reworded, None),
            Err(AssignmentError::Conflict(m)) if m == crate::question_moves::OUTLINE_MOVED
        ));
        assert_eq!(source(&course, &made.id).unwrap(), reworded);

        // The editor's edits are refused too when the boxes cannot be read:
        // the key must not be saved without them.
        let edits = QuestionEdits {
            edits: vec![QuestionEdit {
                source_line: -1,
                prompt: "And 2 + 2?".into(),
                ..QuestionEdit::default()
            }],
            metadata: None,
        };
        let added = edit_qa_markdown(&reworded, &edits.edits, None).unwrap();
        assert!(update(&course, &made.id, &added, &reworded, Some(&edits)).is_err());
        assert_eq!(source(&course, &made.id).unwrap(), reworded);
    }

    #[test]
    fn a_copy_gets_the_new_title_outlines_and_settings_but_no_work() {
        let (_dir, course) = new_course();
        let made = create(&course, KEY).unwrap();
        course
            .write(|db| {
                db.execute(
                    "INSERT OR REPLACE INTO outlines (assignment_id, version, template, regions) VALUES (?1, '', 't.pdf', '{\"assignment_title\":\"Quiz 1\",\"pages\":[]}')",
                    [&made.id],
                )?;
                db.execute("INSERT INTO assignment_scan (assignment_id, settings) VALUES (?1, '{}')", [&made.id])?;
                Ok(())
            })
            .unwrap();
        let copy = duplicate(&course, &made.id, "  Quiz 1   (copy) ").unwrap();
        assert_eq!(copy.title, "Quiz 1 (copy)");
        assert_ne!(copy.id, made.id);
        assert_eq!(
            source(&course, &copy.id).unwrap(),
            KEY.replace("title: Quiz 1", "title: Quiz 1 (copy)")
        );
        let (regions, scans): (String, i64) = course
            .read(|db| {
                Ok((
                    db.query_row(
                        "SELECT regions FROM outlines WHERE assignment_id=?1",
                        [&copy.id],
                        |r| r.get(0),
                    )?,
                    db.query_row("SELECT count(*) FROM assignment_scan", [], |r| r.get(0))?,
                ))
            })
            .unwrap();
        let regions: serde_json::Value = serde_json::from_str(&regions).unwrap();
        assert_eq!(regions["assignment_title"], "Quiz 1 (copy)");
        assert_eq!(scans, 2);
        assert!(
            matches!(duplicate(&course, &made.id, "   "), Err(AssignmentError::Invalid(m)) if m == "Enter an assignment name.")
        );
        assert!(matches!(
            duplicate(&course, "nope", "X"),
            Err(AssignmentError::NotFound)
        ));
        assert_eq!(duplicate_title("Quiz 1"), "Quiz 1 (copy)");
    }

    #[test]
    fn version_names_are_quoted_in_messages() {
        assert_eq!(quoted("B"), "'B'");
        assert_eq!(quoted("it's"), "\"it's\"");
    }
}
