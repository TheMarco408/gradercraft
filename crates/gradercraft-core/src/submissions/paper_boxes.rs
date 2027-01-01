//! Boxes of one paper's own: for a student who answered on their own paper
//! (lined, blank) or somewhere the printed assignment has no box.
//!
//! The outline says where every paper of a version is cut. A paper may also
//! keep a [`PaperBoxes`], which wins over the outline for that paper alone:
//!
//! - a question with boxes here is cut along them;
//! - on the student's own paper, a question without one shows the whole
//!   pages, so nothing the student wrote is hidden from the grader;
//! - on the printed assignment, a question without one is cut by the outline.
//!
//! [`cut`] is the one place that decides this. Making a paper, saving boxes
//! and cutting again after the outline changed all go through it, so none of
//! them can overwrite what a teacher drew.
//!
//! Boxes here are places on the pages of the paper's own PDF, not on the
//! printed assignment, and such pages are never straightened.

use super::grading::{ACTOR_BY_KEY, record};
use super::{
    Answer, ScoreMode, SourceSegment, SubmissionDocument, SubmissionError, actor_or_owner,
    asset_path, context_revision, corrupt, no_submission, read, refresh_feedback, stored_answers,
    submission_event, to_json, transact,
};
use crate::blank_pages::BlankPages;
use crate::course::{Course, asset_url};
use crate::crop::{self, CROP_DPI, Crop, CropInputs, Regions};
use crate::outline::RegionBox;
use crate::outline_edit::check_box;
use crate::page_match::in_parallel;
use crate::pdf::PdfDocument;
use crate::scans::coordinate;
use crate::template::stored_outline;
use gradercraft_vision::Rgb;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// A whole page, as a box.
const WHOLE_PAGE: [f64; 4] = [0.0, 0.0, 1.0, 1.0];
/// The resolution whole pages are shown at: enough to read handwriting.
const WHOLE_DPI: u32 = 130;
/// The tallest picture of whole pages, in pixels. Browsers refuse to draw much
/// taller ones, so a long paper is shown at a lower resolution instead.
const WHOLE_HEIGHT: u64 = 16_000;
/// The lowest resolution whole pages are shown at.
const WHOLE_DPI_MIN: u32 = 50;
/// The most boxes one question may have on a paper.
const MOST_BOXES: usize = 20;

/// Where one paper's answers are, when the outline alone does not say it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PaperBoxes {
    /// GraderCraft thinks this is the student's own paper, and nobody has
    /// confirmed it yet.
    #[serde(default)]
    pub unchecked: bool,
    /// The student wrote on their own paper, not on the printed assignment.
    #[serde(default)]
    pub own_paper: bool,
    #[serde(default)]
    pub name_box: Option<RegionBox>,
    #[serde(default)]
    pub id_box: Option<RegionBox>,
    /// A person said that no name is written on the pages.
    #[serde(default)]
    pub no_name: bool,
    /// The boxes of each question that has some, by question id.
    #[serde(default)]
    pub questions: BTreeMap<String, Vec<RegionBox>>,
}

/// How one question of a paper is cut.
#[derive(Debug, PartialEq)]
pub(crate) enum Source<'a> {
    /// By the outline, like every paper of its version.
    Printed,
    /// Along boxes drawn on this paper.
    Own(&'a [RegionBox]),
    /// Not cut: every page of the paper.
    Whole,
}

impl PaperBoxes {
    /// What a paper gets that does not look like the printed assignment.
    pub(crate) fn suspected() -> Self {
        Self {
            unchecked: true,
            own_paper: true,
            ..Self::default()
        }
    }

    /// Nothing here differs from the outline.
    fn is_plain(&self) -> bool {
        !self.own_paper
            && self.questions.is_empty()
            && self.name_box.is_none()
            && self.id_box.is_none()
    }

    pub(crate) fn identity_boxes(&self) -> impl Iterator<Item = &RegionBox> {
        self.name_box.iter().chain(&self.id_box)
    }

