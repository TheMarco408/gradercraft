//! Finding the answer areas on an assignment's blank PDF, for the teacher to
//! check. It runs in the background as a [`ScanJob::FindAreas`].
//!
//! A PDF GraderCraft made is read by its printed labels ("3.  (10 pts)"):
//! questions, parts, points and boxes. That starts by itself when such a PDF
//! is uploaded. Any other PDF is read for question numbers.
//!
//! The words come from the PDF's own text; a page that is only a picture is
//! read with Tesseract when it is installed, else with the built-in reader.

mod layout;
mod tesseract;

pub use layout::{FoundAreas, FoundQuestion, find};

use crate::assignments::{self, AssignmentError};
use crate::course::{Course, CourseError};
use crate::outline::{AssignmentOutline, assignment_outline, outline_versions, version_questions};
use crate::outline_edit::{
    OutlineInput, OutlinePartInput, OutlineQuestionInput, apply_outline, stored_regions,
    write_found,
};
use crate::page_match::in_parallel;
use crate::pdf::{PdfDocument, PdfError};
use crate::qa::{QaDocument, format_points, parse_qa_markdown};
use crate::scan_setup::template_made_by_gradercraft;
use crate::scans::coordinate;
use crate::scans::jobs::{JobContext, ScanJob};
use crate::submissions::asset_path;
use gradercraft_vision::{Rgb, read_text, shapes};
use layout::{PageText, Word};
use regex::Regex;
use rusqlite::OptionalExtension;
use std::collections::BTreeMap;
use std::sync::LazyLock;

const DPI: u32 = 200;
const CHANGED: &str =
    "The template or outline changed while the areas were being found. Try again.";
const INTERRUPTED: &str =
    "Finding the answer areas was interrupted. Try again, or draw them by hand.";

/// The points and wording printed on a label line.
#[derive(Debug, Clone, PartialEq)]
struct Label {
    points: f64,
    title: String,
}

fn read_label(text: &str) -> Option<Label> {
    static POINTS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)[(\[]\s*(\d+(?:\.\d+)?)\s*(?:points?|pts?)\s*[)\]]").expect("a pattern")
    });
    let found = POINTS.captures(text)?;
    Some(Label {
        points: found[1].parse().ok()?,
        title: text[found.get(0)?.end()..]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    })
}

/// Read a page's words and shapes.
fn page_text(document: &PdfDocument, index: usize) -> Result<PageText, PdfError> {
    let drawn = document.render_page(index, DPI)?;
    let image = Rgb {
        width: drawn.width as usize,
        height: drawn.height as usize,
        data: drawn.rgb,
    };
    let (width, height) = (image.width as f64, image.height as f64);
    let mut words: Vec<Word> = document
        .page_words(index)?
        .into_iter()
        .map(|word| Word {
            text: word.text,
            confidence: 99.0,
            at: [
                (word.bounds[0] * width).round() as i64,
                (word.bounds[1] * height).round() as i64,
                (word.bounds[2] * width).round() as i64,
                (word.bounds[3] * height).round() as i64,
            ],
            line: word.line,
        })
        .collect();
    let shapes = shapes(&image.to_gray());
    if words.is_empty() {
        words = match tesseract::words(&image) {
            Some(words) => words,
            None => built_in_words(&image).map_err(|e| PdfError::Damaged(e.to_string()))?,
        };
    }
    Ok(PageText {
        width: image.width as i64,
        height: image.height as i64,
        words,
        shapes,
    })
}

fn built_in_words(image: &Rgb) -> Result<Vec<Word>, gradercraft_vision::ReadError> {
    let lines = read_text(image)?;
    Ok(lines
        .into_iter()
        .enumerate()
        .flat_map(|(line, read)| {
            let confidence = f64::from(read.score) * 100.0;
            read.words.into_iter().map(move |word| Word {
                text: word.text,
                confidence,
                at: word.bounds.map(|v| v.round() as i64),
                line,
            })
        })
        .collect())
}

