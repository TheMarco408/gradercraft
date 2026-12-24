//! Answers' pictures, with nothing in them that says whose they are.

use super::Class;
use super::identities::{Identity, Wanted};
use super::redaction::{IdentityAreas, cleared, written_darkly};
use crate::canvas::send::held;
use crate::course::Course;
use crate::crop::Regions;
use crate::outline::RegionBox;
use crate::pdf::RenderedPage;
use crate::submissions::paper_boxes::{Source, source};
use crate::submissions::{
    self, Answer, PaperBoxes, SourceSegment, SubmissionDocument, SubmissionError,
    SubmissionQuestion, asset_path,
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

    /// The picture as it was cut out of the page. None for a question that
    /// shows its whole pages: that is every answer at once, not this one.
    pub fn original(&self, answer: &Answer) -> Result<Option<Vec<u8>>, SubmissionError> {
        let paper = self.paper(answer.submission_id)?;
        if source(paper.document.paper_boxes.as_ref(), &answer.question.id) == Source::Whole {
            return Ok(None);
        }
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
        let own = paper.document.paper_boxes.as_ref();
        let from = source(own, question_id);
        if !may_leave(own, &from) {
            return Ok(Cleared::Withheld);
        }
        let clear = decoded(&bytes).and_then(|picture| {
            if matches!(from, Source::Own(_)) {
                // Places on the paper's own pages, where the outline's name
                // box means nothing: the one drawn there counts.
                let areas = IdentityAreas {
                    boxes: own
                        .into_iter()
                        .flat_map(PaperBoxes::identity_boxes)
                        .cloned()
                        .collect(),
                    dark: paper.areas.dark,
                };
                return cleared(&picture, &question.source_segments, &areas, &paper.wanted);
            }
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

/// Whether a picture cut this way may be offered to an AI at all, before
/// names are looked for in it.
///
/// On their own paper students write their name anywhere, and the outline
/// cannot say where. So whole pages never leave, and a drawn box only does
/// once a person marked the name or said there is none, and when it does not
/// reach into the name.
fn may_leave(boxes: Option<&PaperBoxes>, from: &Source<'_>) -> bool {
    let (Some(boxes), Source::Own(drawn)) = (boxes, from) else {
        return *from == Source::Printed;
    };
    if boxes.name_box.is_none() && !boxes.no_name {
        return false;
    }
    let apart = |a: &RegionBox, b: &RegionBox| {
        let ([ax, ay, aw, ah], [bx, by, bw, bh]) = (a.bbox, b.bbox);
        a.page != b.page || ax + aw <= bx || bx + bw <= ax || ay + ah <= by || by + bh <= ay
    };
    boxes
        .identity_boxes()
        .all(|name| drawn.iter().all(|region| apart(name, region)))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_paper_leaves_only_when_the_name_is_accounted_for() {
        let at = |page, y| RegionBox {
            page,
            bbox: [0.1, y, 0.8, 0.2],
        };
        let drawn = [at(1, 0.3)];
        let mut boxes = PaperBoxes {
            own_paper: true,
            ..PaperBoxes::default()
        };
        let leaves = |boxes: &PaperBoxes| may_leave(Some(boxes), &Source::Own(&drawn));
        assert!(!leaves(&boxes), "nobody said where the name is");
        boxes.name_box = Some(at(1, 0.0));
        assert!(leaves(&boxes));
        boxes.name_box = Some(at(1, 0.4));
        assert!(!leaves(&boxes), "the answer reaches into the name");
        boxes.name_box = Some(at(2, 0.4));
        assert!(leaves(&boxes));
        boxes.name_box = None;
        boxes.no_name = true;
        assert!(leaves(&boxes));
        assert!(!may_leave(Some(&boxes), &Source::Whole));
        assert!(may_leave(None, &Source::Printed));
    }
}
