//! Scan batches: a PDF the teacher scanned, kept as it
//! came (stored once, the original is what everything is rebuilt
//! from), with a record of how it is being split into papers.
//!
//! A batch lives in `.gradercraft/assignments/<assignment id>/.gradercraft/scans/<batch id>/`
//! as `original.pdf` and `batch.json`, with page pictures cached in
//! `thumbnails/`. This file adds, lists, reads, removes, restores and deletes
//! a batch; [`checks`] says what is wrong with its pages; [`split`] separates it into papers and reviews them, [`jobs`] does
//! the slow work in the background, [`moves`] moves pages between papers
//! already made, and [`removal`] takes a paper off and puts it back.
//!
//! `page_matches`, which the API shows, is computed from the record and never
//! stored in it.

pub mod checks;
pub mod jobs;
pub mod moves;
pub mod removal;
pub mod split;

use crate::course::{Course, CourseError};
use crate::page_match::{TemplateScores, page_matches};
use crate::pdf::{PdfDocument, PdfError};
use crate::submissions::{SubmissionError, submission_event};
use checks::PageCheck;
use jobs::ScanJob;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// The largest PDF accepted, in bytes (250 MB).
pub const MAX_SCAN_BYTES: u64 = 250 * 1024 * 1024;
/// The most pages a PDF may have.
pub const MAX_SCAN_PAGES: usize = 3000;

/// The longest side, in pixels, of a small and of a large page picture.
const SMALL_EDGE: f64 = 320.0;
const LARGE_EDGE: f64 = 1400.0;

#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    /// 404.
    #[error("{0}")]
    NotFound(String),
    /// 422.
    #[error("{0}")]
    Invalid(String),
    /// 413.
    #[error("{0}")]
    TooLarge(String),
    /// 409.
    #[error("{0}")]
    Conflict(String),
    /// 500.
    #[error("{0}")]
    Failed(String),
    #[error(transparent)]
    Course(#[from] CourseError),
}

impl From<rusqlite::Error> for ScanError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Course(CourseError::Database(e))
    }
}

impl From<SubmissionError> for ScanError {
    fn from(e: SubmissionError) -> Self {
        match e {
            SubmissionError::NotFound(message) => Self::NotFound(message),
            SubmissionError::Invalid(message) => Self::Invalid(message),
            SubmissionError::Conflict(message) | SubmissionError::Changed { message, .. } => {
                Self::Conflict(message)
            }
            assigned @ SubmissionError::Assigned(_) => Self::Conflict(assigned.to_string()),
            SubmissionError::Failed(message) => Self::Failed(message),
            SubmissionError::Course(e) => Self::Course(e),
        }
    }
}

impl From<std::io::Error> for ScanError {
    fn from(e: std::io::Error) -> Self {
        Self::Failed(format!("Could not use the scan files: {e}"))
    }
}

