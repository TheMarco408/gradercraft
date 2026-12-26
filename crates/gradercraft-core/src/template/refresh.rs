//! Keeping the outline of a PDF GraderCraft makes in step with its answer key.
//!
//! GraderCraft knows where every answer box is on the pages it prints, so
//! nobody has to ask for the outline (the boxes answers are cut out by). Every
//! save of an answer key goes through here: [`print_key`] makes the PDFs, then
//! [`store_printed`] stores them with the key in one transaction. Making a PDF
//! takes a few milliseconds and must not keep other writers waiting, so it
//! comes first.
//!
//! Never changed here: a PDF the teacher uploaded, and any outline once there
//! are scans or submissions, because those papers are already printed.

use super::{print_version, upsert_outline};
use crate::assignment_pdf::assignment_style_id;
use crate::assignments::{record_event, scanned, source_in};
use crate::course::{Course, CourseError};
use crate::outline::{made_from_key, outline_versions, version_questions};
use crate::qa::{QaDocument, parse_qa_markdown};
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

/// The PDFs made from one answer key: for each of its versions the template's
/// asset path and region map, or `None` when there is no PDF (no questions
/// yet, or it could not be made).
pub(crate) struct PrintedKey {
    versions: Vec<(String, Option<(String, Value)>)>,
}

/// The outlines stored for an assignment, as `(version, region map)`. A map
/// that does not read comes back as `null`, which counts as the teacher's own.
fn stored_maps(db: &Connection, assignment_id: &str) -> Result<Vec<(String, Value)>, CourseError> {
    Ok(db
        .prepare("SELECT version, regions FROM outlines WHERE assignment_id=?1")?
        .query_map([assignment_id], |row| {
            Ok((row.get(0)?, row.get::<_, String>(1)?))
        })?
        .map(|row| {
            row.map(|(version, regions)| {
                (version, serde_json::from_str(&regions).unwrap_or_default())
            })
        })
        .collect::<Result<_, _>>()?)
}

/// The versions whose outline is drawn on a PDF the teacher uploaded. These
/// are never made again, so a save must keep their boxes with their questions.
pub(crate) fn own_pdf_versions(
    db: &Connection,
    assignment_id: &str,
) -> Result<Vec<String>, CourseError> {
    Ok(stored_maps(db, assignment_id)?
        .into_iter()
        .filter(|(version, regions)| !made_from_key(version, regions))
        .map(|(version, _)| version)
        .collect())
}

/// Print every version of `document`, with the style of the assignment it is
/// for (`None` for a new one). Versions with the teacher's own PDF are left
/// out. A PDF that cannot be made, as when a picture is missing, is not an
/// error: the key can still be saved.
pub(crate) fn print_key(
    course: &Course,
    assignment_id: Option<&str>,
    document: &QaDocument,
) -> Result<PrintedKey, CourseError> {
    let (style, own) = match assignment_id {
        Some(id) => (
            assignment_style_id(course, id)?,
            course.read(|db| own_pdf_versions(db, id))?,
        ),
        None => (None, Vec::new()),
    };
    let versions = outline_versions(document)
        .into_iter()
        .filter(|version| !own.contains(version))
        .map(|version| {
            let made = (!version_questions(document, &version).is_empty())
                .then(|| print_version(course, document, &version, style.as_deref()).ok())
                .flatten();
            (version, made)
        })
        .collect();
    Ok(PrintedKey { versions })
}

/// Store the outlines of `printed`, in the transaction that stores the key it
/// was made from. The caller has checked that there are no scans or
/// submissions. Returns whether anything changed.
///
/// When a version prints exactly as before, its boxes stay, also those moved
/// by hand. An outline GraderCraft made goes when its version is gone or its
/// PDF could not be made, so that no scan is cut with the wrong boxes.
pub(crate) fn store_printed(
    db: &Connection,
    assignment_id: &str,
    printed: &PrintedKey,
) -> Result<bool, CourseError> {
    let stored = stored_maps(db, assignment_id)?;
    let mut changed = false;
    for (version, regions) in &stored {
        let made = printed
            .versions
            .iter()
            .any(|(v, made)| v == version && made.is_some());
        if made_from_key(version, regions) && !made {
            db.execute(
                "DELETE FROM outlines WHERE assignment_id=?1 AND version=?2",
                [assignment_id, version],
            )?;
            forget_area_check(db, assignment_id, version)?;
            changed = true;
        }
    }
    for (version, made) in &printed.versions {
        let Some((template, regions)) = made else {
            continue;
        };
        // Looked up again here: the teacher may have uploaded a PDF since
        // `print_key` looked.
        let keep = stored.iter().any(|(v, before)| {
            v == version
                && (!made_from_key(version, before)
                    || before["source"]["sha256"] == regions["source"]["sha256"])
        });
        if !keep {
            upsert_outline(db, assignment_id, version, template, regions)?;
            forget_area_check(db, assignment_id, version)?;
            changed = true;
        }
    }
    Ok(changed)
}

/// Forget what a search for answer areas said about a version's old PDF.
fn forget_area_check(
    db: &Connection,
    assignment_id: &str,
    version: &str,
) -> Result<(), CourseError> {
    db.execute(
        "DELETE FROM area_checks WHERE assignment_id=?1 AND version=?2",
        [assignment_id, version],
    )?;
    Ok(())
}

/// Bring the outlines of a stored assignment in step with its key: for saves
/// that could not make the PDFs beforehand, such as a copy. Does nothing once
/// there are scans or submissions, or when another save changed the key
/// meanwhile, because that save made its own.
pub(crate) fn refresh_generated(
    course: &Course,
    assignment_id: &str,
) -> Result<(), crate::assignments::AssignmentError> {
    if crate::answer_key::has_papers(course, assignment_id)? {
        return Ok(());
    }
    let source = crate::assignments::source(course, assignment_id)?;
    let printed = print_key(course, Some(assignment_id), &parse_qa_markdown(&source)?)?;
    // No scan may be accepted between the check and the write.
    let _guard = crate::scans::coordinate();
    if scanned(course, assignment_id)? {
        return Ok(());
    }
    course.write(|db| {
        let papers = db
            .query_row(
                "SELECT 1 FROM submissions WHERE assignment_id=?1 LIMIT 1",
                [assignment_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if papers || source_in(db, assignment_id)?.as_deref() != Some(source.as_str()) {
            return Ok(());
        }
        if store_printed(db, assignment_id, &printed)? {
            record_event(db, assignment_id, "assignment")?;
        }
        Ok(())
    })?;
    Ok(())
}

#[cfg(test)]
mod tests;