/// Find the answer areas of a blank assignment.
pub fn find_in_pdf(pdf: Vec<u8>, printed: bool) -> Result<FoundAreas, PdfError> {
    let document = PdfDocument::open(pdf)?;
    let pages: Vec<usize> = (0..document.page_count()).collect();
    let pages = in_parallel(&pages, |&index| page_text(&document, index))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    Ok(find(&pages, printed))
}

/// Points as GraderCraft keeps them: the nearest half point, at least half.
fn half_points(points: Option<f64>) -> f64 {
    match points {
        Some(points) if points > 0.0 => ((points / 0.5).round_ties_even() * 0.5).max(0.5),
        _ => 1.0,
    }
}

/// The outline with the found boxes in it, and every reason to check them.
///
/// A version with no questions gets one per area, with the printed wording
/// and points when `printed`. A version with questions keeps them; the boxes
/// go to its questions, or their parts, in order.
pub fn outline_from(
    key: &QaDocument,
    version: &str,
    found: &FoundAreas,
    printed: bool,
) -> (OutlineInput, Vec<String>) {
    let mut reasons = found.reasons.clone();
    if found.questions.is_empty() {
        reasons
            .push("GraderCraft found no answer areas on this template. Draw them by hand.".into());
    }
    let existing = version_questions(key, version);
    let questions = if existing.is_empty() {
        new_questions(&found.questions, printed, &mut reasons)
    } else {
        let mut boxes = found
            .questions
            .iter()
            .map(|question| question.boxes.clone());
        let mut leaves = 0;
        let mut next = || {
            leaves += 1;
            boxes.next().unwrap_or_default()
        };
        let questions = existing
            .iter()
            .map(|question| OutlineQuestionInput {
                title: question.prompt.clone(),
                points: question.points.value(),
                boxes: if question.subquestions.is_empty() {
                    next()
                } else {
                    Vec::new()
                },
                id: Some(question.id.clone()),
                parts: question
                    .subquestions
                    .iter()
                    .map(|part| OutlinePartInput {
                        title: part.prompt.clone(),
                        points: part.points.value(),
                        boxes: next(),
                        id: Some(part.id.clone()),
                    })
                    .collect(),
            })
            .collect();
        let areas = found.questions.len();
        if areas > 0 && areas != leaves {
            let plural = |count: usize| if count == 1 { "" } else { "s" };
            reasons.push(format!(
                "Found {areas} answer area{} for {leaves} question{}. \
                 Check that each box belongs to the right question.",
                plural(areas),
                plural(leaves)
            ));
        }
        questions
    };
    let outline = OutlineInput {
        questions,
        name_box: found.name.clone(),
        id_box: found.student_id.clone(),
    };
    (outline, reasons)
}

fn new_questions(
    found: &[FoundQuestion],
    printed: bool,
    reasons: &mut Vec<String>,
) -> Vec<OutlineQuestionInput> {
    let label = |text: &str| printed.then(|| read_label(text)).flatten();
    let title = |label: &Option<Label>, otherwise: String| {
        label
            .as_ref()
            .map(|label| label.title.clone())
            .filter(|title| !title.is_empty())
            .unwrap_or(otherwise)
    };
    let mut questions: Vec<(i64, OutlineQuestionInput)> = Vec::new();
    let mut labels: BTreeMap<i64, Label> = BTreeMap::new();
    for area in found {
        let own = label(&area.label);
        let points = half_points(own.as_ref().map(|label| label.points));
        if area.part.is_empty() {
            let question = OutlineQuestionInput {
                title: title(&own, format!("Question {}", area.number)),
                points,
                boxes: area.boxes.clone(),
                id: None,
                parts: Vec::new(),
            };
            questions.push((area.number, question));
            continue;
        }
        let part = OutlinePartInput {
            title: title(&own, format!("Part {}", area.part)),
            points,
            boxes: area.boxes.clone(),
            id: None,
        };
        match questions.last_mut() {
            Some((number, question)) if *number == area.number && !question.parts.is_empty() => {
                question.parts.push(part);
            }
            _ => {
                let whole = label(&area.question_label);
                let question = OutlineQuestionInput {
                    title: title(&whole, format!("Question {}", area.number)),
                    points,
                    boxes: Vec::new(),
                    id: None,
                    parts: vec![part],
                };
                questions.push((area.number, question));
                if let Some(whole) = whole {
                    labels.insert(area.number, whole);
                }
            }
        }
    }
    for (number, question) in &mut questions {
        if question.parts.is_empty() {
            continue;
        }
        question.points = question.parts.iter().map(|part| part.points).sum();
        if let Some(label) = labels.get(number)
            && half_points(Some(label.points)) != question.points
        {
            reasons.push(format!(
                "Question {number} is printed as {} points, but its parts add up to {}. Check its points.",
                format_points(half_points(Some(label.points))),
                format_points(question.points)
            ));
        }
    }
    questions
        .into_iter()
        .map(|(_, question)| question)
        .collect()
}