fn not_found() -> ScanError {
    ScanError::NotFound("Scan not found.".into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanStatus {
    Uploaded,
    Checking,
    Review,
    Queued,
    Processing,
    Ready,
    Failed,
    Removed,
}

impl ScanStatus {
    /// Work is running or waiting on this scan.
    fn busy(self) -> bool {
        matches!(self, Self::Checking | Self::Queued | Self::Processing)
    }
}

/// How a scan is separated into papers. `automatic` is an old stored mode,
/// read as one submission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanMode {
    Automatic,
    Fixed,
    Printed,
    Individual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSelection {
    pub number: u32,
    #[serde(default)]
    pub rotation: u16,
}

/// A roster student a paper was uploaded for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanStudent {
    pub student_id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanGroup {
    pub key: String,
    pub pages: Vec<PageSelection>,
    #[serde(default)]
    pub submission_id: Option<i64>,
    #[serde(default)]
    pub scan_warnings: Vec<String>,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub assignment_version: Option<String>,
    #[serde(default)]
    pub matched_version: Option<String>,
    #[serde(default)]
    pub student: Option<ScanStudent>,
    /// `student` was found by name, not chosen by a person: to be confirmed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub student_matched: bool,
    /// Set while this group's submission is removed: its number, so Undo can
    /// find it.
    #[serde(default)]
    pub removed_submission: Option<i64>,
    /// The paper was turned in late: its submission is made with that mark.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub late: bool,
    /// The person chose to add this paper although its student already has a
    /// submission; both are kept.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub additional: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedArrangement {
    pub groups: BTreeMap<String, Vec<PageSelection>>,
    #[serde(default)]
    pub excluded_pages: Vec<u32>,
}

/// One thing the scan check found, for one or more pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanFinding {
    /// `turned`, `page_order`, `coarse`, `cut_off`, `page_count` or `blank`.
    pub kind: String,
    /// `high`, `medium` or `low`.
    pub severity: String,
    /// What is wrong, as a sentence for the teacher.
    pub detail: String,
    /// The scanned pages it is about; none when it is about the whole scan.
    pub pages: Vec<u32>,
    /// The rotation that puts these pages right (`turned`).
    pub turn: Option<u16>,
    /// The same pages in their right order (`page_order`), or none when the
    /// page numbers are not certain.
    pub order: Vec<u32>,
    /// The teacher must confirm it before submissions are made.
    pub must_check: bool,
}

fn default_message() -> String {
    "Choose how to separate this scan.".into()
}

fn one() -> i64 {
    1
}

/// A scan batch as stored in `batch.json`. The contract's `ScanBatch` adds
/// `page_matches`, which [`ScanBatch::to_json`] computes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScanBatch {
    pub id: String,
    pub filename: String,
    pub sha256: String,
    pub page_count: usize,
    pub created_at: String,
    pub status: ScanStatus,
    #[serde(default = "one")]
    pub revision: i64,
    pub mode: ScanMode,
    #[serde(default)]
    pub pages_per_submission: Option<u32>,
    #[serde(default)]
    pub groups: Vec<ScanGroup>,
    #[serde(default)]
    pub excluded_pages: Vec<u32>,
    #[serde(default)]
    pub findings: Vec<ScanFinding>,
    #[serde(default = "default_message")]
    pub message: String,
    #[serde(default)]
    pub started: bool,
    #[serde(default)]
    pub assignment_version: Option<String>,
    /// Per scanned page, the score of each version's template pages.
    #[serde(default)]
    pub template_scores: TemplateScores,
    /// Per scanned page, what looking at it found: kept so that splitting the
    /// scan again does not look again. Not shown by the API.
    #[serde(default)]
    pub page_checks: BTreeMap<u32, PageCheck>,
    #[serde(default)]
    pub undo_arrangements: Vec<SavedArrangement>,
}

impl ScanBatch {
    /// The batch as the API shows it: with `page_matches`, what each scanned
    /// page was recognised as, and without `page_checks`, whose meaning is in
    /// `findings`.
    pub fn to_json(&self) -> serde_json::Value {
        let mut value = serde_json::to_value(self).unwrap_or_default();
        if let Some(fields) = value.as_object_mut() {
            fields.remove("page_checks");
        }
        value["page_matches"] =
            serde_json::to_value(page_matches(&self.template_scores)).unwrap_or_default();
        value
    }
}

/// What the Scans page needs: the batches and the limits for uploads.
pub fn list_json(batches: &[ScanBatch]) -> serde_json::Value {
    serde_json::json!({
        "batches": batches.iter().map(ScanBatch::to_json).collect::<Vec<_>>(),
        "max_file_bytes": MAX_SCAN_BYTES,
        "max_pages": MAX_SCAN_PAGES,
    })
}

/// Which size of page picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSize {
    Small,
    Large,
}

impl PageSize {
    fn name(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Large => "large",
        }
    }

    fn edge(self) -> f64 {
        match self {
            Self::Small => SMALL_EDGE,
            Self::Large => LARGE_EDGE,
        }
    }
}

/// One lock for every change to a scan record: records are read, changed and written whole.
static COORDINATOR: Mutex<()> = Mutex::new(());

pub(crate) fn coordinate() -> MutexGuard<'static, ()> {
    COORDINATOR.lock().unwrap_or_else(|e| e.into_inner())
}

fn assignments_dir(course: &Course) -> PathBuf {
    course.root().join(".gradercraft/assignments")
}

