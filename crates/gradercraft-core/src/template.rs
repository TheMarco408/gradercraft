//! An assignment's template PDF: the page its questions and boxes are drawn
//! on.
//!
//! A template is a course asset (`assets/<sha256>.pdf`); its boxes are stored
//! with it as a region map (`region_map_to_json`, format
//! `gradercraft-region-map`) in the course database's `outlines` table, one
//! row per version.
//!
//! Saving an answer key makes the template and boxes of a GraderCraft PDF
//! again on its own: see [`refresh`].
//!
//! A template GraderCraft made is read back from its printed labels when it
//! is uploaded: see [`crate::answer_areas::start_for_upload`].

use crate::assignment_pdf::{self, TemplateError, assignment_style_id};
use crate::assignments::{self, AssignmentError, record_event};
use crate::course::{Assignment, Course, CourseError};
use crate::course_service::ASSETS;
use crate::outline::{self, AssignmentOutline};
use crate::pdf::generate::{LayoutBox, MappedQuestion};
use crate::pdf::{self, PdfError};
use crate::qa::{QaDocument, parse_qa_markdown, render_qa_markdown};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

mod refresh;
pub(crate) use refresh::{
    PrintedKey, own_pdf_versions, print_key, refresh_generated, store_printed,
};

pub const MAX_TEMPLATE_BYTES: usize = 50 * 1024 * 1024;
pub const MAX_TEMPLATE_PAGES: usize = 100;

const REGION_MAP_FORMAT: &str = "gradercraft-region-map";
const REGION_MAP_VERSION: i64 = 1;

const NOT_A_PDF: &str = "Choose a PDF file.";

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Copy `bytes` into the course's content-addressed assets and return the
/// path it is kept under, `assets/<sha256>.<extension>` (`add_asset`).
pub fn add_asset(course: &Course, bytes: &[u8], extension: &str) -> Result<String, TemplateError> {
    let name = format!("{}.{}", sha256_hex(bytes), extension.to_lowercase());
    let folder = course.root().join(ASSETS);
    std::fs::create_dir_all(&folder)?;
    let destination = folder.join(&name);
    if !destination.exists() {
        let staging = folder.join(format!(".{name}.{}.part", uuid::Uuid::new_v4()));
        // Write and flush to disk through the same handle. Windows refuses to
        // flush a file that was opened only for reading ("Access is denied"),
        // so the file must not be opened again just to flush it.
        let mut file = std::fs::File::create(&staging)?;
        std::io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
        // Close it first: Windows cannot rename a file that is still open.
        drop(file);
        std::fs::rename(&staging, &destination)?;
    }
    Ok(format!("assets/{name}"))
}

/// What identifies an uploaded or generated template.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateIdentity {
    pub filename: String,
    pub sha256: String,
    pub pages: usize,
    /// Page 1's size in points, to two decimals.
    pub page_size: (f64, f64),
    /// Whether GraderCraft made the PDF from the answer key, rather than the
    /// teacher uploading it.
    pub generated: bool,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round_ties_even() / 100.0
}

/// The file name of an upload, without any folder, if it is a PDF's
/// (`_pdf_filename`).
pub fn pdf_filename(filename: &str) -> Result<String, TemplateError> {
    let name = filename
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_string();
    if name.to_lowercase().ends_with(".pdf") {
        Ok(name)
    } else {
        Err(TemplateError::Invalid(NOT_A_PDF.into()))
    }
}

