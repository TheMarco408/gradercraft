//! Moving pages between papers that are already submissions.
//!
//! Each changed paper's PDF is made again from the original scan, and only
//! the answers whose printed page now comes from another scanned page are
//! cut again. An answer already graded keeps its grade and is flagged until
//! someone saves it again.

use super::checks::report;
use super::jobs::{ScanJob, page_turns};
use super::split::check_plan;
use super::{
    PageSelection, SavedArrangement, ScanBatch, ScanError, ScanGroup, ScanStatus, coordinate,
    directory, get, save_changed,
};
use crate::course::{Course, CourseError};
use crate::crop::Regions;
use crate::page_match::{PageLookup, printed_page};
use crate::pdf::PageSource;
use crate::submissions::{
    self, PaperBoxes, SubmissionDocument, SubmissionError,
    paper_boxes::{self, Source},
    submission_event,
};
use crate::template::{add_asset, stored_outline};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How many page moves can be undone.
const UNDO_LIMIT: usize = 20;

#[derive(Debug, Clone, Deserialize)]
pub struct ArrangeGroup {
    pub key: String,
    pub pages: Vec<PageSelection>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArrangeScan {
    pub expected_revision: i64,
    pub groups: Vec<ArrangeGroup>,
    #[serde(default)]
    pub excluded_pages: Vec<u32>,
}

/// A scan whose submissions are all made, at the revision the page was
/// drawn from. A paper taken off leaves a group without a submission.
fn processed(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
    expected_revision: i64,
) -> Result<ScanBatch, ScanError> {
    let batch = get(course, assignment_id, batch_id)?;
    if batch.revision != expected_revision {
        return Err(ScanError::Conflict(
            "This scan changed. Reload it before moving pages.".into(),
        ));
    }
    if !matches!(batch.status, ScanStatus::Ready | ScanStatus::Review)
        || !batch.started
        || batch
            .groups
            .iter()
            .any(|group| group.submission_id.is_none() && group.removed_submission.is_none())
    {
        return Err(ScanError::Conflict(
            "Pages can be moved here once every submission from this scan is created.".into(),
        ));
    }
    Ok(batch)
}

/// Move a processed scan's pages to how the teacher arranged them.
pub fn arrange(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
    request: &ArrangeScan,
) -> Result<(ScanBatch, ScanJob), ScanError> {
    let _guard = coordinate();
    let mut batch = processed(course, assignment_id, batch_id, request.expected_revision)?;
    let previous = SavedArrangement {
        groups: batch
            .groups
            .iter()
            .map(|group| (group.key.clone(), group.pages.clone()))
            .collect(),
        excluded_pages: batch.excluded_pages.clone(),
    };
    let groups = request
        .groups
        .iter()
        .map(|group| (group.key.clone(), group.pages.clone()))
        .collect();
    let flagged = apply(
        course,
        assignment_id,
        &mut batch,
        &groups,
        &request.excluded_pages,
    )?;
    if previous.groups.len() == batch.groups.len() {
        batch.undo_arrangements.push(previous);
        let extra = batch.undo_arrangements.len().saturating_sub(UNDO_LIMIT);
        batch.undo_arrangements.drain(..extra);
    } else {
        // A removed paper's pages all moved on, so its group is gone:
        // earlier arrangements named it and cannot be put back.
        batch.undo_arrangements.clear();
    }
    finish(course, assignment_id, batch, flagged, "Pages moved.")
}

/// Put the arrangement before the last page move back.
pub fn undo(
    course: &Course,
    assignment_id: &str,
    batch_id: &str,
    expected_revision: i64,
) -> Result<(ScanBatch, ScanJob), ScanError> {
    let _guard = coordinate();
    let mut batch = processed(course, assignment_id, batch_id, expected_revision)?;
    let Some(previous) = batch.undo_arrangements.pop() else {
        return Err(ScanError::Conflict("There is no page move to undo.".into()));
    };
    if !previous
        .groups
        .keys()
        .all(|key| batch.groups.iter().any(|group| group.key == *key))
    {
        return Err(ScanError::Conflict(
            "That page move cannot be undone any more.".into(),
        ));
    }
    let flagged = apply(
        course,
        assignment_id,
        &mut batch,
        &previous.groups,
        &previous.excluded_pages,
    )?;
    finish(course, assignment_id, batch, flagged, "Page move undone.")
}

fn finish(
    course: &Course,
    assignment_id: &str,
    mut batch: ScanBatch,
    flagged: usize,
    done: &str,
) -> Result<(ScanBatch, ScanJob), ScanError> {
    let check = match flagged {
        0 => String::new(),
        1 => " 1 graded answer to check in Review grades.".into(),
        n => format!(" {n} graded answers to check in Review grades."),
    };
    batch.message = format!("{done} Changed answers are being cut again.{check}");
    save_changed(course, assignment_id, &mut batch)?;
    Ok((batch, ScanJob::recut(assignment_id)))
}

/// Printed pages that come from another scanned page (or from none) than
/// before, by the crop's own rule.
fn changed_pages(
    before: (&[PageSelection], &PageLookup),
    after: (&[PageSelection], &PageLookup),
    template_pages: usize,
) -> BTreeSet<i64> {
    let source = |(pages, lookup): (&[PageSelection], &PageLookup), printed: i64| {
        lookup
            .pdf_page(printed)
            .and_then(|page| pages.get(page - 1).cloned())
    };
    (1..=template_pages as i64)
        .filter(|&printed| source(before, printed) != source(after, printed))
        .collect()
}

/// What one submission becomes after a move.
struct PaperMove {
    submission_id: i64,
    source_pdf: String,
    printed_pages: Vec<u32>,
    extra_pages: Vec<i64>,
    /// Questions to cut again.
    questions: BTreeSet<String>,
    /// Those whose picture shows something else now: graded ones are to be
    /// checked.
    flagged: BTreeSet<String>,
    /// The paper's own boxes, on their new pages.
    boxes: Option<PaperBoxes>,
    /// Whether the name or ID box is on one.
    identity: bool,
}

/// Arrange the batch's pages as `groups` (a group's key and its new pages).
/// Returns how many graded answers need a check.
fn apply(
    course: &Course,
    assignment_id: &str,
    batch: &mut ScanBatch,
    groups: &BTreeMap<String, Vec<PageSelection>>,
    excluded: &[u32],
) -> Result<usize, ScanError> {
    let known = groups
        .keys()
        .all(|key| batch.groups.iter().any(|group| group.key == *key));
    // Only the group of a paper taken off may be left out.
    let complete = batch
        .groups
        .iter()
        .all(|group| group.submission_id.is_none() || groups.contains_key(&group.key));
    if !known || !complete {
        return Err(ScanError::Invalid(
            "After processing, pages can only move between this scan's submissions.".into(),
        ));
    }
    if groups.values().any(Vec::is_empty) {
        return Err(ScanError::Invalid(
            "Each submission needs at least one page. To drop a submission, delete it on the Submissions page.".into(),
        ));
    }
    check_plan(batch.page_count, groups.values(), excluded)?;
    let changed: Vec<(&ScanGroup, &Vec<PageSelection>, i64)> = batch
        .groups
        .iter()
        .filter_map(|group| {
            let pages = groups.get(&group.key)?;
            let submission = group.submission_id?;
            (*pages != group.pages).then_some((group, pages, submission))
        })
        .collect();
    let mut moves = Vec::new();
    if !changed.is_empty() {
        let versions: HashMap<i64, String> = course.read(|db| {
            let mut statement = db.prepare(
                "SELECT id, coalesce(version, '') FROM submissions WHERE assignment_id=?1",
            )?;
            let rows =
                statement.query_map([assignment_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })?;
        let original = directory(course, assignment_id, &batch.id)?.join("original.pdf");
        let source = PageSource::open(&std::fs::read(original)?)
            .map_err(|e| ScanError::Failed(e.to_string()))?;
        for (group, pages, submission_id) in changed {
            let version = versions.get(&submission_id).ok_or_else(|| {
                ScanError::Conflict(
                    "A submission from this scan was deleted. Reload the page.".into(),
                )
            })?;
            let (_, regions) = stored_outline(course, assignment_id, version)
                .map_err(SubmissionError::from)?
                .ok_or_else(|| {
                    ScanError::Invalid(
                        "This submission's version has no outline, so its answers cannot be cut."
                            .into(),
                    )
                })?;
            let regions = Regions::from_json(&regions);
            let lookup = |pages: &[PageSelection]| {
                let printed: Vec<Option<u32>> = pages
                    .iter()
                    .map(|page| printed_page(page.number, version, &batch.template_scores))
                    .collect();
                PageLookup::new(&printed, pages.len(), regions.pages)
            };
            let (before, after) = (lookup(&group.pages), lookup(pages));
            let changed = changed_pages((&group.pages, &before), (pages, &after), regions.pages);
            let moved = ScanGroup {
                pages: pages.clone(),
                ..group.clone()
            };
            let pdf = source
                .write(&page_turns(&moved))
                .map_err(|e| ScanError::Failed(e.to_string()))?;
            let paper = submissions::document(course, assignment_id, submission_id)?;
            let before = paper.paper_boxes;
            // A box drawn on this paper follows its page to where that is now.
            let boxes = before.as_ref().map(|boxes| {
                boxes.on_moved_pages(|page| {
                    let old = group.pages.get(usize::try_from(page - 1).ok()?)?;
                    let place = pages.iter().position(|page| page == old)?;
                    Some(place as i64 + 1)
                })
            });
            let (mut questions, mut flagged) = (BTreeSet::new(), BTreeSet::new());
            for question in &paper.questions {
                let id = &question.question_id;
                let was = paper_boxes::source(before.as_ref(), id);
                let now = paper_boxes::source(boxes.as_ref(), id);
                let (cut, look) = match (&was, &now) {
                    (Source::Printed, Source::Printed) => {
                        let moved = regions.questions.iter().any(|(of, boxes)| {
                            of == id && boxes.iter().any(|b| changed.contains(&b.page))
                        });
                        (moved, moved)
                    }
                    // The same boxes on renumbered pages show the same.
                    (Source::Own(was), Source::Own(now)) => (true, was.len() != now.len()),
                    _ => (true, true),
                };
                if cut {
                    questions.insert(id.clone());
                }
                if look {
                    flagged.insert(id.clone());
                }
            }
            moves.push(PaperMove {
                submission_id,
                source_pdf: add_asset(course, &pdf, "pdf").map_err(SubmissionError::from)?,
                printed_pages: after.printed_pages(),
                extra_pages: after
                    .extra_pages(regions.pages)
                    .into_iter()
                    .map(|page| page as i64)
                    .collect(),
                questions,
                flagged,
                identity: [&regions.name, &regions.student_id]
                    .into_iter()
                    .flatten()
                    .any(|b| changed.contains(&b.page))
                    || boxes.is_some(),
                boxes,
            });
        }
    }
    let flagged = save_moves(course, assignment_id, &moves)?;
    batch.groups.retain(|group| groups.contains_key(&group.key));
    for group in &mut batch.groups {
        group.pages = groups[&group.key].clone();
    }
    batch.excluded_pages = excluded.to_vec();
    batch.findings = report(batch);
    if batch
        .groups
        .iter()
        .all(|group| group.submission_id.is_some())
    {
        // The last loose pages found a paper or were left out.
        batch.status = ScanStatus::Ready;
    }
    Ok(flagged)
}

/// Add answers to cut again to a paper's entry in the queue.
pub(crate) fn queue_recut(
    db: &rusqlite::Connection,
    assignment_id: &str,
    submission_id: i64,
    questions: &BTreeSet<String>,
    identity: bool,
) -> Result<(), CourseError> {
    let queued: Option<(String, bool)> = db
        .query_row(
            "SELECT questions, identity FROM recuts
             WHERE assignment_id=?1 AND submission_id=?2 AND status != 'done'",
            (assignment_id, submission_id),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let corrupt = |e: serde_json::Error| CourseError::Corrupt(e.to_string());
    let mut every = questions.clone();
    let mut either = identity;
    if let Some((questions, identity)) = queued {
        every.extend(serde_json::from_str::<Vec<String>>(&questions).map_err(corrupt)?);
        either |= identity;
    }
    db.execute(
        "INSERT INTO recuts VALUES (?1, ?2, ?3, ?4, 'pending', NULL)
         ON CONFLICT(assignment_id, submission_id) DO UPDATE SET
         questions=excluded.questions, identity=excluded.identity, status='pending', error=NULL",
        (
            assignment_id,
            submission_id,
            serde_json::to_string(&every).map_err(corrupt)?,
            either,
        ),
    )?;
    Ok(())
}

/// Give each moved paper its new PDF, queue what to cut again and flag the
/// graded answers among it, all in one transaction.
fn save_moves(
    course: &Course,
    assignment_id: &str,
    moves: &[PaperMove],
) -> Result<usize, ScanError> {
    if moves.is_empty() {
        return Ok(0);
    }
    let corrupt = |e: serde_json::Error| CourseError::Corrupt(e.to_string());
    Ok(course.write(|db| {
        let mut flagged = 0;
        for paper in moves {
            let key = (assignment_id, paper.submission_id);
            let original: String = db.query_row(
                "SELECT original FROM submissions WHERE assignment_id=?1 AND id=?2",
                key,
                |row| row.get(0),
            )?;
            let mut original: SubmissionDocument =
                serde_json::from_str(&original).map_err(corrupt)?;
            original.source_pdf = paper.source_pdf.clone();
            original.printed_pages = paper.printed_pages.clone();
            original.extra_pages = paper.extra_pages.clone();
            original.paper_boxes = paper.boxes.clone();
            db.execute(
                "UPDATE submissions SET original=?3 WHERE assignment_id=?1 AND id=?2",
                (
                    assignment_id,
                    paper.submission_id,
                    serde_json::to_string(&original).map_err(corrupt)?,
                ),
            )?;
            if !paper.questions.is_empty() || paper.identity {
                queue_recut(
                    db,
                    assignment_id,
                    paper.submission_id,
                    &paper.questions,
                    paper.identity,
                )?;
            }
            for question in &paper.flagged {
                flagged += db.execute(
                    "UPDATE answers SET value=json_set(value, '$.page_changed', json('true'))
                     WHERE assignment_id=?1 AND submission_id=?2 AND question_id=?3
                     AND json_extract(value, '$.points_awarded') IS NOT NULL",
                    (assignment_id, paper.submission_id, question),
                )?;
            }
            submission_event(db, assignment_id, paper.submission_id)?;
        }
        Ok(flagged)
    })?)
}