/// Ids become folder names, so only the plain ones are used.
fn simple(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn require_assignment(course: &Course, assignment_id: &str) -> Result<(), ScanError> {
    let found = simple(assignment_id)
        && course.read(|db| {
            Ok(db
                .query_row(
                    "SELECT 1 FROM assignments WHERE id=?1",
                    [assignment_id],
                    |_| Ok(()),
                )
                .optional()?
                .is_some())
        })?;
    if found {
        Ok(())
    } else {
        Err(ScanError::NotFound("Assignment not found.".into()))
    }
}

fn scans_root(course: &Course, assignment_id: &str) -> PathBuf {
    assignments_dir(course)
        .join(assignment_id)
        .join(".gradercraft/scans")
}

/// The folder of a batch. A batch id from a URL never becomes an arbitrary
/// path: it must be a UUID in its usual spelling.
fn directory(course: &Course, assignment_id: &str, batch_id: &str) -> Result<PathBuf, ScanError> {
    match uuid::Uuid::parse_str(batch_id) {
        Ok(id) if id.to_string() == batch_id => {
            Ok(scans_root(course, assignment_id).join(batch_id))
        }
        _ => Err(not_found()),
    }
}

fn read_batch(path: &Path) -> Result<ScanBatch, ScanError> {
    let text = std::fs::read_to_string(path)?;
    serde_json::from_str(&text).map_err(|e| {
        ScanError::Failed(format!(
            "A scan record could not be read ({}): {e}",
            path.display()
        ))
    })
}

fn list_batches(course: &Course, assignment_id: &str) -> Result<Vec<ScanBatch>, ScanError> {
    let mut found = Vec::new();
    if !simple(assignment_id) {
        return Ok(found);
    }
    let entries = match std::fs::read_dir(scans_root(course, assignment_id)) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(found),
        Err(e) => return Err(e.into()),
    };
    for entry in entries {
        let path = entry?.path().join("batch.json");
        if path.is_file() {
            found.push(read_batch(&path)?);
        }
    }
    found.sort_by(|a, b| (&a.created_at, &a.id).cmp(&(&b.created_at, &b.id)));
    Ok(found)
}

fn get_batch(course: &Course, assignment_id: &str, batch_id: &str) -> Result<ScanBatch, ScanError> {
    let path = directory(course, assignment_id, batch_id)?.join("batch.json");
    if !path.is_file() {
        return Err(not_found());
    }
    read_batch(&path)
}

/// Write a record whole, through a temporary file, so a crash leaves the
/// old record or the new one.
fn save_batch(course: &Course, assignment_id: &str, batch: &ScanBatch) -> Result<(), ScanError> {
    let folder = directory(course, assignment_id, &batch.id)?;
    std::fs::create_dir_all(&folder)?;
    let temporary = folder.join("batch.tmp");
    let json = serde_json::to_vec(batch)
        .map_err(|e| ScanError::Failed(format!("A scan record could not be written: {e}")))?;
    std::fs::write(&temporary, json)?;
    std::fs::rename(&temporary, folder.join("batch.json"))?;
    Ok(())
}

/// A change to a record: its revision goes up by one and it is written.
fn save_changed(
    course: &Course,
    assignment_id: &str,
    batch: &mut ScanBatch,
) -> Result<(), ScanError> {
    batch.revision += 1;
    save_batch(course, assignment_id, batch)
}

pub fn list(course: &Course, assignment_id: &str) -> Result<Vec<ScanBatch>, ScanError> {
    let _guard = coordinate();
    require_assignment(course, assignment_id)?;
    list_batches(course, assignment_id)
}

/// Check the assignment exists: a 404 `Assignment not found.` if not.
pub fn get_assignment(course: &Course, assignment_id: &str) -> Result<(), ScanError> {
    require_assignment(course, assignment_id)
}

pub fn get(course: &Course, assignment_id: &str, batch_id: &str) -> Result<ScanBatch, ScanError> {
    require_assignment(course, assignment_id)?;
    get_batch(course, assignment_id, batch_id)
}

/// Whether the assignment has any scan, removed ones too: it then counts as
/// started.
pub fn has_batches(course: &Course, assignment_id: &str) -> Result<bool, ScanError> {
    Ok(!list_batches(course, assignment_id)?.is_empty())
}

/// Whether a scan of the assignment is queued or processing.
pub fn is_processing(course: &Course, assignment_id: &str) -> Result<bool, ScanError> {
    Ok(list_batches(course, assignment_id)?
        .iter()
        .any(|batch| matches!(batch.status, ScanStatus::Queued | ScanStatus::Processing)))
}

/// A PDF being received: written to a temporary file in the course's
/// assignments folder while its size and hash are counted. The file goes
/// when this is dropped, unless [`accept`] moved it into a batch.
pub struct ScanUpload {
    path: PathBuf,
    file: Option<std::fs::File>,
    size: u64,
    limit: u64,
    hasher: Sha256,
    keep: bool,
}

