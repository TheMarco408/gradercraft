//! The slow work on scans, run one job at a time in the background: matching
//! pages to the printed assignment, cutting papers into answers, and cutting
//! answers again after boxes or pages moved.
//!
//! A job changes a scan only through its record, so a page opened later (or
//! after a restart) sees where it is.

use super::checks::{check_page, report};
use super::split::{check_new_group, pages_text, queue, why_review};
use super::{
    ScanBatch, ScanError, ScanGroup, ScanMode, ScanStatus, ScanStudent, coordinate, directory,
    get_batch, paper_key, save_changed,
};
use crate::assignments;
use crate::blank_pages::BlankPages;
use crate::choice_reading::{ChoiceReader, ChoiceReading};
use crate::course::{Course, CourseError, asset_url};
use crate::crop::{self, CropInputs, PictureSizes, Regions};
use crate::identity;
use crate::outline::outline_versions;
use crate::page_match::{
    in_parallel, nothing_recognised, printed_page, starts_by_printed_page, template_features,
    threads,
};
use crate::pdf::{PageSource, PdfDocument};
use crate::qa::parse_qa_markdown;
use crate::qa::question_types::QuestionType;
use crate::scan_setup::not_whole_number;
use crate::submissions::{
    self, MARKED_CHOICE, PaperBoxes, SubmissionDocument, SubmissionError, SubmissionQuestion,
    asset_path, paper_boxes, paper_boxes::CutPlan, refresh_feedback, submission_event,
};
use crate::template::stored_outline;
use rusqlite::OptionalExtension;
use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, OnceLock};

const JOB_FAILED: &str = "Could not finish this scan. Retry to continue, or check the server log.";
const CROP_FAILED: &str = "Could not crop this submission. Check its pages and retry.";
const RECUT_FAILED: &str = "Could not crop this submission. Check its scan, then try again.";

/// Work for the background worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanJob {
    /// Separate a scan into papers.
    Analyze {
        assignment_id: String,
        batch_id: String,
    },
    /// Make a scan's submissions.
    Process {
        assignment_id: String,
        batch_id: String,
    },
    /// Cut answers again where boxes or pages moved.
    Recut { assignment_id: String },
    /// Find the answer areas on the template a version had when it was asked.
    FindAreas {
        assignment_id: String,
        version: String,
        template: String,
    },
}

impl ScanJob {
    pub(super) fn analyze(assignment_id: &str, batch: &ScanBatch) -> Self {
        Self::Analyze {
            assignment_id: assignment_id.into(),
            batch_id: batch.id.clone(),
        }
    }

    pub(super) fn process(assignment_id: &str, batch: &ScanBatch) -> Self {
        Self::Process {
            assignment_id: assignment_id.into(),
            batch_id: batch.id.clone(),
        }
    }

    pub fn recut(assignment_id: &str) -> Self {
        Self::Recut {
            assignment_id: assignment_id.into(),
        }
    }
}

/// The course a job works on, and its link to the server.
pub struct JobContext<'a> {
    pub course: &'a Course,
    /// Called after each change, so open pages show it.
    pub changed: &'a (dyn Fn() + Sync),
    /// Whether the course is closing: the job stops at its next step.
    pub stopped: &'a (dyn Fn() -> bool + Sync),
}

/// Why a job ended early.
enum Stop {
    /// Its scan, assignment or course is gone or closing; nothing to say.
    Cancelled,
    Failed(ScanError),
}

impl<E: Into<ScanError>> From<E> for Stop {
    fn from(e: E) -> Self {
        Self::Failed(e.into())
    }
}

fn pdf_failed(e: crate::pdf::PdfError) -> ScanError {
    ScanError::Failed(e.to_string())
}

/// Run `work`, turning a crash in a PDF or image library into an error: one
/// damaged page must not end the worker.
fn guarded<T>(work: impl FnOnce() -> Result<T, Stop>) -> Result<T, Stop> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        Err(Stop::Failed(ScanError::Failed(
            "Reading a page stopped unexpectedly.".into(),
        )))
    })
}