    /// The same boxes after the paper's pages moved. `moved` gives a page's
    /// new number, or `None` when it left the paper: its boxes go too.
    pub(crate) fn on_moved_pages(&self, moved: impl Fn(i64) -> Option<i64>) -> Self {
        let place = |region: &RegionBox| {
            Some(RegionBox {
                page: moved(region.page)?,
                bbox: region.bbox,
            })
        };
        let questions: BTreeMap<String, Vec<RegionBox>> = self
            .questions
            .iter()
            .map(|(id, boxes)| (id.clone(), boxes.iter().filter_map(place).collect()))
            .filter(|(_, boxes): &(String, Vec<RegionBox>)| !boxes.is_empty())
            .collect();
        let count = |questions: &BTreeMap<String, Vec<RegionBox>>| {
            questions.values().map(Vec::len).sum::<usize>()
        };
        let next = Self {
            name_box: self.name_box.as_ref().and_then(place),
            id_box: self.id_box.as_ref().and_then(place),
            ..self.clone()
        };
        Self {
            // A lost box is something to look at again.
            unchecked: self.unchecked
                || (self.own_paper && count(&questions) < count(&self.questions)),
            questions,
            ..next
        }
    }
}

/// How `question` is cut on a paper with these boxes (`None`: it has none).
pub(crate) fn source<'a>(boxes: Option<&'a PaperBoxes>, question: &str) -> Source<'a> {
    let Some(boxes) = boxes else {
        return Source::Printed;
    };
    match boxes.questions.get(question) {
        Some(drawn) if !drawn.is_empty() => Source::Own(drawn),
        _ if boxes.own_paper => Source::Whole,
        _ => Source::Printed,
    }
}

/// An answer's picture: its course asset, where it was cut from, and its
/// width and height in pixels. Without a path there is nothing to show.
#[derive(Debug, Clone, Default)]
pub(crate) struct Picture {
    pub path: Option<String>,
    pub segments: Vec<SourceSegment>,
    pub size: Option<(u32, u32)>,
}

/// The pictures cut from one paper, kept in the course's assets.
#[derive(Debug, Default)]
pub(crate) struct Cuts {
    pub answers: BTreeMap<String, Picture>,
    pub name: Option<String>,
    pub student_id: Option<String>,
}

/// What to cut a paper by.
pub(crate) struct CutPlan<'a> {
    pub boxes: Option<&'a PaperBoxes>,
    /// The outline of the paper's version, if it has one.
    pub regions: Option<&'a Regions>,
    /// The printed page of each PDF page, when they are not simply in order.
    pub printed: &'a [Option<u32>],
    /// The blank assignment, to straighten crooked printed pages.
    pub blank: Option<&'a BlankPages>,
}

fn pdf_failed(e: crate::pdf::PdfError) -> SubmissionError {
    SubmissionError::Failed(e.to_string())
}

fn page_picture(document: &PdfDocument, page: i64, dpi: u32) -> Result<Rgb, SubmissionError> {
    let index = usize::try_from(page - 1).unwrap_or(usize::MAX);
    let drawn = document.render_page(index, dpi).map_err(pdf_failed)?;
    Ok(Rgb {
        width: drawn.width as usize,
        height: drawn.height as usize,
        data: drawn.rgb,
    })
}

/// Every page of a paper, one under the other.
fn whole_pages(document: &PdfDocument) -> Result<Option<Crop>, SubmissionError> {
    let pages: Vec<i64> = (1..=document.page_count() as i64).collect();
    let mut height = 0;
    for index in 0..pages.len() {
        height += document
            .page_pixels(index, WHOLE_DPI)
            .map_err(pdf_failed)?
            .1;
    }
    let dpi = (u64::from(WHOLE_DPI) * WHOLE_HEIGHT / height.max(WHOLE_HEIGHT)) as u32;
    let dpi = dpi.max(WHOLE_DPI_MIN);
    let pictures = in_parallel(&pages, |&page| page_picture(document, page, dpi))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    Ok(crop::stacked(pictures).map(|image| Crop {
        image,
        segments: pages
            .into_iter()
            .map(|page_number| SourceSegment {
                page_number,
                bbox_norm: WHOLE_PAGE,
            })
            .collect(),
    }))
}