impl ScanUpload {
    pub fn new(course: &Course) -> Result<Self, ScanError> {
        let folder = assignments_dir(course);
        std::fs::create_dir_all(&folder)?;
        let path = folder.join(format!(".upload-{}", uuid::Uuid::new_v4().simple()));
        let file = std::fs::File::create(&path)?;
        Ok(Self {
            path,
            file: Some(file),
            size: 0,
            limit: MAX_SCAN_BYTES,
            hasher: Sha256::new(),
            keep: false,
        })
    }

    /// Refuse a PDF over `limit` bytes instead of [`MAX_SCAN_BYTES`].
    pub fn with_limit(mut self, limit: u64) -> Self {
        self.limit = limit;
        self
    }

    /// Add the next chunk of the body. Refuses a PDF over [`MAX_SCAN_BYTES`].
    pub fn write(&mut self, chunk: &[u8]) -> Result<(), ScanError> {
        self.size += chunk.len() as u64;
        if self.size > self.limit {
            return Err(ScanError::TooLarge(
                "This PDF exceeds the 250 MB limit. Split it into smaller files.".into(),
            ));
        }
        self.hasher.update(chunk);
        if let Some(file) = self.file.as_mut() {
            file.write_all(chunk)?;
        }
        Ok(())
    }

    /// Everything arrived: the hash of the content, as hex.
    pub fn finish(&mut self) -> Result<String, ScanError> {
        if let Some(file) = self.file.take() {
            file.sync_all()?;
        }
        let digest = self.hasher.clone().finalize();
        Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
    }
}