/// Jobs left from before the course was opened.
pub fn unfinished(course: &Course) -> Result<Vec<ScanJob>, CourseError> {
    course.read(|db| {
        let mut statement =
            db.prepare("SELECT DISTINCT assignment_id FROM recuts WHERE status = 'pending'")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        Ok(rows
            .map(|id| id.map(|id| ScanJob::recut(&id)))
            .collect::<Result<_, _>>()?)
    })
}

/// Do a job to its end. What goes wrong is written where the teacher sees
/// it; the error returned is for the server's log.
pub fn run(context: &JobContext<'_>, job: &ScanJob) -> Result<(), ScanError> {
    let (assignment_id, batch_id, analyze) = match job {
        ScanJob::Recut { assignment_id } => {
            return match recut(context, assignment_id) {
                Err(Stop::Failed(e)) => Err(e),
                _ => Ok(()),
            };
        }
        ScanJob::FindAreas {
            assignment_id,
            version,
            template,
        } => {
            return Ok(crate::answer_areas::run(
                context,
                assignment_id,
                version,
                template,
            )?);
        }
        ScanJob::Analyze {
            assignment_id,
            batch_id,
        } => (assignment_id, batch_id, true),
        ScanJob::Process {
            assignment_id,
            batch_id,
        } => (assignment_id, batch_id, false),
    };
    let mut batch = {
        let _guard = coordinate();
        match get_batch(context.course, assignment_id, batch_id) {
            Ok(batch) => batch,
            Err(ScanError::NotFound(_)) => return Ok(()),
            Err(e) => return Err(e),
        }
    };
    // A job for a scan that was removed or already done has nothing to do.
    if !batch.status.busy() {
        return Ok(());
    }
    let worker = Worker {
        context,
        assignment_id,
    };
    let done = guarded(|| {
        if !analyze || worker.analyze(&mut batch)? {
            worker.process(&mut batch)?;
        }
        Ok(())
    });
    match done {
        Err(Stop::Failed(e)) => {
            batch.status = ScanStatus::Failed;
            batch.message = JOB_FAILED.into();
            let _ = worker.save(&mut batch);
            Err(e)
        }
        _ => Ok(()),
    }
}

/// The paper sizes a cut every `per_student` pages makes, in words.
fn split_sizes(page_count: usize, per_student: usize) -> String {
    let (full, rest) = (page_count / per_student, page_count % per_student);
    if full == 0 {
        return format!("one paper of {}", pages_text(rest));
    }
    let papers = format!(
        "{full} {} of {per_student} pages",
        if full == 1 { "paper" } else { "papers" }
    );
    if rest == 0 {
        papers
    } else {
        format!("{papers} and one of {}", pages_text(rest))
    }
}

/// Every version's template PDF, or none unless all have one: a version
/// without a template would look like the others' pages.
fn version_templates(
    course: &Course,
    assignment_id: &str,
) -> Result<BTreeMap<String, Vec<u8>>, ScanError> {
    let source = assignments::source(course, assignment_id).map_err(SubmissionError::from)?;
    let key = parse_qa_markdown(&source).map_err(|e| ScanError::Failed(e.message))?;
    let mut templates = BTreeMap::new();
    for version in outline_versions(&key) {
        let stored =
            stored_outline(course, assignment_id, &version).map_err(SubmissionError::from)?;
        let Some(path) = stored.and_then(|(template, _)| asset_path(course, &template)) else {
            return Ok(BTreeMap::new());
        };
        templates.insert(version, std::fs::read(path)?);
    }
    Ok(templates)
}

struct Worker<'a> {
    context: &'a JobContext<'a>,
    assignment_id: &'a str,
}