/// Read a template's pages and size (`template_identity`).
pub fn template_identity(bytes: &[u8], filename: &str) -> Result<TemplateIdentity, TemplateError> {
    let invalid = |message: &str| TemplateError::Invalid(message.to_string());
    let pages = pdf::page_count(bytes).map_err(|e| match e {
        PdfError::Encrypted => {
            invalid("This PDF is password protected. Remove the password and upload it again.")
        }
        _ => invalid(NOT_A_PDF),
    })?;
    if pages == 0 {
        return Err(invalid("This PDF has no pages."));
    }
    let (width, height) = pdf::page_geometry(bytes, 0)
        .map_err(|_| invalid(NOT_A_PDF))?
        .shown_size();
    if pages > MAX_TEMPLATE_PAGES {
        return Err(TemplateError::Invalid(format!(
            "Templates can have at most {MAX_TEMPLATE_PAGES} pages."
        )));
    }
    Ok(TemplateIdentity {
        filename: filename.to_string(),
        sha256: sha256_hex(bytes),
        pages,
        page_size: (round2(width), round2(height)),
        generated: false,
    })
}

fn box_json(b: &LayoutBox) -> Value {
    json!({ "page": b.page, "bbox": [b.x, b.y, b.width, b.height] })
}

/// A region map for `identity`, as stored: no boxes unless given
/// (`empty_regions` and `region_map_to_json`).
fn regions_json(
    identity: &TemplateIdentity,
    title: &str,
    fields: Option<(LayoutBox, Option<LayoutBox>)>,
    questions: &[MappedQuestion],
) -> Value {
    json!({
        "format": REGION_MAP_FORMAT,
        "version": REGION_MAP_VERSION,
        "created_at": "",
        "assignment_title": title,
        "source": {
            "filename": identity.filename,
            "sha256": identity.sha256,
            "pages": identity.pages,
            "page_size": [identity.page_size.0, identity.page_size.1],
            "generated": identity.generated,
        },
        "fields": {
            "name": fields.as_ref().map(|(name, _)| box_json(name)),
            "student_id": fields.as_ref().and_then(|(_, id)| id.as_ref()).map(box_json),
            "title": Value::Null,
        },
        "questions": questions.iter().map(|q| json!({
            "id": q.question_id,
            "number": q.number,
            "points": Value::Null,
            "type": "free_response",
            "page": q.page,
            "bbox": [q.bbox.x, q.bbox.y, q.bbox.width, q.bbox.height],
            "continuations": [],
            "prompt": "",
            "confidence": Value::Null,
        })).collect::<Vec<_>>(),
    })
}

/// Carry boxes to a replacement template, dropping any on pages it no longer
/// has (`kept_regions`).
fn kept_regions(regions: &Value, identity: &TemplateIdentity) -> Value {
    let pages = identity.pages as i64;
    let on_template = |b: &Value| b.get("page").and_then(Value::as_i64).unwrap_or(1) <= pages;
    let keep = |b: &Value| {
        if b.is_object() && on_template(b) {
            b.clone()
        } else {
            Value::Null
        }
    };
    let mut kept = regions.clone();
    kept["source"] = json!({
        "filename": identity.filename,
        "sha256": identity.sha256,
        "pages": identity.pages,
        "page_size": [identity.page_size.0, identity.page_size.1],
        "generated": identity.generated,
    });
    for field in ["name", "student_id", "title"] {
        kept["fields"][field] = keep(&regions["fields"][field]);
    }
    let questions: Vec<Value> = regions["questions"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|question| {
            let mut segments = vec![json!({ "page": question["page"], "bbox": question["bbox"] })];
            if let Some(more) = question["continuations"].as_array() {
                segments.extend(more.iter().filter(|s| s.is_object()).cloned());
            }
            segments.retain(|segment| on_template(segment));
            let first = segments.first()?.clone();
            let mut question = question.clone();
            question["page"] = first["page"].clone();
            question["bbox"] = first["bbox"].clone();
            question["continuations"] = Value::Array(segments[1..].to_vec());
            Some(question)
        })
        .collect();
    kept["questions"] = Value::Array(questions);
    kept
}

