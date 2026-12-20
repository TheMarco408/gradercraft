//! Answers' pictures, with nothing in them that says whose they are.

use super::Class;
use super::identities::{Identity, Wanted};
use super::redaction::{IdentityAreas, cleared, written_darkly};
use crate::canvas::send::held;
use crate::course::Course;
use crate::crop::Regions;
use crate::outline::RegionBox;
use crate::pdf::RenderedPage;
use crate::submissions::{
    self, Answer, SourceSegment, SubmissionDocument, SubmissionError, SubmissionQuestion,
    asset_path,
};
use crate::template;
use gradercraft_vision::Rgb;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// An answer's picture as someone outside may see it.
pub(crate) enum Cleared {
    /// There is no picture.
    None,
    /// It may show who the student is.
    Withheld,
    Ready {
        png: Vec<u8>,
        painted: bool,
    },
}

/// What a paper's pictures are cleared with.
struct Paper {
    wanted: Wanted,
    areas: IdentityAreas,
    document: SubmissionDocument,
    regions: Regions,
}

impl Paper {
    fn question(&self, id: &str) -> Option<&SubmissionQuestion> {
        self.document
            .questions
            .iter()
            .find(|question| question.question_id == id)
    }
}

/// The pictures of one assignment's answers.
pub(crate) struct Pictures<'a> {
    course: &'a Course,
    assignment_id: &'a str,
    class: Class,
    papers: Mutex<HashMap<i64, Arc<Paper>>>,
}

impl<'a> Pictures<'a> {
    pub fn of(course: &'a Course, assignment_id: &'a str) -> Result<Self, SubmissionError> {
        Ok(Self {
            course,
            assignment_id,
            class: Class::of(course, assignment_id)?,
            papers: Mutex::default(),
        })
    }

    /// The picture as it was cut out of the page.
    pub fn original(&self, answer: &Answer) -> Result<Option<Vec<u8>>, SubmissionError> {
        let paper = self.paper(answer.submission_id)?;
        Ok(paper
            .question(&answer.question.id)
            .and_then(|question| self.file(question)))
    }

    pub fn cleared(&self, answer: &Answer) -> Result<Cleared, SubmissionError> {
        let question_id = &answer.question.id;
        let paper = self.paper(answer.submission_id)?;
        let Some(question) = paper.question(question_id) else {
            return Ok(Cleared::None);
        };
        let Some(bytes) = self.file(question) else {
            return Ok(Cleared::None);
        };
        let clear = decoded(&bytes).and_then(|picture| {
            let segments = on_printed_pages(
                &paper.document,
                &paper.regions,
                question_id,
                &question.source_segments,
            );
            cleared(&picture, &segments, &paper.areas, &paper.wanted)
        });
        let Some((clear, painted)) = clear else {
            return Ok(Cleared::Withheld);
        };
        // Encoded anew even when nothing was painted: what the stored file
        // says besides its pixels stays here.
        let png = RenderedPage {
            width: clear.width as u32,
            height: clear.height as u32,
            rgb: clear.data,
        }
        .to_png()
        .map_err(|e| SubmissionError::Failed(e.to_string()))?;
        Ok(Cleared::Ready { png, painted })
    }

    fn file(&self, question: &SubmissionQuestion) -> Option<Vec<u8>> {
        let path = asset_path(self.course, question.response_image_path.as_deref()?)?;
        std::fs::read(path).ok()
    }

    fn paper(&self, submission_id: i64) -> Result<Arc<Paper>, SubmissionError> {
        if let Some(paper) = held(&self.papers).get(&submission_id) {
            return Ok(paper.clone());
        }
        let document = submissions::document(self.course, self.assignment_id, submission_id)?;
        let version = document.assignment_version.as_deref().unwrap_or_default();
        let regions = template::stored_outline(self.course, self.assignment_id, version)?
            .map(|(_, regions)| Regions::from_json(&regions))
            .unwrap_or_default();
        let dark = [&document.name_image_path, &document.id_image_path]
            .into_iter()
            .flatten()
            .filter_map(|path| std::fs::read(asset_path(self.course, path)?).ok())
            .filter_map(|bytes| decoded(&bytes))
            .any(|picture| written_darkly(&picture));
        let nobody = Identity::default();
        let writer = self.class.writers.get(&submission_id).unwrap_or(&nobody);
        let paper = Arc::new(Paper {
            wanted: Wanted::new(writer, &self.class.everyone),
            areas: IdentityAreas {
                boxes: regions
                    .name
                    .iter()
                    .chain(&regions.student_id)
                    .cloned()
                    .collect(),
                dark,
            },
            document,
            regions,
        });
        held(&self.papers).insert(submission_id, paper.clone());
        Ok(paper)
    }
}

/// An answer's segments with the page each was printed on, as the outline
/// counts pages, instead of the page of the paper's PDF.
fn on_printed_pages(
    document: &SubmissionDocument,
    regions: &Regions,
    question_id: &str,
    segments: &[SourceSegment],
) -> Vec<SourceSegment> {
    let boxes: &[RegionBox] = regions
        .questions
        .iter()
        .find(|(id, _)| id == question_id)
        .map_or(&[], |(_, boxes)| boxes);
    segments
        .iter()
        .map(|segment| {
            let in_outline = boxes
                .iter()
                .find(|region| region.bbox == segment.bbox_norm)
                .map(|region| region.page);
            let by_number = usize::try_from(segment.page_number - 1)
                .ok()
                .and_then(|index| document.printed_pages.get(index))
                .map(|&page| i64::from(page));
            SourceSegment {
                page_number: in_outline.or(by_number).unwrap_or(segment.page_number),
                bbox_norm: segment.bbox_norm,
            }
        })
        .collect()
}

fn decoded(bytes: &[u8]) -> Option<Rgb> {
    let image = image::load_from_memory(bytes).ok()?.to_rgb8();
    Some(Rgb {
        width: image.width() as usize,
        height: image.height() as usize,
        data: image.into_raw(),
    })
}