impl Worker<'_> {
    fn course(&self) -> &Course {
        self.context.course
    }

    /// Stop when the course is closing or the scan is gone. Called under
    /// the lock, before anything is written.
    fn check_running(&self, batch: &ScanBatch) -> Result<(), Stop> {
        let record = directory(self.course(), self.assignment_id, &batch.id)?.join("batch.json");
        if (self.context.stopped)() || !record.is_file() {
            return Err(Stop::Cancelled);
        }
        Ok(())
    }

    fn save(&self, batch: &mut ScanBatch) -> Result<(), Stop> {
        {
            let _guard = coordinate();
            self.check_running(batch)?;
            save_changed(self.course(), self.assignment_id, batch)?;
        }
        (self.context.changed)();
        Ok(())
    }

    fn original(&self, batch: &ScanBatch) -> Result<Vec<u8>, ScanError> {
        let folder = directory(self.course(), self.assignment_id, &batch.id)?;
        Ok(std::fs::read(folder.join("original.pdf"))?)
    }

    /// Look at pages: check each one, and score it against each version's
    /// template, which says which version a paper is and which printed page
    /// each scanned page is. Without an answer the pages simply stay unknown,
    /// so a failure here does not stop the job.
    fn look_at_pages(&self, batch: &mut ScanBatch, pages: &[u32]) -> Result<(), Stop> {
        if pages.is_empty() {
            return Ok(());
        }
        // A template that cannot be read still leaves the pages to check.
        let references = guarded(|| {
            let templates = version_templates(self.course(), self.assignment_id)?;
            Ok(template_features(&templates).map_err(pdf_failed)?)
        })
        .unwrap_or_default();
        let looked = guarded(|| {
            let scan = PdfDocument::open(self.original(batch)?).map_err(pdf_failed)?;
            for (done, chunk) in pages.chunks(20).enumerate() {
                batch.message = format!("Checking pages: {} of {}.", done * 20, pages.len());
                self.save(batch)?;
                let checks = &batch.page_checks;
                let found = in_parallel(chunk, |&page| {
                    check_page(&scan, page, &references, checks.get(&page))
                });
                for (&page, found) in chunk.iter().zip(found) {
                    let (scores, check) = found.map_err(pdf_failed)?;
                    if !references.is_empty() {
                        batch.template_scores.insert(page, scores);
                    }
                    batch.page_checks.insert(page, check);
                }
            }
            Ok(())
        });
        match looked {
            Err(Stop::Failed(_)) => {
                for page in pages {
                    batch.template_scores.remove(page);
                }
                Ok(())
            }
            other => other,
        }
    }

    /// Separate the scan into papers. Returns whether to go straight on to
    /// making the submissions.
    fn analyze(&self, batch: &mut ScanBatch) -> Result<bool, Stop> {
        batch.template_scores.clear();
        let every_page: Vec<u32> = (1..=batch.page_count as u32).collect();
        self.look_at_pages(batch, &every_page)?;
        let per_student = batch
            .pages_per_submission
            .filter(|_| matches!(batch.mode, ScanMode::Fixed | ScanMode::Printed))
            .map(|pages| pages as usize);
        let mut starts = None;
        let mut note = String::new();
        if let (ScanMode::Printed, Some(pages)) = (batch.mode, per_student) {
            starts = starts_by_printed_page(batch.page_count, &batch.template_scores, pages);
            if starts.is_none() {
                if let Some(reason) = not_whole_number(batch.page_count as i64, pages as i64) {
                    // Nothing says where papers start, and the count does not
                    // fit: ask.
                    batch.status = ScanStatus::Uploaded;
                    batch.message = format!(
                        "The pages could not be matched to the printed assignment. \
                         Add the blank assignment PDF so each paper's first page can be found, \
                         or choose another way to separate this scan. {reason} \
                         Splitting every {pages} pages would give {}.",
                        split_sizes(batch.page_count, pages)
                    );
                    self.save(batch)?;
                    return Ok(false);
                }
                note = format!(
                    "The pages could not be matched to the printed assignment, so this scan was split every {}. ",
                    pages_text(pages)
                );
            }
        }
        let starts = starts.unwrap_or_else(|| {
            (1..=batch.page_count)
                .step_by(per_student.unwrap_or(batch.page_count).max(1))
                .collect()
        });
        let ends = starts.iter().skip(1).copied().chain([batch.page_count + 1]);
        let mut groups: Vec<ScanGroup> = starts
            .iter()
            .zip(ends)
            .map(|(&start, end)| {
                ScanGroup::of((start..end).map(|page| super::PageSelection::plain(page as u32)))
            })
            .collect();
        for group in &mut groups {
            check_new_group(group, batch, true);
        }
        batch.groups = groups;
        batch.excluded_pages.clear();
        batch.findings = report(batch);
        {
            let _guard = coordinate();
            self.check_running(batch)?;
            match why_review(self.course(), self.assignment_id, batch)? {
                None => {
                    batch.assignment_version = None;
                    queue(
                        self.course(),
                        self.assignment_id,
                        batch,
                        "The check found nothing to look at, so submissions are being created.",
                    )?;
                }
                Some(why) => {
                    batch.status = ScanStatus::Review;
                    batch.message = format!("{note}{why}");
                    save_changed(self.course(), self.assignment_id, batch)?;
                }
            }
        }
        (self.context.changed)();
        Ok(batch.status == ScanStatus::Queued)
    }

    /// Make a submission of each group that has none yet.
    fn process(&self, batch: &mut ScanBatch) -> Result<(), Stop> {
        batch.status = ScanStatus::Processing;
        batch.message = "Preparing the reviewed page groups.".into();
        self.save(batch)?;
        let mut waiting = Vec::new();
        for (index, group) in batch.groups.iter_mut().enumerate() {
            let key = format!("scan-{}-{}", batch.id, group.key);
            group.submission_id =
                submissions::submission_for_source(self.course(), self.assignment_id, &key)?;
            if group.submission_id.is_none() {
                waiting.push(index);
            }
        }
        // A paper uploaded for one student skipped the check.
        let mut unmatched: Vec<u32> = waiting
            .iter()
            .flat_map(|&index| batch.groups[index].numbers())
            .filter(|page| !batch.template_scores.contains_key(page))
            .collect();
        unmatched.sort_unstable();
        self.look_at_pages(batch, &unmatched)?;
        if batch.mode == ScanMode::Individual {
            // It was never reviewed, so this is the first anyone hears of it.
            batch.findings = report(batch);
        }
        let source = if waiting.is_empty() {
            None
        } else {
            Some(PageSource::open(&self.original(batch)?).map_err(pdf_failed)?)
        };
        let readers = ChoiceReaders::default();
        let blanks = Blanks::default();
        let count = batch.groups.len();
        for group in &mut batch.groups {
            group.error.clear();
            if group.submission_id.is_some() {
                group.removed_submission = None;
            }
        }
        let mut done = count - waiting.len();
        // Papers are read several at a time, and join the assignment in the
        // scan's order.
        for indexes in waiting.chunks(threads()) {
            batch.message = working_on(done, count);
            self.save(batch)?;
            let Some(source) = &source else { break };
            let papers = in_parallel(indexes, |&index| {
                guarded(|| self.read_paper(source, batch, index, &readers, &blanks))
            });
            for (&index, paper) in indexes.iter().zip(papers) {
                let published =
                    paper.and_then(|paper| guarded(|| self.publish(batch, index, paper)));
                let group = &mut batch.groups[index];
                match published {
                    Ok(id) => {
                        group.submission_id = Some(id);
                        group.removed_submission = None;
                    }
                    Err(Stop::Cancelled) => return Err(Stop::Cancelled),
                    Err(Stop::Failed(e)) => group.error = for_teacher(&e, CROP_FAILED),
                }
                done += 1;
                batch.message = working_on(done, count);
                self.save(batch)?;
            }
        }
        let failed = batch.groups.iter().filter(|g| !g.error.is_empty()).count();
        (batch.status, batch.message) = if failed > 0 {
            (
                ScanStatus::Failed,
                format!(
                    "{} ready, {failed} failed. Retry to process only unfinished submissions.",
                    count - failed
                ),
            )
        } else {
            (ScanStatus::Ready, format!("{count} submissions ready."))
        };
        self.save(batch)
    }

    /// Cut one paper and read whose it is and which choices it marks.
    fn read_paper(
        &self,
        source: &PageSource,
        batch: &ScanBatch,
        index: usize,
        readers: &ChoiceReaders,
        blanks: &Blanks,
    ) -> Result<ReadPaper, Stop> {
        if (self.context.stopped)() {
            return Err(Stop::Cancelled);
        }
        let group = &batch.groups[index];
        let version = group.version(&batch.assignment_version);
        let student = group.student.as_ref().map(|s| s.student_id.as_str());
        let inputs = crop::crop_inputs(self.course(), self.assignment_id, version, student)?;
        let pdf = source.write(&page_turns(group)).map_err(pdf_failed)?;
        let printed: Vec<Option<u32>> = group
            .pages
            .iter()
            .map(|page| {
                printed_page(
                    page.number,
                    version.unwrap_or_default(),
                    &batch.template_scores,
                )
            })
            .collect();
        // Nothing on it looks like the assignment, so the printed boxes would
        // cut pieces at random. Its whole pages are kept instead, no name or
        // circled choice is read, and a person is asked to look.
        let own_paper = nothing_recognised(&group.numbers(), &batch.template_scores)
            && blanks.with(self.course(), &inputs.template, |blank| {
                blank.is_some_and(BlankPages::recognisable)
            });
        if own_paper {
            return self.own_paper(&pdf, inputs, group.student_matched);
        }
        let paper = blanks
            .with(self.course(), &inputs.template, |blank| {
                crop::cut_paper(&pdf, &inputs.regions, &printed, blank)
            })
            .map_err(pdf_failed)?;
        // A name or a mark that cannot be read is left for a person.
        let identity = inputs.student.is_none().then(|| {
            let picture = |crop: &Option<crop::Crop>| crop.as_ref().map(|crop| crop.image.clone());
            identity::read(
                picture(&paper.name).as_ref(),
                picture(&paper.student_id).as_ref(),
            )
        });
        let choices = readers.read(self.course(), &inputs, &pdf, &paper);
        let (mut document, sizes) = crop::keep_paper(self.course(), &pdf, &inputs, paper)?;
        if let Some(identity) = identity {
            let roster = crop::roster(self.course())?;
            identity::name_paper(&mut document, identity, &roster);
        } else if group.student_matched {
            // As with a name on the page that is exactly a student's.
            document.name_confidence = Some(100.0);
        }
        for question in &mut document.questions {
            if let Some(choice) = choices.get(&question.question_id) {
                question.question_type = QuestionType::MultipleChoice;
                question.response_text = choice.letter.to_string();
                question.response_confidence = Some(choice.confidence);
                question.response_source = Some(MARKED_CHOICE.into());
            }
        }
        Ok(ReadPaper {
            document,
            sizes,
            student: inputs.student,
        })
    }

    /// A paper the student wrote on their own sheets: every question shows
    /// its whole pages until someone draws where the answers are.
    fn own_paper(
        &self,
        pdf: &[u8],
        inputs: CropInputs,
        student_matched: bool,
    ) -> Result<ReadPaper, Stop> {
        let boxes = PaperBoxes::suspected();
        let plan = CutPlan {
            boxes: Some(&boxes),
            regions: None,
            printed: &[],
            blank: None,
        };
        let questions = inputs.question_ids.iter().cloned().collect();
        let mut cuts = paper_boxes::cut(self.course(), pdf, &plan, &questions, false)?;
        let nothing_cut = crop::CutPaper {
            name: None,
            student_id: None,
            answers: Vec::new(),
            printed_pages: Vec::new(),
            extra_pages: Vec::new(),
        };
        let (mut document, mut sizes) = crop::keep_paper(self.course(), pdf, &inputs, nothing_cut)?;
        for question_id in inputs.question_ids {
            let picture = cuts.answers.remove(&question_id).unwrap_or_default();
            sizes.extend(picture.size.map(|size| (question_id.clone(), size)));
            document.questions.push(SubmissionQuestion {
                question_id,
                response_image_path: picture.path,
                source_segments: picture.segments,
                ..SubmissionQuestion::default()
            });
        }
        document.paper_boxes = Some(boxes);
        if student_matched {
            // As with a name on the page that is exactly a student's.
            document.name_confidence = Some(100.0);
        }
        Ok(ReadPaper {
            document,
            sizes,
            student: inputs.student,
        })
    }

    /// Make a read paper a submission.
    fn publish(&self, batch: &ScanBatch, index: usize, paper: ReadPaper) -> Result<i64, Stop> {
        let id = {
            let _guard = coordinate();
            self.check_running(batch)?;
            let group = &batch.groups[index];
            // Another paper of this scan may be the same student's.
            if let Some(student) = paper.student.as_ref().filter(|_| !group.additional) {
                crop::check_has_no_paper(self.course(), self.assignment_id, student)?;
            }
            submissions::publish_marked(
                self.course(),
                self.assignment_id,
                paper.document,
                &paper.sizes,
                &paper_key(batch, group),
                group.late,
            )?
        };
        // Circled choices, and text that matches the key, are scored at once.
        submissions::score_by_key(self.course(), self.assignment_id, id)?;
        Ok(id)
    }
}