fn kept(course: &Course, crop: Option<Crop>) -> Result<Picture, SubmissionError> {
    let Some(crop) = crop else {
        return Ok(Picture::default());
    };
    Ok(Picture {
        path: Some(crop::keep_picture(course, &crop.image)?),
        size: Some((crop.image.width as u32, crop.image.height as u32)),
        segments: crop.segments,
    })
}

/// Cut the pictures of `questions` from a paper's PDF, and with `identity`
/// those of its name and ID.
pub(crate) fn cut(
    course: &Course,
    pdf: &[u8],
    plan: &CutPlan<'_>,
    questions: &BTreeSet<String>,
    identity: bool,
) -> Result<Cuts, SubmissionError> {
    let mut cuts = Cuts::default();
    let mut drawn: Vec<(&String, &[RegionBox])> = Vec::new();
    let (mut whole, mut printed): (Vec<&String>, BTreeSet<&String>) = Default::default();
    for id in questions {
        match source(plan.boxes, id) {
            Source::Own(boxes) => drawn.push((id, boxes)),
            Source::Whole => whole.push(id),
            Source::Printed => {
                printed.insert(id);
            }
        }
    }
    let own_paper = plan.boxes.is_some_and(|boxes| boxes.own_paper);

    // The printed boxes, by the outline.
    if let Some(regions) = plan.regions.filter(|_| !printed.is_empty() || identity) {
        let mut regions = regions.clone();
        regions.questions.retain(|(id, _)| printed.contains(id));
        if !identity || own_paper {
            regions.name = None;
            regions.student_id = None;
        }
        let paper = crop::cut_paper(pdf, &regions, plan.printed, plan.blank).map_err(pdf_failed)?;
        let inputs = CropInputs::default();
        let (document, sizes) = crop::keep_paper(course, pdf, &inputs, paper)?;
        cuts.name = document.name_image_path;
        cuts.student_id = document.id_image_path;
        for question in document.questions {
            let picture = Picture {
                path: question.response_image_path,
                segments: question.source_segments,
                size: sizes.get(&question.question_id).copied(),
            };
            cuts.answers.insert(question.question_id, picture);
        }
    }

    // The paper's own boxes, and its whole pages.
    let own_identity = plan.boxes.filter(|_| identity);
    let name_box = own_identity.and_then(|boxes| boxes.name_box.as_ref());
    let id_box = own_identity.and_then(|boxes| boxes.id_box.as_ref());
    if !drawn.is_empty() || !whole.is_empty() || name_box.is_some() || id_box.is_some() {
        let document = PdfDocument::open(pdf.to_vec()).map_err(pdf_failed)?;
        let wanted: BTreeSet<i64> = drawn
            .iter()
            .flat_map(|(_, boxes)| *boxes)
            .chain(name_box)
            .chain(id_box)
            .map(|region| region.page)
            .collect();
        let wanted: Vec<i64> = wanted.into_iter().collect();
        let pages: BTreeMap<i64, Rgb> = in_parallel(&wanted, |&page| {
            Ok((page, page_picture(&document, page, CROP_DPI)?))
        })
        .into_iter()
        .collect::<Result<_, SubmissionError>>()?;
        let along = |boxes: &[RegionBox]| -> Option<Crop> {
            let (images, segments): (Vec<Rgb>, Vec<SourceSegment>) = boxes
                .iter()
                .filter_map(|region| {
                    let image = crop::cut_box(pages.get(&region.page)?, region.bbox)?;
                    let segment = SourceSegment {
                        page_number: region.page,
                        bbox_norm: region.bbox,
                    };
                    Some((image, segment))
                })
                .unzip();
            Some(Crop {
                image: crop::stacked(images)?,
                segments,
            })
        };
        // Writing a picture takes longer than cutting it.
        let pictures = in_parallel(&drawn, |(id, boxes)| {
            kept(course, along(boxes)).map(|picture| ((*id).clone(), picture))
        });
        for picture in pictures {
            let (id, picture) = picture?;
            cuts.answers.insert(id, picture);
        }
        if let Some(region) = name_box {
            cuts.name = kept(course, along(std::slice::from_ref(region)))?.path;
        }
        if let Some(region) = id_box {
            cuts.student_id = kept(course, along(std::slice::from_ref(region)))?.path;
        }
        if !whole.is_empty() {
            // One picture, shared by every question without a box.
            let picture = kept(course, whole_pages(&document)?)?;
            for id in whole {
                cuts.answers.insert(id.clone(), picture.clone());
            }
        }
    }
    Ok(cuts)
}