// ----- The job -----

/// Record how far finding a version's areas is.
fn set_check(
    db: &rusqlite::Connection,
    assignment_id: &str,
    version: &str,
    status: &str,
    reasons: &[String],
    error: Option<&str>,
) -> Result<(), CourseError> {
    let reasons =
        serde_json::to_string(reasons).map_err(|e| CourseError::Corrupt(e.to_string()))?;
    db.execute(
        "INSERT INTO area_checks VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (assignment_id, version) DO UPDATE SET
         status=excluded.status, reasons=excluded.reasons, error=excluded.error",
        (assignment_id, version, status, reasons, error),
    )?;
    Ok(())
}

/// Searches a closed course left unfinished are over.
pub fn fail_interrupted(course: &Course) -> Result<(), CourseError> {
    course.write(|db| {
        db.execute(
            "UPDATE area_checks SET status='failed', error=?1 WHERE status='finding'",
            [INTERRUPTED],
        )?;
        Ok(())
    })
}

/// `POST .../outline/find-areas`: start looking for the answer areas. The
/// job returned does it; none when that is under way already.
pub fn start(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
) -> Result<(AssignmentOutline, Option<ScanJob>), AssignmentError> {
    let _guard = coordinate();
    let before = assignment_outline(course, assignment_id, version)?;
    if let Some(lock) = &before.lock {
        return Err(AssignmentError::Conflict(lock.reason.clone()));
    }
    let template = stored_regions(course, assignment_id, &before.version)?
        .map(|(template, _)| template)
        .filter(|template| !template.is_empty())
        .ok_or_else(|| {
            AssignmentError::Conflict("Upload a template before finding the answer areas.".into())
        })?;
    let finding = before
        .area_check
        .as_ref()
        .is_some_and(|check| check.status == "finding");
    if finding {
        if template_made_by_gradercraft(course, &template) {
            // It started by itself at the upload; asking again is no
            // conflict.
            return Ok((before, None));
        }
        return Err(AssignmentError::Conflict(
            "GraderCraft is already finding the answer areas for this version.".into(),
        ));
    }
    begin(course, assignment_id, &before.version, template)
}

/// After a template was uploaded: read a PDF GraderCraft made by its labels,
/// when the version has no boxes yet.
pub fn start_for_upload(
    course: &Course,
    assignment_id: &str,
    version: &str,
) -> Result<Option<(AssignmentOutline, ScanJob)>, AssignmentError> {
    let _guard = coordinate();
    let Some((template, regions)) = stored_regions(course, assignment_id, version)? else {
        return Ok(None);
    };
    let drawn = regions["questions"]
        .as_array()
        .is_some_and(|questions| !questions.is_empty());
    if template.is_empty() || drawn || !template_made_by_gradercraft(course, &template) {
        return Ok(None);
    }
    if assignment_outline(course, assignment_id, Some(version))?
        .lock
        .is_some()
    {
        return Ok(None);
    }
    let (outline, job) = begin(course, assignment_id, version, template)?;
    Ok(job.map(|job| (outline, job)))
}

fn begin(
    course: &Course,
    assignment_id: &str,
    version: &str,
    template: String,
) -> Result<(AssignmentOutline, Option<ScanJob>), AssignmentError> {
    course.write(|db| set_check(db, assignment_id, version, "finding", &[], None))?;
    let job = ScanJob::FindAreas {
        assignment_id: assignment_id.into(),
        version: version.into(),
        template,
    };
    Ok((
        assignment_outline(course, assignment_id, Some(version))?,
        Some(job),
    ))
}