/// A paper that was cut and read, ready to be a submission.
struct ReadPaper {
    document: SubmissionDocument,
    sizes: PictureSizes,
    student: Option<ScanStudent>,
}

fn working_on(done: usize, count: usize) -> String {
    format!("Cropping answers and matching names: {done} of {count} submissions.")
}

/// The blank assignments of a scan's versions, each made ready once, by the
/// first paper that needs it.
#[derive(Default)]
struct ChoiceReaders(Mutex<BTreeMap<Option<String>, ReaderSlot>>);

/// Filled once; `None` inside when the version has no choices to read.
type ReaderSlot = Arc<OnceLock<Option<ChoiceReader>>>;

impl ChoiceReaders {
    fn read(
        &self,
        course: &Course,
        inputs: &CropInputs,
        pdf: &[u8],
        paper: &crop::CutPaper,
    ) -> HashMap<String, ChoiceReading> {
        let slot = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(inputs.version.clone())
            .or_default()
            .clone();
        let reader = slot.get_or_init(|| {
            let template = std::fs::read(asset_path(course, &inputs.template)?).ok()?;
            ChoiceReader::new(template, &inputs.choice_questions).ok()?
        });
        reader
            .as_ref()
            .and_then(|reader| reader.read(pdf, &paper.answers).ok())
            .unwrap_or_default()
    }
}

