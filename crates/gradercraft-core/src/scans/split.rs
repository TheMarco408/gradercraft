//! Separating a scan into papers and reviewing the split, before any
//! submission is made. The slow parts run in the background: these return
//! the [`ScanJob`] to start.

use super::checks::report;
use super::jobs::ScanJob;
use super::{MAX_SCAN_PAGES, PageSelection};
use super::{
    Received, ScanBatch, ScanError, ScanGroup, ScanMode, ScanStatus, ScanStudent, ScanUpload,
    add_batch, check_upload, coordinate, get, list_batches, save_changed,
};
use crate::course::Course;
use crate::crop::{check_has_no_paper, crop_inputs};
use crate::page_match::{check_group, submission_warnings};
use crate::scan_setup;
use crate::submissions::SubmissionError;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

/// A version named on purpose: no version and "" both mean none.
pub(super) fn named(version: &Option<String>) -> Option<&str> {
    version.as_deref().filter(|version| !version.is_empty())
}

/// Start splitting a scan just added by the assignment's pages per student,
/// or say why it waits. Called under the lock.
pub(super) fn start_split(
    course: &Course,
    assignment_id: &str,
    mut batch: ScanBatch,
) -> Result<(ScanBatch, Option<ScanJob>), ScanError> {
    if batch.status != ScanStatus::Uploaded
        || batch.started
        || !batch.groups.is_empty()
        || batch.revision != 1
    {
        return Ok((batch, None));
    }
    // A plan that cannot be made leaves the scan for the teacher to split.
    let Ok(plan) = scan_setup::split_plan(course, assignment_id) else {
        return Ok((batch, None));
    };
    let Some(pages) = plan.pages else {
        if !plan.reason.is_empty() {
            batch.message = format!("{} Choose how to separate this scan.", plan.reason);
            save_changed(course, assignment_id, &mut batch)?;
        }
        return Ok((batch, None));
    };
    batch.mode = ScanMode::Printed;
    batch.pages_per_submission = u32::try_from(pages).ok();
    batch.status = ScanStatus::Checking;
    batch.message = format!(
        "Splitting where each paper starts: this assignment prints on {} per student.",
        pages_text(pages as usize)
    );
    save_changed(course, assignment_id, &mut batch)?;
    let job = ScanJob::analyze(assignment_id, &batch);
    Ok((batch, Some(job)))
}

pub(super) fn pages_text(count: usize) -> String {
    if count == 1 {
        "1 page".into()
    } else {
        format!("{count} pages")
    }
}