/// Do the job: find the areas, then save them as the outline. What goes
/// wrong is written where the teacher sees it.
pub(crate) fn run(
    context: &JobContext<'_>,
    assignment_id: &str,
    version: &str,
    template: &str,
) -> Result<(), CourseError> {
    let course = context.course;
    if !is_finding(course, assignment_id, version)? {
        return Ok(());
    }
    let printed = template_made_by_gradercraft(course, template);
    let found = read_template(course, template, printed);
    let _guard = coordinate();
    // Closed, removed, or given another template meanwhile: whoever did
    // that decided what the check says now.
    if (context.stopped)() || !is_finding(course, assignment_id, version)? {
        return Ok(());
    }
    let failure = match found {
        Err(reason) => Some(format!(
            "Could not find the answer areas: {reason}. Draw them by hand instead."
        )),
        Ok(found) => save(course, assignment_id, version, template, &found, printed).err(),
    };
    if let Some(error) = failure {
        course.write(|db| set_check(db, assignment_id, version, "failed", &[], Some(&error)))?;
    }
    (context.changed)();
    Ok(())
}

fn is_finding(course: &Course, assignment_id: &str, version: &str) -> Result<bool, CourseError> {
    course.read(|db| {
        Ok(db
            .query_row(
                "SELECT 1 FROM area_checks
                 WHERE assignment_id=?1 AND version=?2 AND status='finding'",
                [assignment_id, version],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    })
}

/// The error is the reason in the teacher's words, without a full stop.
fn read_template(course: &Course, template: &str, printed: bool) -> Result<FoundAreas, String> {
    let path = asset_path(course, template).ok_or("the template's file is missing")?;
    let pdf = std::fs::read(path).map_err(|_| "the template's file could not be read")?;
    // A page that breaks a PDF or reading library must not end the worker.
    std::panic::catch_unwind(|| find_in_pdf(pdf, printed))
        .unwrap_or_else(|_| {
            Err(PdfError::Damaged(
                "reading a page stopped unexpectedly".into(),
            ))
        })
        .map_err(|e| {
            let reason = e.to_string();
            reason.trim_end_matches('.').chars().take(160).collect()
        })
}

/// Save what was found, waiting for the teacher's check. Called under the
/// scan lock.
fn save(
    course: &Course,
    assignment_id: &str,
    version: &str,
    template: &str,
    found: &FoundAreas,
    printed: bool,
) -> Result<(), String> {
    let changed = |_| CHANGED.to_string();
    let source = assignments::source(course, assignment_id).map_err(changed)?;
    let key = parse_qa_markdown(&source).map_err(|_| CHANGED)?;
    let (stored, regions) = stored_regions(course, assignment_id, version)
        .map_err(changed)?
        .ok_or(CHANGED)?;
    if stored != template || !outline_versions(&key).iter().any(|known| known == version) {
        return Err(CHANGED.into());
    }
    let (outline, reasons) = outline_from(&key, version, found, printed);
    let failed = |reason: String| {
        format!(
            "Could not find the answer areas: {}. Draw them by hand instead.",
            reason.trim_end_matches('.')
        )
    };
    let (updated, map) = apply_outline(&key, version, &outline, &regions).map_err(failed)?;
    let skips = crate::course_checks::checks(course)
        .is_ok_and(|checks| checks.check_answer_areas == "skip_when_clean");
    let status = if reasons.is_empty() && skips {
        "skipped"
    } else {
        "unchecked"
    };
    write_found(
        course,
        assignment_id,
        version,
        (&stored, &regions, &source),
        (&map, &updated),
    )
    .map_err(|e| match e {
        AssignmentError::Conflict(_) | AssignmentError::NotFound => CHANGED.to_string(),
        other => failed(other.to_string()),
    })?;
    course
        .write(|db| set_check(db, assignment_id, version, status, &reasons, None))
        .map_err(|e| failed(e.to_string()))
}

#[cfg(test)]
mod tests;