/// Each version's blank assignment, read once by the first paper that needs
/// it: a crooked page is laid on it before its answers are cut. Kept by the
/// blank PDF's place in the course, so versions sharing one read it once.
#[derive(Default)]
struct Blanks(Mutex<BTreeMap<String, BlankSlot>>);

/// Filled once; `None` inside when the blank PDF is missing or unreadable,
/// and pages are then cut by position.
type BlankSlot = Arc<OnceLock<Option<BlankPages>>>;

impl Blanks {
    /// Run `work` with the blank assignment kept at `template` (an asset
    /// path), reading it first if no paper has yet.
    fn with<R>(
        &self,
        course: &Course,
        template: &str,
        work: impl FnOnce(Option<&BlankPages>) -> R,
    ) -> R {
        let slot = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(template.to_string())
            .or_default()
            .clone();
        let blank = slot.get_or_init(|| {
            let pdf = std::fs::read(asset_path(course, template)?).ok()?;
            BlankPages::new(pdf).ok()
        });
        work(blank.as_ref())
    }
}

pub(super) fn page_turns(group: &ScanGroup) -> Vec<(usize, u32)> {
    group
        .pages
        .iter()
        .map(|page| (page.number as usize - 1, u32::from(page.rotation)))
        .collect()
}

/// What to show for an error: its own words when it is about the paper.
fn for_teacher(e: &ScanError, otherwise: &str) -> String {
    match e {
        ScanError::Invalid(message) | ScanError::Conflict(message) if !message.is_empty() => {
            message.clone()
        }
        _ => otherwise.into(),
    }
}