/// How the student of a paper is known.
#[derive(Debug, Clone, Copy)]
pub enum Whose<'a> {
    /// The student ID a person chose.
    Chosen(&'a str),
    /// The student ID found by name; a person has to confirm it.
    Matched(&'a str),
    /// The paper is read to say whose it is.
    Unknown,
}

/// What a person says about one paper they add.
#[derive(Debug, Clone, Copy, Default)]
pub struct PaperMarks {
    /// It was turned in late.
    pub late: bool,
    /// Add it even if the chosen student already has a submission.
    pub additional: bool,
}

/// Add a PDF that is one student's whole paper, and make the submission.
///
/// Refused when the chosen or matched student already has a submission (unless
/// `marks.additional` is set) or has a paper still waiting, and when this same
/// PDF was uploaded before.
pub fn accept_paper(
    course: &Course,
    assignment_id: &str,
    upload: ScanUpload,
    filename: &str,
    whose: Whose<'_>,
    version: Option<&str>,
    marks: PaperMarks,
) -> Result<(ScanBatch, ScanJob), ScanError> {
    let student_id = match whose {
        Whose::Chosen(id) | Whose::Matched(id) => Some(id),
        Whose::Unknown => None,
    };
    let received: Received = check_upload(upload)?;
    let _guard = coordinate();
    super::require_assignment(course, assignment_id)?;
    let student: Option<ScanStudent> =
        crop_inputs(course, assignment_id, version, student_id)?.student;
    // Nothing is ever replaced: a second paper needs the person's say-so.
    if let Some(student) = student.as_ref().filter(|_| !marks.additional) {
        check_has_no_paper(course, assignment_id, student)?;
    }
    let waiting = student.is_some()
        && list_batches(course, assignment_id)?.iter().any(|batch| {
            batch.status != ScanStatus::Removed
                && batch.groups.iter().any(|group| {
                    group.submission_id.is_none()
                        && group
                            .student
                            .as_ref()
                            .is_some_and(|other| Some(other.student_id.as_str()) == student_id)
                })
        });
    if let (true, Some(student)) = (waiting, &student) {
        return Err(ScanError::Conflict(format!(
            "An upload for {} is already on the Scans page.",
            student.name
        )));
    }
    let mut batch = add_batch(course, assignment_id, received, filename)?;
    if batch.started || batch.status != ScanStatus::Uploaded || batch.revision != 1 {
        return Err(ScanError::Conflict(
            "This PDF was already uploaded. Find it on the Scans page.".into(),
        ));
    }
    batch.mode = ScanMode::Individual;
    batch.message = match &student {
        Some(student) => format!("Waiting to process the submission for {}.", student.name),
        None => "Waiting to process this submission.".into(),
    };
    batch.groups = vec![ScanGroup {
        assignment_version: version.map(str::to_string),
        student,
        student_matched: matches!(whose, Whose::Matched(_)),
        late: marks.late,
        additional: marks.additional,
        ..ScanGroup::of((1..=batch.page_count as u32).map(PageSelection::plain))
    }];
    batch.assignment_version = version.map(str::to_string);
    batch.started = true;
    batch.status = ScanStatus::Queued;
    save_changed(course, assignment_id, &mut batch)?;
    let job = ScanJob::process(assignment_id, &batch);
    Ok((batch, job))
}

/// A batch whose split may still change, at the revision the page was
/// drawn from.
fn editable(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
    expected_revision: i64,
) -> Result<ScanBatch, ScanError> {
    let batch = get(course, assignment_id, batch_id)?;
    if batch.revision != expected_revision {
        return Err(ScanError::Conflict(
            "This scan changed. Reload it before saving.".into(),
        ));
    }
    if batch.status.busy() || matches!(batch.status, ScanStatus::Ready | ScanStatus::Removed) {
        return Err(ScanError::Conflict(
            "This scan is processing or already complete.".into(),
        ));
    }
    Ok(batch)
}

/// Which way to separate a scan (the contract's `SplitMode`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitMode {
    #[default]
    Fixed,
    Printed,
    Individual,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnalyzeScan {
    pub expected_revision: i64,
    #[serde(default)]
    pub mode: SplitMode,
    #[serde(default)]
    pub pages_per_submission: Option<u32>,
}

/// Separate a scan (again) the way chosen.
pub fn analyze(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
    request: &AnalyzeScan,
) -> Result<(ScanBatch, ScanJob), ScanError> {
    if request
        .pages_per_submission
        .is_some_and(|pages| pages < 1 || pages as usize > MAX_SCAN_PAGES)
    {
        return Err(ScanError::Invalid(
            "Enter 1 to 3,000 pages per submission.".into(),
        ));
    }
    let _guard = coordinate();
    let mut batch = editable(course, assignment_id, batch_id, request.expected_revision)?;
    if batch.started {
        return Err(ScanError::Conflict(
            "Submissions have already been created from this split. Upload a corrected scan instead.".into(),
        ));
    }
    if request.mode != SplitMode::Individual && request.pages_per_submission.is_none() {
        return Err(ScanError::Invalid(
            "Enter the number of scanned pages per submission.".into(),
        ));
    }
    batch.mode = match request.mode {
        SplitMode::Fixed => ScanMode::Fixed,
        SplitMode::Printed => ScanMode::Printed,
        SplitMode::Individual => ScanMode::Individual,
    };
    batch.pages_per_submission = request.pages_per_submission;
    batch.status = ScanStatus::Checking;
    batch.message = "Waiting to check this scan.".into();
    save_changed(course, assignment_id, &mut batch)?;
    let job = ScanJob::analyze(assignment_id, &batch);
    Ok((batch, job))
}

/// Every page of the scan must be there once, in a group or left out.
pub(super) fn check_plan<'a>(
    page_count: usize,
    groups: impl IntoIterator<Item = &'a Vec<PageSelection>>,
    excluded: &[u32],
) -> Result<(), ScanError> {
    let refuse = |message: &str| Err(ScanError::Invalid(message.into()));
    let groups: Vec<&Vec<PageSelection>> = groups.into_iter().collect();
    if groups.is_empty() || groups.iter().any(|group| group.is_empty()) {
        return refuse("Keep at least one page in each submission.");
    }
    let mut pages: Vec<u32> = groups
        .iter()
        .flat_map(|group| group.iter().map(|page| page.number))
        .chain(excluded.iter().copied())
        .collect();
    pages.sort_unstable();
    if !pages.into_iter().eq(1..=page_count as u32) {
        return refuse("Include each scan page exactly once, or mark it as excluded.");
    }
    if groups
        .iter()
        .flat_map(|group| group.iter())
        .any(|page| !matches!(page.rotation, 0 | 90 | 180 | 270))
    {
        return refuse("Page rotations must be 0, 90, 180, or 270 degrees.");
    }
    Ok(())
}