/// The template and region map stored for a version.
pub(crate) fn stored_outline(
    course: &Course,
    assignment_id: &str,
    version: &str,
) -> Result<Option<(String, Value)>, TemplateError> {
    let row: Option<(String, String)> = course.read(|db| {
        Ok(db
            .query_row(
                "SELECT template, regions FROM outlines WHERE assignment_id=?1 AND version=?2",
                [assignment_id, version],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    })?;
    row.map(|(template, regions)| {
        serde_json::from_str(&regions)
            .map(|regions| (template, regions))
            .map_err(|e| {
                TemplateError::Course(CourseError::Corrupt(format!(
                    "An outline could not be read: {e}"
                )))
            })
    })
    .transpose()
}

pub(crate) fn upsert_outline(
    db: &Connection,
    assignment_id: &str,
    version: &str,
    template: &str,
    regions: &Value,
) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO outlines VALUES (?1, ?2, ?3, ?4) ON CONFLICT(assignment_id, version)
         DO UPDATE SET template=excluded.template, regions=excluded.regions",
        [assignment_id, version, template, &regions.to_string()],
    )?;
    Ok(())
}

/// Save a template and its regions against the answer key they were made
/// from (`save_outline`), set the style the assignment's template was made
/// with, and forget that version's answer-area check, in one transaction.
fn store_template(
    course: &Course,
    assignment_id: &str,
    version: &str,
    template: &str,
    regions: &Value,
    expected_source: &str,
    style: Option<Option<&str>>,
) -> Result<(), TemplateError> {
    course.write(|db| {
        let stored: Option<String> = db
            .query_row(
                "SELECT source FROM assignments WHERE id=?1",
                [assignment_id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(stored) = stored else {
            return Ok(Err(AssignmentError::NotFound.into()));
        };
        if stored != expected_source {
            return Ok(Err(TemplateError::Conflict(
                "This assignment changed. Reopen it before saving.".into(),
            )));
        }
        let graded = db
            .query_row(
                "SELECT 1 FROM submissions WHERE assignment_id=?1 LIMIT 1",
                [assignment_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if graded {
            return Ok(Err(TemplateError::Conflict(
                "Assignments with submissions cannot change their outline.".into(),
            )));
        }
        upsert_outline(db, assignment_id, version, template, regions)?;
        record_event(db, assignment_id, "assignment")?;
        match style {
            None => {}
            Some(None) => {
                db.execute(
                    "DELETE FROM assignment_styles WHERE assignment_id=?1",
                    [assignment_id],
                )?;
            }
            Some(Some(style_id)) => {
                db.execute(
                    "INSERT INTO assignment_styles VALUES (?1, ?2)
                     ON CONFLICT (assignment_id) DO UPDATE SET style_id=excluded.style_id",
                    [assignment_id, style_id],
                )?;
            }
        }
        db.execute(
            "DELETE FROM area_checks WHERE assignment_id=?1 AND version=?2",
            [assignment_id, version],
        )?;
        Ok(Ok(()))
    })?
}

/// An outline that cannot change now is refused with why (409).
fn require_unlocked(course: &Course, assignment_id: &str) -> Result<(), TemplateError> {
    match outline::outline_lock(course, assignment_id)? {
        Some(lock) => Err(TemplateError::Conflict(lock.reason)),
        None => Ok(()),
    }
}

/// The name and title of a new assignment made from a template, checked
/// before the PDF is read (`create_from_template`).
pub fn checked_new_template(
    title: &str,
    filename: &str,
) -> Result<(String, String), TemplateError> {
    let name = pdf_filename(filename)?;
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err(TemplateError::Invalid("Enter an assignment name.".into()));
    }
    Ok((title, name))
}

/// A new assignment with no questions, drawn on the teacher's own PDF.
pub fn create_from_template(
    course: &Course,
    title: &str,
    name: &str,
    bytes: &[u8],
) -> Result<Assignment, TemplateError> {
    let identity = template_identity(bytes, name)?;
    let template = add_asset(course, bytes, "pdf")?;
    let mut document = parse_qa_markdown("").map_err(AssignmentError::from)?;
    document.title = Some(title.to_string());
    let source = render_qa_markdown(&document);
    let assignment = Assignment {
        id: uuid::Uuid::new_v4().to_string(),
        title: assignments::title_of(&parse_qa_markdown(&source).map_err(AssignmentError::from)?),
    };
    let regions = regions_json(&identity, title, None, &[]);
    course.write(|db| {
        db.execute(
            "INSERT INTO assignments (id, title, source) VALUES (?1, ?2, ?3)",
            [&assignment.id, &assignment.title, &source],
        )?;
        upsert_outline(db, &assignment.id, "", &template, &regions)?;
        record_event(db, &assignment.id, "assignment")
    })?;
    Ok(assignment)
}

/// A version's template PDF and the file name to offer it under.
pub fn template_file(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
) -> Result<(Vec<u8>, String), TemplateError> {
    let outline = outline::assignment_outline(course, assignment_id, version)?;
    let Some((template, regions)) = stored_outline(course, assignment_id, &outline.version)? else {
        return Err(TemplateError::NotFound(
            "This assignment has no template yet.".into(),
        ));
    };
    let path = crate::styles::asset_path(course, &template)?;
    let name = regions["source"]["filename"]
        .as_str()
        .filter(|name| !name.is_empty())
        .unwrap_or("template.pdf")
        .to_string();
    Ok((std::fs::read(path)?, name))
}

/// The blank assignment students write on, for one version: its template when
/// it has one, else the PDF made from the saved answer key, with the
/// assignment's style. Nothing is stored.
pub fn blank_assignment(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
) -> Result<Vec<u8>, TemplateError> {
    let outline = outline::assignment_outline(course, assignment_id, version)?;
    // A template that is recorded but missing on disk is an error, not a reason
    // to make another PDF: it may be the teacher's own paper.
    if outline.versions_with_template.contains(&outline.version) {
        return Ok(template_file(course, assignment_id, Some(&outline.version))?.0);
    }
    // Without versions there is no version to print.
    let label = Some(outline.version.as_str()).filter(|version| !version.is_empty());
    assignment_pdf(course, assignment_id, label)
}

/// Whether a version's template may be replaced, before its PDF is read
/// (409 when the outline cannot change).
pub fn check_replaceable(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
    filename: &str,
) -> Result<(), TemplateError> {
    pdf_filename(filename)?;
    let before = outline::assignment_outline(course, assignment_id, version)?;
    match before.lock {
        Some(lock) => Err(TemplateError::Conflict(lock.reason)),
        None => Ok(()),
    }
}

/// Replace a version's template with the teacher's PDF, keeping the boxes
/// that still fit (`replace_template`).
///
/// Boxes GraderCraft made for its own PDF and nobody moved are not kept: they
/// say where answers are on that PDF, not on the teacher's (unless it is the
/// same file).
pub fn replace_template(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
    filename: &str,
    bytes: &[u8],
) -> Result<AssignmentOutline, TemplateError> {
    let name = pdf_filename(filename)?;
    let before = outline::assignment_outline(course, assignment_id, version)?;
    if let Some(lock) = before.lock {
        return Err(TemplateError::Conflict(lock.reason));
    }
    let identity = template_identity(bytes, &name)?;
    let template = add_asset(course, bytes, "pdf")?;
    require_unlocked(course, assignment_id)?;
    let source = assignments::source(course, assignment_id)?;
    let document = parse_qa_markdown(&source).map_err(AssignmentError::from)?;
    let regions = match stored_outline(course, assignment_id, &before.version)? {
        Some((stored, regions))
            if regions["source"]["sha256"] == identity.sha256.as_str()
                || !is_untouched(
                    course,
                    &document,
                    &before.version,
                    before.style_id.as_deref(),
                    (&stored, &regions),
                ) =>
        {
            kept_regions(&regions, &identity)
        }
        _ => regions_json(
            &identity,
            document.title.as_deref().unwrap_or_default(),
            None,
            &[],
        ),
    };
    // An uploaded PDF has no style; generating again starts from the
    // standard look unless the teacher picks one.
    store_template(
        course,
        assignment_id,
        &before.version,
        &template,
        &regions,
        &source,
        Some(None),
    )?;
    Ok(outline::assignment_outline(
        course,
        assignment_id,
        Some(&before.version),
    )?)
}

/// Print one version of `document` with the style `style_id` and keep the PDF
/// as a course asset. Returns the asset's path and the region map with the
/// boxes where the PDF has them. Nothing is stored in the database.
fn print_version(
    course: &Course,
    document: &QaDocument,
    version: &str,
    style_id: Option<&str>,
) -> Result<(String, Value), TemplateError> {
    // Without versions there is no version to print or to name the file by.
    let label = Some(version).filter(|version| !version.is_empty());
    let generated = assignment_pdf::render(course, document, label, style_id)?;
    let identity = TemplateIdentity {
        filename: outline::generated_filename(version),
        sha256: sha256_hex(&generated.pdf),
        pages: generated.pages,
        page_size: (
            round2(generated.layout.page_w),
            round2(generated.layout.page_h),
        ),
        generated: true,
    };
    let template = add_asset(course, &generated.pdf, "pdf")?;
    let regions = regions_json(
        &identity,
        document.title.as_deref().unwrap_or_default(),
        Some((
            generated.layout.name_field(),
            generated.layout.student_id_field(),
        )),
        &generated.layout.questions(),
    );
    Ok((template, regions))
}

/// Whether a stored outline is exactly the one GraderCraft makes for the key
/// now: its own PDF, with no box moved, added or removed by hand.
fn is_untouched(
    course: &Course,
    document: &QaDocument,
    version: &str,
    style_id: Option<&str>,
    (template, regions): (&str, &Value),
) -> bool {
    if !outline::made_from_key(version, regions) {
        return false;
    }
    print_version(course, document, version, style_id).is_ok_and(|(made, fresh)| {
        // Written and read once, as the stored map was: reading JSON may
        // change a number in its last digit.
        let fresh: Value = serde_json::from_str(&fresh.to_string()).unwrap_or_default();
        made == template
            && fresh["questions"] == regions["questions"]
            && fresh["fields"] == regions["fields"]
    })
}

/// Make a version's template from the answer key (`generate_template`).
/// `style` is an assignment style's id, or empty for the standard look; left
/// out (`None`), the assignment keeps the style it was last generated with.
pub fn generate_template(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
    style: Option<&str>,
) -> Result<AssignmentOutline, TemplateError> {
    let before = outline::assignment_outline(course, assignment_id, version)?;
    require_unlocked(course, assignment_id)?;
    let style_id = match style {
        None => before.style_id.clone(),
        Some(id) => Some(id.to_string()).filter(|id| !id.is_empty()),
    };
    let source = assignments::source(course, assignment_id)?;
    let document = parse_qa_markdown(&source).map_err(AssignmentError::from)?;
    let (template, regions) =
        print_version(course, &document, &before.version, style_id.as_deref())?;
    require_unlocked(course, assignment_id)?;
    store_template(
        course,
        assignment_id,
        &before.version,
        &template,
        &regions,
        &source,
        Some(style_id.as_deref()),
    )?;
    Ok(outline::assignment_outline(
        course,
        assignment_id,
        Some(&before.version),
    )?)
}

/// The assignment's own PDF, with its saved style (`GET .../pdf`).
pub fn assignment_pdf(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
) -> Result<Vec<u8>, TemplateError> {
    let source = assignments::source(course, assignment_id)?;
    let document = assignments::preview_qa(&source)?.document;
    let style = assignment_style_id(course, assignment_id)?;
    Ok(assignment_pdf::render(course, &document, version, style.as_deref())?.pdf)
}

#[cfg(test)]
mod tests;