// ----- Cutting answers again -----

/// Answers of one paper to cut again.
struct Recut {
    submission_id: i64,
    version: String,
    questions: Vec<String>,
    identity: bool,
    source_pdf: String,
    printed_pages: Vec<u32>,
    /// The paper's own boxes, which win over the outline's.
    boxes: Option<PaperBoxes>,
}

/// The papers waiting to be cut again, the oldest first, `limit` at most.
fn next_recuts(
    course: &Course,
    assignment_id: &str,
    limit: usize,
) -> Result<Vec<Recut>, CourseError> {
    let rows = course.read(|db| {
        let mut statement = db.prepare(
            "SELECT recuts.submission_id, coalesce(submissions.version, ''), recuts.questions,
             recuts.identity, submissions.original
             FROM recuts JOIN submissions
             ON submissions.assignment_id=recuts.assignment_id AND submissions.id=recuts.submission_id
             WHERE recuts.assignment_id=?1 AND recuts.status = 'pending'
             ORDER BY recuts.submission_id LIMIT ?2",
        )?;
        let rows = statement.query_map((assignment_id, limit as i64), |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, bool>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })?;
    let corrupt = |e: serde_json::Error| CourseError::Corrupt(e.to_string());
    rows.into_iter()
        .map(|(submission_id, version, questions, identity, original)| {
            let original: SubmissionDocument = serde_json::from_str(&original).map_err(corrupt)?;
            Ok(Recut {
                submission_id,
                version,
                questions: serde_json::from_str(&questions).map_err(corrupt)?,
                identity,
                source_pdf: original.source_pdf,
                printed_pages: original.printed_pages,
                boxes: original.paper_boxes,
            })
        })
        .collect()
}

fn recut(context: &JobContext<'_>, assignment_id: &str) -> Result<(), Stop> {
    // Cut again as the first time: crooked pages straightened the same way.
    let blanks = Blanks::default();
    while !(context.stopped)() {
        // Several papers at a time, like the first cut: a moved box is on one
        // page, so one paper alone keeps only one processor core busy. Each
        // paper is saved on its own, as soon as it is cut.
        let mut waiting = next_recuts(context.course, assignment_id, threads())?;
        if waiting.len() < threads() / 2 {
            // A few papers are quicker one after the other, each using every
            // thread for its own pages.
            waiting.truncate(1);
        }
        if waiting.is_empty() {
            return Ok(());
        }
        let done = in_parallel(&waiting, |recut| {
            let done = guarded(|| cut_again(context, assignment_id, recut, &blanks));
            if done.is_ok() {
                (context.changed)();
            }
            done
        });
        for (recut, done) in waiting.iter().zip(done) {
            match done {
                Ok(()) => continue,
                Err(Stop::Cancelled) => return Err(Stop::Cancelled),
                Err(Stop::Failed(e)) => {
                    let error = for_teacher(&e, RECUT_FAILED);
                    context.course.write(|db| {
                        db.execute(
                            "UPDATE recuts SET status='failed', error=?3
                             WHERE assignment_id=?1 AND submission_id=?2",
                            (assignment_id, recut.submission_id, &error),
                        )?;
                        submission_event(db, assignment_id, recut.submission_id)
                    })?;
                }
            }
            (context.changed)();
        }
    }
    Ok(())
}

fn cut_again(
    context: &JobContext<'_>,
    assignment_id: &str,
    recut: &Recut,
    blanks: &Blanks,
) -> Result<(), Stop> {
    let course = context.course;
    let refuse = |message: &str| ScanError::Invalid(message.into());
    let path = asset_path(course, &recut.source_pdf)
        .ok_or_else(|| refuse("This submission has no scanned PDF."))?;
    let (template, regions) = stored_outline(course, assignment_id, &recut.version)
        .map_err(SubmissionError::from)?
        .ok_or_else(|| refuse("This submission's version has no outline."))?;
    let regions = Regions::from_json(&regions);
    let pdf = std::fs::read(path).map_err(ScanError::from)?;
    let printed: Vec<Option<u32>> = recut.printed_pages.iter().copied().map(Some).collect();
    let questions = recut.questions.iter().cloned().collect();
    let cut = blanks.with(course, &template, |blank| {
        let plan = CutPlan {
            boxes: recut.boxes.as_ref(),
            regions: Some(&regions),
            printed: &printed,
            blank,
        };
        paper_boxes::cut(course, &pdf, &plan, &questions, recut.identity)
    })?;
    let _guard = coordinate();
    if (context.stopped)() {
        return Err(Stop::Cancelled);
    }
    course.write(|db| {
        let key = (assignment_id, recut.submission_id);
        let original: Option<String> = db
            .query_row(
                "SELECT original FROM submissions WHERE assignment_id=?1 AND id=?2",
                key,
                |row| row.get(0),
            )
            .optional()?;
        // Removed meanwhile: nothing to update.
        let Some(original) = original else {
            return Ok(());
        };
        let corrupt = |e: serde_json::Error| CourseError::Corrupt(e.to_string());
        let mut original: SubmissionDocument = serde_json::from_str(&original).map_err(corrupt)?;
        // Someone drew on this paper, or moved its pages, while it was being
        // cut. It stays in the queue and is cut again by what holds now.
        if original.paper_boxes != recut.boxes || original.source_pdf != recut.source_pdf {
            return Ok(());
        }
        for question_id in &recut.questions {
            let crop = cut.answers.get(question_id);
            let picture = crop.and_then(|crop| crop.path.clone());
            let size = crop.and_then(|crop| crop.size);
            if let Some(question) = original
                .questions
                .iter_mut()
                .find(|q| q.question_id == *question_id)
            {
                question.response_image_path = picture.clone();
                question.source_segments =
                    crop.map(|crop| crop.segments.clone()).unwrap_or_default();
            }
            db.execute(
                "UPDATE answers SET value=json_set(value, '$.response_image_url', ?4,
                 '$.response_image_width', ?5, '$.response_image_height', ?6)
                 WHERE assignment_id=?1 AND submission_id=?2 AND question_id=?3",
                (
                    assignment_id,
                    recut.submission_id,
                    question_id,
                    asset_url(picture.as_deref()),
                    size.map(|(width, _)| width),
                    size.map(|(_, height)| height),
                ),
            )?;
        }
        if recut.identity {
            original.name_image_path = cut.name.clone();
            original.id_image_path = cut.student_id.clone();
        }
        db.execute(
            "UPDATE submissions SET original=?3 WHERE assignment_id=?1 AND id=?2",
            (
                assignment_id,
                recut.submission_id,
                serde_json::to_string(&original).map_err(corrupt)?,
            ),
        )?;
        refresh_feedback(db, assignment_id, recut.submission_id)?;
        db.execute(
            "UPDATE recuts SET status='done' WHERE assignment_id=?1 AND submission_id=?2",
            key,
        )?;
        submission_event(db, assignment_id, recut.submission_id)
    })?;
    Ok(())
}
