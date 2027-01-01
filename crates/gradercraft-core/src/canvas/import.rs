//! Importing a Canvas submissions download: each student's PDF joins the
//! scan intake as one paper, named when Canvas's name is one student's.

use super::download::{Download, NameMatch, match_name};
use super::photos::BlankPages;
use super::send::{JobStatus, held};
use crate::course::Course;
use crate::crop::{crop_inputs, roster};
use crate::scans::jobs::ScanJob;
use crate::scans::{ScanError, ScanUpload, split};
use crate::submissions::{SubmissionError, asset_path};
use serde::Serialize;
use std::cell::OnceCell;
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// Being made a submission, with the student known.
    Queued,
    /// Being made a submission; a person may have to say whose it is.
    Unmatched,
    Skipped,
}

/// The contract's `CanvasImportStudent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedStudent {
    pub canvas_name: String,
    pub student_name: Option<String>,
    pub late: bool,
    pub outcome: Outcome,
    pub reason: String,
}

/// How far an import is (the contract's `CanvasImportJob`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImportJob {
    pub status: JobStatus,
    pub message: String,
    pub students: Vec<ImportedStudent>,
    pub skipped_files: Vec<String>,
}

/// Check that papers of `version` can be made, before anything is uploaded.
pub fn check(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
) -> Result<(), SubmissionError> {
    crop_inputs(course, assignment_id, version, None).map(|_| ())
}

/// Import the zip at `path`, writing each step to `job`. `start` gets the
/// work each new paper waits for.
pub fn import(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
    path: &Path,
    job: &Mutex<ImportJob>,
    stopped: &dyn Fn() -> bool,
    start: &dyn Fn(ScanJob),
) {
    {
        let mut job = held(job);
        job.status = JobStatus::Running;
        job.message = "Reading the Canvas download…".into();
    }
    let done = catch_unwind(AssertUnwindSafe(|| {
        run(course, assignment_id, version, path, job, stopped, start)
    }))
    .unwrap_or_else(|_| Err("Reading the Canvas download stopped unexpectedly.".into()));
    let mut job = held(job);
    (job.status, job.message) = match done {
        Ok(message) => (JobStatus::Done, message),
        Err(message) => (JobStatus::Failed, message),
    };
}

fn run(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
    path: &Path,
    job: &Mutex<ImportJob>,
    stopped: &dyn Fn() -> bool,
    start: &dyn Fn(ScanJob),
) -> Result<String, String> {
    let template = crop_inputs(course, assignment_id, version, None)
        .map_err(|e| e.to_string())?
        .template;
    let blank: OnceCell<Option<BlankPages>> = OnceCell::new();
    let blank = || {
        blank
            .get_or_init(|| {
                let pdf = std::fs::read(asset_path(course, &template)?).ok()?;
                BlankPages::new(pdf).ok()
            })
            .as_ref()
    };
    let roster = roster(course).map_err(|e| e.to_string())?;
    let mut submitted: HashSet<String> = course
        .submissions(assignment_id)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|paper| paper.student_id)
        .collect();
    let mut download = Download::open(path)?;
    held(job).skipped_files = download.skipped.clone();
    let count = download.students.len();
    let mut added = 0;
    for position in 0..count {
        if stopped() {
            return Err("The course was closed before the import finished.".into());
        }
        held(job).message = format!("Preparing paper {} of {count}…", position + 1);
        let canvas = download.students[position].canvas.clone();
        let matched = match_name(&canvas, &roster);
        let student = match &matched {
            NameMatch::One(student) => Some(*student),
            _ => None,
        };
        let mut row = ImportedStudent {
            canvas_name: canvas.label(),
            student_name: student.map(|student| student.name.clone()),
            late: canvas.late,
            outcome: match matched {
                NameMatch::One(_) => Outcome::Queued,
                _ => Outcome::Unmatched,
            },
            reason: match &matched {
                NameMatch::One(_) => String::new(),
                NameMatch::Maybe(some) => format!(
                    "Could be {}: check the student on the Submissions page.",
                    some.iter()
                        .map(|student| student.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" or ")
                ),
                NameMatch::Nobody => {
                    "Not matched to the roster: check the student on the Submissions page.".into()
                }
            },
        };
        let skip = |row: &mut ImportedStudent, reason: String| {
            row.outcome = Outcome::Skipped;
            row.reason = reason;
        };
        if let Some(student) = student.filter(|s| submitted.contains(&s.student_id)) {
            skip(
                &mut row,
                format!("{} already has a submission.", student.name),
            );
            held(job).students.push(row);
            continue;
        }
        let made = download.student_pdf(position, blank);
        held(job).skipped_files.extend(made.skipped);
        let Some(pdf) = made.pdf else {
            skip(&mut row, "None of the files could be used.".into());
            held(job).students.push(row);
            continue;
        };
        let accepted = keep(course, &pdf).and_then(|upload| {
            split::accept_paper(
                course,
                assignment_id,
                upload,
                &canvas.filename(),
                student.map_or(split::Whose::Unknown, |student| {
                    split::Whose::Matched(&student.student_id)
                }),
                version,
                split::PaperMarks {
                    late: canvas.late,
                    additional: false,
                },
            )
        });
        match accepted {
            Ok((_, work)) => {
                added += 1;
                if made.crooked > 0 {
                    let note = format!(
                        "{} photo(s) did not match the blank assignment: check how the answers were cut.",
                        made.crooked
                    );
                    row.reason = format!("{} {note}", row.reason).trim().to_string();
                }
                submitted.extend(student.map(|student| student.student_id.clone()));
                start(work);
            }
            Err(e) => skip(&mut row, e.to_string()),
        }
        held(job).students.push(row);
    }
    Ok(format!("{added} of {count} papers added from Canvas."))
}

fn keep(course: &Course, pdf: &[u8]) -> Result<ScanUpload, ScanError> {
    let mut upload = ScanUpload::new(course)?;
    upload.write(pdf)?;
    Ok(upload)
}