// ----- Showing and saving -----

/// One question's boxes on a paper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestionBoxes {
    pub question_id: String,
    pub boxes: Vec<RegionBox>,
}

/// A paper's own boxes as the window that draws them shows them (the
/// contract's `PaperBoxes`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PaperBoxesView {
    pub unchecked: bool,
    pub own_paper: bool,
    pub no_name: bool,
    pub name_box: Option<RegionBox>,
    pub id_box: Option<RegionBox>,
    /// Every question of the paper, in order; without boxes when none is
    /// drawn on this paper.
    pub questions: Vec<QuestionBoxes>,
    /// Changes whenever the boxes or the paper's pages do.
    pub revision: String,
}

/// The body of `PUT .../boxes`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaperBoxesUpdate {
    /// The revision the boxes were drawn on.
    pub revision: String,
    pub own_paper: bool,
    #[serde(default)]
    pub no_name: bool,
    #[serde(default)]
    pub name_box: Option<RegionBox>,
    #[serde(default)]
    pub id_box: Option<RegionBox>,
    #[serde(default)]
    pub questions: Vec<QuestionBoxes>,
}

fn revision(paper: &SubmissionDocument) -> Result<String, SubmissionError> {
    Ok(Sha256::new()
        .chain_update(to_json(&paper.paper_boxes)?)
        .chain_update(&paper.source_pdf)
        .finalize()
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn view(paper: &SubmissionDocument, answers: &[Answer]) -> Result<PaperBoxesView, SubmissionError> {
    let boxes = paper.paper_boxes.clone().unwrap_or_default();
    Ok(PaperBoxesView {
        revision: revision(paper)?,
        questions: answers
            .iter()
            .map(|answer| QuestionBoxes {
                question_id: answer.question.id.clone(),
                boxes: boxes
                    .questions
                    .get(&answer.question.id)
                    .cloned()
                    .unwrap_or_default(),
            })
            .collect(),
        unchecked: boxes.unchecked,
        own_paper: boxes.own_paper,
        no_name: boxes.no_name,
        name_box: boxes.name_box,
        id_box: boxes.id_box,
    })
}

/// A paper as it is stored, its text to notice a change by, and its version.
pub(super) fn stored(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
) -> Result<(SubmissionDocument, String, String), SubmissionError> {
    let row: Option<(String, String)> = db
        .query_row(
            "SELECT original, coalesce(version, '') FROM submissions
             WHERE assignment_id=?1 AND id=?2",
            (assignment_id, submission_id),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (original, version) = row.ok_or_else(no_submission)?;
    let paper = serde_json::from_str(&original).map_err(corrupt)?;
    Ok((paper, original, version))
}

/// `GET .../boxes`: the boxes drawn on one paper.
pub fn paper_boxes(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
) -> Result<PaperBoxesView, SubmissionError> {
    read(course, |db| {
        let (paper, _, _) = stored(db, assignment_id, submission_id)?;
        view(&paper, &stored_answers(db, assignment_id, submission_id)?)
    })
}

/// The boxes an update asks for, checked against the paper.
fn checked(
    update: &PaperBoxesUpdate,
    answers: &[Answer],
    pages: i64,
) -> Result<PaperBoxes, SubmissionError> {
    let refuse = |message: String| SubmissionError::Invalid(message);
    let named = [
        ("The name box", &update.name_box),
        ("The ID box", &update.id_box),
    ];
    for (label, region) in named {
        if let Some(region) = region {
            check_box(label, region, pages, "paper").map_err(refuse)?;
        }
    }
    let mut questions = BTreeMap::new();
    for QuestionBoxes { question_id, boxes } in &update.questions {
        if !answers.iter().any(|a| a.question.id == *question_id) {
            return Err(refuse(format!("This paper has no question {question_id}.")));
        }
        if boxes.len() > MOST_BOXES {
            return Err(refuse(format!(
                "Draw at most {MOST_BOXES} boxes for one question."
            )));
        }
        for region in boxes {
            let label = format!("Question {}", question_id.trim_start_matches('q'));
            check_box(&label, region, pages, "paper").map_err(refuse)?;
        }
        if !boxes.is_empty()
            && questions
                .insert(question_id.clone(), boxes.clone())
                .is_some()
        {
            return Err(refuse(format!("Question {question_id} is listed twice.")));
        }
    }
    Ok(PaperBoxes {
        unchecked: false,
        own_paper: update.own_paper,
        // A box says where the name is, so it cannot also be missing.
        no_name: update.no_name && update.name_box.is_none(),
        name_box: update.name_box.clone(),
        id_box: update.id_box.clone(),
        questions,
    })
}

/// Whether the grade on an answer is the answer key's alone, from a circled
/// choice it read in the old picture.
fn graded_by_key(
    db: &Connection,
    assignment_id: &str,
    submission_id: i64,
    question_id: &str,
) -> Result<bool, SubmissionError> {
    let actor: Option<String> = db
        .query_row(
            "SELECT actor FROM history WHERE assignment_id=?1 AND submission_id=?2
             AND question_id=?3 ORDER BY id DESC LIMIT 1",
            (assignment_id, submission_id, question_id),
            |row| row.get(0),
        )
        .optional()?;
    Ok(actor.as_deref() == Some(ACTOR_BY_KEY))
}

/// `PUT .../boxes`: save where one paper's answers are, and cut the answers
/// that changed again.
///
/// Only those answers are touched. What was read in the old picture is
/// cleared. A person's grade stays and is marked to check; one the answer key
/// gave from a choice it read there is taken back. Every change is in the
/// answer's history. `actor` is the signed-in person, `None` for the owner.
pub fn save_paper_boxes(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
    update: &PaperBoxesUpdate,
    actor: Option<&str>,
) -> Result<PaperBoxesView, SubmissionError> {
    let changed_meanwhile = || {
        SubmissionError::Conflict(
            "This paper changed since you opened it. Close this window and open it again.".into(),
        )
    };
    let (paper, original, version, answers) = read(course, |db| {
        let (paper, original, version) = stored(db, assignment_id, submission_id)?;
        let answers = stored_answers(db, assignment_id, submission_id)?;
        Ok((paper, original, version, answers))
    })?;
    if revision(&paper)? != update.revision {
        return Err(changed_meanwhile());
    }
    let no_pdf = || SubmissionError::NotFound("This submission has no scanned PDF.".into());
    let path = asset_path(course, &paper.source_pdf).ok_or_else(no_pdf)?;
    let pdf = std::fs::read(path)
        .map_err(|e| SubmissionError::Failed(format!("Could not read this PDF: {e}")))?;
    let pages = PdfDocument::open(pdf.clone())
        .map_err(pdf_failed)?
        .page_count() as i64;
    let next = Some(checked(update, &answers, pages)?).filter(|boxes| !boxes.is_plain());
    let before = paper.paper_boxes.as_ref();
    let changed: BTreeSet<String> = answers
        .iter()
        .map(|answer| answer.question.id.clone())
        .filter(|id| source(before, id) != source(next.as_ref(), id))
        .collect();
    let identity_of = |boxes: Option<&PaperBoxes>| {
        boxes.map(|b| (b.own_paper, b.name_box.clone(), b.id_box.clone()))
    };
    let identity =
        identity_of(before).unwrap_or_default() != identity_of(next.as_ref()).unwrap_or_default();

    let by_outline = changed
        .iter()
        .any(|id| source(next.as_ref(), id) == Source::Printed);
    let outline = if by_outline || identity {
        stored_outline(course, assignment_id, &version)?
    } else {
        None
    };
    if by_outline && outline.is_none() {
        return Err(SubmissionError::Invalid(
            "This paper's version has no outline, so the printed boxes cannot be used.".into(),
        ));
    }
    let blank = outline
        .as_ref()
        .filter(|_| by_outline)
        .and_then(|(template, _)| {
            let pdf = std::fs::read(asset_path(course, template)?).ok()?;
            BlankPages::new(pdf).ok()
        });
    let regions = outline.map(|(_, regions)| Regions::from_json(&regions));
    let printed: Vec<Option<u32>> = paper.printed_pages.iter().copied().map(Some).collect();
    let plan = CutPlan {
        boxes: next.as_ref(),
        regions: regions.as_ref(),
        printed: &printed,
        blank: blank.as_ref(),
    };
    let mut cuts = cut(course, &pdf, &plan, &changed, identity)?;

    // The scan jobs write papers under the same lock.
    let _guard = coordinate();
    transact(course, |db| {
        let (mut paper, now, _) = stored(db, assignment_id, submission_id)?;
        if now != original {
            return Err(changed_meanwhile());
        }
        let actor = actor_or_owner(db, actor)?;
        paper.paper_boxes = next.clone();
        if identity {
            paper.name_image_path = cuts.name.take();
            paper.id_image_path = cuts.student_id.take();
        }
        for before in stored_answers(db, assignment_id, submission_id)? {
            let id = before.question.id.clone();
            if !changed.contains(&id) {
                continue;
            }
            let picture = cuts.answers.remove(&id).unwrap_or_default();
            if let Some(question) = paper.questions.iter_mut().find(|q| q.question_id == id) {
                question.response_image_path = picture.path.clone();
                question.source_segments = picture.segments;
                question.response_text.clear();
                question.response_confidence = None;
                question.response_source = None;
                question.response_provider = None;
            }
            let count: i64 = before.revision.parse().map_err(corrupt)?;
            let mut after = Answer {
                revision: (count + 1).to_string(),
                context_revision: context_revision(&before.question, ""),
                response_text: String::new(),
                response_source: None,
                response_provider: None,
                response_image_url: asset_url(picture.path.as_deref()),
                response_image_width: picture.size.map(|(width, _)| width),
                response_image_height: picture.size.map(|(_, height)| height),
                ..before.clone()
            };
            if graded_by_key(db, assignment_id, submission_id, &id)? {
                after.points_awarded = None;
                after.rubric_labels.clear();
                after.score_mode = ScoreMode::Rubric;
                after.page_changed = false;
            } else if before.points_awarded.is_some() {
                after.page_changed = true;
            }
            record(db, assignment_id, &before, &after, &actor)?;
        }
        db.execute(
            "UPDATE submissions SET original=?3 WHERE assignment_id=?1 AND id=?2",
            (assignment_id, submission_id, to_json(&paper)?),
        )?;
        refresh_feedback(db, assignment_id, submission_id)?;
        submission_event(db, assignment_id, submission_id)?;
        view(&paper, &stored_answers(db, assignment_id, submission_id)?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(page: i64) -> RegionBox {
        RegionBox {
            page,
            bbox: [0.1, 0.1, 0.5, 0.2],
        }
    }

    #[test]
    fn a_papers_own_boxes_win_over_the_outline() {
        assert_eq!(source(None, "q1"), Source::Printed);
        let mut boxes = PaperBoxes {
            questions: BTreeMap::from([("q1".into(), vec![at(2)])]),
            ..PaperBoxes::default()
        };
        assert_eq!(source(Some(&boxes), "q1"), Source::Own(&[at(2)]));
        assert_eq!(source(Some(&boxes), "q2"), Source::Printed);
        boxes.own_paper = true;
        assert_eq!(source(Some(&boxes), "q2"), Source::Whole);
    }

    #[test]
    fn boxes_follow_their_page_and_a_lost_one_asks_for_a_look() {
        let boxes = PaperBoxes {
            own_paper: true,
            name_box: Some(at(1)),
            questions: BTreeMap::from([
                ("q1".into(), vec![at(1), at(2)]),
                ("q2".into(), vec![at(2)]),
            ]),
            ..PaperBoxes::default()
        };
        let swapped = boxes.on_moved_pages(|page| Some(3 - page));
        assert_eq!(swapped.questions["q1"], [at(2), at(1)]);
        assert_eq!(swapped.name_box, Some(at(2)));
        assert!(!swapped.unchecked);
        let lost = boxes.on_moved_pages(|page| (page == 1).then_some(1));
        assert_eq!(lost.questions["q1"], [at(1)]);
        assert!(!lost.questions.contains_key("q2"));
        assert!(lost.unchecked);
    }
}