impl Drop for ScanUpload {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// What reading a PDF said, for the teacher: `Could not open this scan. ...`.
fn open_refused(reason: &str) -> ScanError {
    ScanError::Invalid(format!("Could not open this scan. {reason}"))
}

/// A PDF checked and ready to become a batch.
struct Received {
    upload: ScanUpload,
    digest: String,
    page_count: usize,
}

/// Check that a received PDF can be a scan.
fn check_upload(mut upload: ScanUpload) -> Result<Received, ScanError> {
    let digest = upload.finish()?;
    let count = {
        let bytes = std::fs::read(&upload.path)?;
        match PdfDocument::open(bytes) {
            Ok(document) => document.page_count(),
            Err(PdfError::Encrypted) => return Err(open_refused("Upload an unlocked PDF.")),
            Err(e) => return Err(open_refused(&e.to_string())),
        }
    };
    if !(1..=MAX_SCAN_PAGES).contains(&count) {
        return Err(open_refused("Upload a PDF with 1 to 3,000 pages."));
    }
    Ok(Received {
        upload,
        digest,
        page_count: count,
    })
}

/// Check a received PDF and add it to the assignment as a new batch, or
/// return the batch already holding the same content. A new scan starts
/// splitting on its own when the assignment says how many pages a student
/// has: the job to run.
pub fn accept(
    course: &Course,
    assignment_id: &str,
    upload: ScanUpload,
    filename: &str,
) -> Result<(ScanBatch, Option<ScanJob>), ScanError> {
    let received = check_upload(upload)?;
    let _guard = coordinate();
    let batch = add_batch(course, assignment_id, received, filename)?;
    split::start_split(course, assignment_id, batch)
}

/// Keep a checked PDF as a batch; called under the lock.
fn add_batch(
    course: &Course,
    assignment_id: &str,
    received: Received,
    filename: &str,
) -> Result<ScanBatch, ScanError> {
    let Received {
        mut upload,
        digest,
        page_count,
    } = received;
    require_assignment(course, assignment_id)?;
    if let Some(found) = list_batches(course, assignment_id)?
        .into_iter()
        .find(|batch| batch.sha256 == digest)
    {
        return Ok(found);
    }
    let batch = ScanBatch {
        id: uuid::Uuid::new_v4().to_string(),
        filename: filename.to_string(),
        sha256: digest,
        page_count,
        created_at: crate::registry::utc_now_iso(),
        status: ScanStatus::Uploaded,
        revision: 1,
        mode: ScanMode::Fixed,
        pages_per_submission: None,
        groups: Vec::new(),
        excluded_pages: Vec::new(),
        findings: Vec::new(),
        message: default_message(),
        started: false,
        assignment_version: None,
        template_scores: BTreeMap::new(),
        page_checks: BTreeMap::new(),
        undo_arrangements: Vec::new(),
    };
    let folder = directory(course, assignment_id, &batch.id)?;
    std::fs::create_dir_all(&folder)?;
    std::fs::rename(&upload.path, folder.join("original.pdf"))?;
    upload.keep = true;
    save_batch(course, assignment_id, &batch)?;
    Ok(batch)
}

/// The batch and the path of its original PDF.
pub fn original(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
) -> Result<(ScanBatch, PathBuf), ScanError> {
    let batch = get(course, assignment_id, batch_id)?;
    let path = directory(course, assignment_id, batch_id)?.join("original.pdf");
    if !path.is_file() {
        return Err(not_found());
    }
    Ok((batch, path))
}

/// A picture of page `page_number` (from 1), cached in the batch's folder.
pub fn page_png(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
    page_number: i64,
    size: PageSize,
) -> Result<Vec<u8>, ScanError> {
    let batch = get(course, assignment_id, batch_id)?;
    if page_number < 1 || page_number as usize > batch.page_count {
        return Err(ScanError::NotFound("Scan page not found.".into()));
    }
    let folder = directory(course, assignment_id, batch_id)?;
    let cache = folder
        .join("thumbnails")
        .join(format!("{page_number}-{}.png", size.name()));
    if let Ok(bytes) = std::fs::read(&cache) {
        return Ok(bytes);
    }
    let failed = |e: PdfError| ScanError::Failed(format!("Could not draw this scan page. {e}"));
    let document =
        PdfDocument::open(std::fs::read(folder.join("original.pdf"))?).map_err(failed)?;
    let index = page_number as usize - 1;
    // The longest side comes out at the size's edge: pick the resolution
    // from the page's size in points.
    let (width, height) = document.page_pixels(index, 72).map_err(failed)?;
    let dpi = (size.edge() * 72.0 / width.max(height) as f64)
        .round()
        .clamp(1.0, 600.0) as u32;
    let png = document
        .render_page(index, dpi)
        .and_then(|page| page.to_png())
        .map_err(failed)?;
    // A cache that cannot be written only costs drawing the page again.
    if let Some(parent) = cache.parent() {
        let _ = std::fs::create_dir_all(parent);
        let temporary = parent.join(format!(".{}.tmp", uuid::Uuid::new_v4().simple()));
        if std::fs::write(&temporary, &png).is_ok() && std::fs::rename(&temporary, &cache).is_err()
        {
            let _ = std::fs::remove_file(&temporary);
        }
    }
    Ok(png)
}

/// Take a scan off the assignment's intake. Its original PDF stays, and
/// [`restore`] puts it back.
pub fn remove(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
    expected_revision: i64,
) -> Result<ScanBatch, ScanError> {
    let _guard = coordinate();
    let mut batch = get(course, assignment_id, batch_id)?;
    if batch.revision != expected_revision {
        return Err(ScanError::Conflict(
            "This scan changed. Reload it before removing.".into(),
        ));
    }
    if batch.status.busy() {
        return Err(ScanError::Conflict(
            "Wait for processing to finish before removing this scan.".into(),
        ));
    }
    batch.status = ScanStatus::Removed;
    batch.message =
        "Scan removed from intake. Its original PDF is preserved and can be restored.".into();
    save_changed(course, assignment_id, &mut batch)?;
    Ok(batch)
}

/// Put a removed scan back where it was.
pub fn restore(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
    expected_revision: i64,
) -> Result<ScanBatch, ScanError> {
    let _guard = coordinate();
    let mut batch = get(course, assignment_id, batch_id)?;
    if batch.status != ScanStatus::Removed || batch.revision != expected_revision {
        return Err(ScanError::Conflict(
            "This scan changed. Reload it before restoring.".into(),
        ));
    }
    if batch.started {
        let unfinished: Vec<&ScanGroup> = batch
            .groups
            .iter()
            .filter(|group| group.submission_id.is_none())
            .collect();
        batch.status = if unfinished.is_empty() {
            ScanStatus::Ready
        } else if unfinished
            .iter()
            .all(|group| group.removed_submission.is_some())
        {
            ScanStatus::Review
        } else {
            ScanStatus::Failed
        };
        batch.message = "Scan restored. Existing submissions are preserved; unfinished submissions can be retried.".into();
    } else {
        batch.status = if batch.groups.is_empty() {
            ScanStatus::Uploaded
        } else {
            ScanStatus::Review
        };
        batch.message = "Scan restored. Review its page groups before processing.".into();
    }
    save_changed(course, assignment_id, &mut batch)?;
    Ok(batch)
}

/// The name of a paper's working folder and of its submission's source key.
fn paper_key(batch: &ScanBatch, group: &ScanGroup) -> String {
    format!("scan-{}-{}", batch.id, group.key)
}

/// Forget the submissions made from `source_keys`, with their grades,
/// answers and requests, and the removed ones kept for Undo.
fn forget_submissions(
    db: &Connection,
    assignment_id: &str,
    source_keys: &[String],
) -> Result<(), CourseError> {
    for key in source_keys {
        let id: Option<i64> = db
            .query_row(
                "SELECT id FROM submissions WHERE assignment_id=?1 AND source_key=?2",
                (assignment_id, key),
                |row| row.get(0),
            )
            .optional()?;
        let Some(id) = id else { continue };
        for table in [
            "recuts",
            "feedback_jobs",
            "answers",
            "change_requests",
            "student_suggestions",
            "regrade_requests",
        ] {
            db.execute(
                &format!("DELETE FROM {table} WHERE assignment_id=?1 AND submission_id=?2"),
                (assignment_id, id),
            )?;
        }
        db.execute(
            "DELETE FROM submissions WHERE assignment_id=?1 AND id=?2",
            (assignment_id, id),
        )?;
        submission_event(db, assignment_id, id)?;
    }
    for key in source_keys {
        db.execute(
            "DELETE FROM removed_submissions WHERE assignment_id=?1 AND source_key=?2",
            (assignment_id, key),
        )?;
    }
    Ok(())
}

const DELETE_FAILED: &str = "Could not delete this scan. Check server storage and try again.";

/// Delete a scan: its original, its working files and the submissions made
/// from it. If any step fails, what moved is put back.
pub fn delete(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
    expected_revision: i64,
) -> Result<(), ScanError> {
    let deleted = {
        let _guard = coordinate();
        let batch = get(course, assignment_id, batch_id)?;
        if batch.revision != expected_revision {
            return Err(ScanError::Conflict(
                "This scan changed. Reload it before deleting.".into(),
            ));
        }
        if batch.status.busy() {
            return Err(ScanError::Conflict(
                "Wait for this scan to finish processing before deleting it.".into(),
            ));
        }
        let submissions = assignments_dir(course)
            .join(assignment_id)
            .join("submissions");
        let keys: Vec<String> = batch
            .groups
            .iter()
            .map(|group| paper_key(&batch, group))
            .collect();
        let deleted = assignments_dir(course)
            .join(format!(".deleted-scan-{}", uuid::Uuid::new_v4().simple()));
        let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
        let attempt = (|| -> Result<(), ScanError> {
            std::fs::create_dir(&deleted)?;
            for key in &keys {
                let path = submissions.join(key);
                if path.exists() {
                    let target = deleted.join(key);
                    std::fs::rename(&path, &target)?;
                    moved.push((path, target));
                }
            }
            // The scan leaves its folder under the lock, before another
            // upload or job can look at it.
            let source = directory(course, assignment_id, batch_id)?;
            let target = deleted.join("scan");
            std::fs::rename(&source, &target)?;
            moved.push((source, target));
            course.write(|db| {
                forget_submissions(db, assignment_id, &keys)?;
                Ok(())
            })?;
            Ok(())
        })();
        if let Err(e) = attempt {
            for (source, target) in moved.iter().rev() {
                let _ = std::fs::rename(target, source);
            }
            let _ = std::fs::remove_dir(&deleted);
            // A database that cannot be written says so; a folder that
            // cannot be moved gets the storage message.
            return Err(match e {
                ScanError::Course(e) => ScanError::Course(e),
                _ => ScanError::Failed(DELETE_FAILED.into()),
            });
        }
        deleted
    };
    // The files are gone from the course; clearing them away is best effort.
    let _ = std::fs::remove_dir_all(deleted);
    Ok(())
}

/// At the start: a scan that was being checked or processed when the server
/// stopped did not finish; it can be retried.
pub fn recover(course: &Course) -> Result<(), ScanError> {
    let _guard = coordinate();
    let ids: Vec<String> = course.read(|db| {
        let mut statement = db.prepare("SELECT id FROM assignments")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<Result<Vec<String>, _>>()?)
    })?;
    for id in ids.iter().filter(|id| simple(id)) {
        for mut batch in list_batches(course, id)? {
            if batch.status.busy() {
                batch.status = ScanStatus::Failed;
                batch.message = "Processing was interrupted. Retry to continue; completed submissions are preserved.".into();
                save_changed(course, id, &mut batch)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod pipeline_tests;