impl ScanGroup {
    /// A new group of these pages.
    pub(super) fn of(pages: impl IntoIterator<Item = PageSelection>) -> Self {
        Self {
            key: uuid::Uuid::new_v4().to_string(),
            pages: pages.into_iter().collect(),
            submission_id: None,
            scan_warnings: Vec::new(),
            error: String::new(),
            assignment_version: None,
            matched_version: None,
            student: None,
            student_matched: false,
            removed_submission: None,
            late: false,
            additional: false,
        }
    }

    pub(super) fn numbers(&self) -> Vec<u32> {
        self.pages.iter().map(|page| page.number).collect()
    }

    /// The version its answers are cut and graded by.
    pub(super) fn version<'a>(&'a self, otherwise: &'a Option<String>) -> Option<&'a str> {
        named(&self.assignment_version)
            .or_else(|| named(&self.matched_version))
            .or_else(|| named(otherwise))
    }
}

impl PageSelection {
    pub(super) fn plain(number: u32) -> Self {
        Self {
            number,
            rotation: 0,
        }
    }
}

/// Check a group's length and its pages against the printed assignment;
/// with `reorder`, put pages that are only out of order right.
pub(super) fn check_new_group(group: &mut ScanGroup, batch: &ScanBatch, reorder: bool) {
    let expected = batch.pages_per_submission.map(|pages| pages as usize);
    group.scan_warnings = submission_warnings(group.pages.len(), expected);
    let check = check_group(&group.numbers(), &batch.template_scores, expected, reorder);
    let place: HashMap<u32, usize> = check.pages.iter().copied().zip(0..).collect();
    group
        .pages
        .sort_by_key(|page| place.get(&page.number).copied().unwrap_or(usize::MAX));
    // An assignment with one version keeps it under "", shown as none.
    group.matched_version = check.version.filter(|version| !version.is_empty());
    group.scan_warnings.extend(check.warnings);
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReviewScan {
    pub expected_revision: i64,
    pub groups: Vec<Vec<PageSelection>>,
    #[serde(default)]
    pub excluded_pages: Vec<u32>,
}

/// Save how the teacher grouped the pages. A group whose pages did not
/// change keeps its record.
pub fn review(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
    request: &ReviewScan,
) -> Result<ScanBatch, ScanError> {
    let _guard = coordinate();
    let mut batch = editable(course, assignment_id, batch_id, request.expected_revision)?;
    if batch.started {
        return Err(ScanError::Conflict(
            "This split has already been processed.".into(),
        ));
    }
    check_plan(batch.page_count, &request.groups, &request.excluded_pages)?;
    let mut previous: HashMap<Vec<u32>, ScanGroup> = batch
        .groups
        .drain(..)
        .map(|group| (group.numbers(), group))
        .collect();
    let mut groups = Vec::with_capacity(request.groups.len());
    for pages in &request.groups {
        let numbers: Vec<u32> = pages.iter().map(|page| page.number).collect();
        groups.push(match previous.remove(&numbers) {
            Some(group) => ScanGroup {
                pages: pages.clone(),
                ..group
            },
            None => {
                let mut group = ScanGroup::of(pages.iter().cloned());
                check_new_group(&mut group, &batch, false);
                group
            }
        });
    }
    batch.groups = groups;
    batch.excluded_pages = request.excluded_pages.clone();
    batch.findings = report(&batch);
    batch.status = ScanStatus::Review;
    batch.message = "Split saved. Create submissions when the page groups are correct.".into();
    save_changed(course, assignment_id, &mut batch)?;
    Ok(batch)
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProcessScan {
    pub expected_revision: i64,
    #[serde(default)]
    pub acknowledge_findings: bool,
    #[serde(default)]
    pub assignment_version: Option<String>,
    #[serde(default)]
    pub group_versions: BTreeMap<String, Option<String>>,
}

/// Make the submissions of a reviewed split, or the ones still missing.
pub fn process(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
    request: &ProcessScan,
) -> Result<(ScanBatch, ScanJob), ScanError> {
    let _guard = coordinate();
    let mut batch = editable(course, assignment_id, batch_id, request.expected_revision)?;
    if batch.groups.is_empty() {
        return Err(ScanError::Invalid(
            "Check and review the scan first.".into(),
        ));
    }
    if batch.flagged() && !request.acknowledge_findings {
        return Err(ScanError::Invalid(
            "Review the scan findings before creating submissions.".into(),
        ));
    }
    if request
        .group_versions
        .keys()
        .any(|key| !batch.groups.iter().any(|group| group.key == *key))
    {
        return Err(ScanError::Invalid(
            "The page groups changed. Reload scans before choosing versions.".into(),
        ));
    }
    for group in &mut batch.groups {
        if group.submission_id.is_some() {
            continue;
        }
        if let Some(version) = request.group_versions.get(&group.key) {
            group.assignment_version = version.clone();
        }
        crop_inputs(
            course,
            assignment_id,
            group.version(&request.assignment_version),
            None,
        )?;
    }
    batch.assignment_version = request.assignment_version.clone();
    queue(
        course,
        assignment_id,
        &mut batch,
        "Waiting to process submissions. You can leave this page.",
    )?;
    let job = ScanJob::process(assignment_id, &batch);
    Ok((batch, job))
}

/// Mark a reviewed batch as waiting to become submissions.
pub(super) fn queue(
    course: &Course,
    assignment_id: &str,
    batch: &mut ScanBatch,
    message: &str,
) -> Result<(), ScanError> {
    batch.started = true;
    batch.status = ScanStatus::Queued;
    batch.message = message.into();
    save_changed(course, assignment_id, batch)
}

/// Why a checked scan stops for review, or `None` when it may go straight on
/// to create submissions.
pub(super) fn why_review(
    course: &Course,
    assignment_id: &str,
    batch: &ScanBatch,
) -> Result<Option<&'static str>, ScanError> {
    const USUAL: &str = "Review the page groups before creating submissions.";
    const FLAGGED: &str =
        "The check flagged something, so review the page groups before creating submissions.";
    if !scan_setup::skips_clean_checks(course, assignment_id)
        .map_err(|e| ScanError::Failed(e.to_string()))?
    {
        return Ok(Some(USUAL));
    }
    if batch.flagged() {
        return Ok(Some(FLAGGED));
    }
    for group in &batch.groups {
        match crop_inputs(course, assignment_id, group.version(&None), None) {
            Ok(_) => {}
            Err(SubmissionError::Course(e)) => return Err(e.into()),
            Err(_) => return Ok(Some(FLAGGED)),
        }
    }
    let unchecked: bool = course.read(|db| {
        Ok(db.query_row(
            "SELECT EXISTS (SELECT 1 FROM area_checks
             WHERE assignment_id=?1 AND status IN ('finding', 'unchecked'))",
            [assignment_id],
            |row| row.get(0),
        )?)
    })?;
    Ok(unchecked.then_some(
        "Answer areas for this assignment are not checked yet, so review the split first.",
    ))
}
