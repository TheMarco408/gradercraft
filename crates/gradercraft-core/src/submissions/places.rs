//! Where things are on one paper's own PDF: each question's answer, and the
//! name and student ID. The window that shows a whole paper uses it to scroll
//! to a question and, when grading anonymously, to cover the name.
//!
//! Every page here is a page of the paper's PDF (from 1), which is not always
//! the page of the printed assignment: a scan may have pages out of order or
//! missing. This module only reads; [`super::paper_boxes`] does the cutting.

use super::paper_boxes::{self, Source};
use super::{QuestionBoxes, SubmissionDocument, SubmissionError, asset_path, read, stored_answers};
use crate::course::Course;
use crate::crop::Regions;
use crate::outline::RegionBox;
use crate::page_match::PageLookup;
use crate::pdf::PdfDocument;
use crate::template::stored_outline;
use serde::Serialize;

/// The places on one paper's PDF (the contract's `PaperPlaces`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PaperPlaces {
    /// Every question of the paper, in order; without boxes when no single
    /// place is known for it.
    pub questions: Vec<QuestionBoxes>,
    /// Where the name and the student ID are written.
    pub identity: Vec<RegionBox>,
    /// Whether `identity` can be trusted to cover the student's name. It is
    /// false whenever that is in doubt, so that nobody relies on a cover that
    /// may be in the wrong place.
    pub identity_known: bool,
}

/// The name and ID boxes of the outline, moved to the pages of this paper.
#[derive(Default)]
struct Printed {
    boxes: Vec<RegionBox>,
    /// The outline has a name box and this paper surely has its page.
    name_found: bool,
    /// The outline has an ID box and this paper does not have its page.
    id_missing: bool,
}

/// The outline's identity boxes on this paper, or `None` when they cannot be
/// placed: the version has no outline, or the PDF cannot be opened.
fn printed_identity(
    course: &Course,
    assignment_id: &str,
    version: &str,
    paper: &SubmissionDocument,
) -> Result<Option<Printed>, SubmissionError> {
    let Some((_, regions)) = stored_outline(course, assignment_id, version)? else {
        return Ok(None);
    };
    let regions = Regions::from_json(&regions);
    // Only the page count is needed, so no page is drawn.
    let Some(pages) = asset_path(course, &paper.source_pdf)
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|pdf| PdfDocument::open(pdf).ok())
        .map(|document| document.page_count())
    else {
        return Ok(None);
    };
    // A list of printed pages that does not fit the PDF says nothing reliable.
    if !paper.printed_pages.is_empty() && paper.printed_pages.len() != pages {
        return Ok(None);
    }
    // The same rule the answers were cut by.
    let numbers: Vec<Option<u32>> = paper.printed_pages.iter().copied().map(Some).collect();
    let lookup = PageLookup::new(&numbers, pages, regions.pages);
    let moved = |region: &Option<RegionBox>| {
        let region = region.as_ref()?;
        Some(RegionBox {
            page: lookup.pdf_page(region.page)? as i64,
            bbox: region.bbox,
        })
    };
    let (name, id) = (moved(&regions.name), moved(&regions.student_id));
    // Without a list, pages were matched by position alone. With a page too
    // few or too many, the name may then be on another page than expected.
    let in_place = !paper.printed_pages.is_empty() || pages == regions.pages;
    Ok(Some(Printed {
        name_found: name.is_some() && in_place,
        id_missing: regions.student_id.is_some() && id.is_none(),
        boxes: name.into_iter().chain(id).collect(),
    }))
}

/// `GET .../places`: where the answers, name and ID are on one paper's PDF.
/// Fails with [`SubmissionError::NotFound`] when there is no such paper.
pub fn paper_places(
    course: &Course,
    assignment_id: &str,
    submission_id: i64,
) -> Result<PaperPlaces, SubmissionError> {
    let (paper, version, answers) = read(course, |db| {
        let (paper, _, version) = paper_boxes::stored(db, assignment_id, submission_id)?;
        let answers = stored_answers(db, assignment_id, submission_id)?;
        Ok((paper, version, answers))
    })?;
    let own = paper.paper_boxes.as_ref();
    let questions = answers
        .iter()
        .map(|answer| {
            let id = &answer.question.id;
            // A question shown as whole pages has segments covering every
            // page, which is not a place to scroll to or outline.
            let segments = (paper_boxes::source(own, id) != Source::Whole)
                .then(|| paper.questions.iter().find(|q| q.question_id == *id))
                .flatten()
                .map(|question| question.source_segments.as_slice())
                .unwrap_or_default();
            QuestionBoxes {
                question_id: id.clone(),
                boxes: segments
                    .iter()
                    .map(|segment| RegionBox {
                        page: segment.page_number,
                        bbox: segment.bbox_norm,
                    })
                    .collect(),
            }
        })
        .collect();

    let own_paper = own.is_some_and(|boxes| boxes.own_paper);
    // Own sheets have no printed places, so the outline says nothing there.
    let printed = if own_paper {
        None
    } else {
        printed_identity(course, assignment_id, &version, &paper)?
    }
    .unwrap_or_default();
    let named = own.is_some_and(|boxes| boxes.name_box.is_some());
    // A paper nobody has confirmed as the student's own, or with boxes lost
    // when its pages moved, is always in doubt.
    let identity_known = !own.is_some_and(|boxes| boxes.unchecked)
        && (own.is_some_and(|boxes| boxes.no_name)
            || ((named || printed.name_found) && !printed.id_missing));

    let mut identity: Vec<RegionBox> = own
        .into_iter()
        .flat_map(|boxes| boxes.identity_boxes())
        .cloned()
        .collect();
    identity.extend(printed.boxes);
    Ok(PaperPlaces {
        questions,
        identity,
        identity_known,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::submissions::{PaperBoxes, SourceSegment, SubmissionQuestion, publish};
    use crate::template::{add_asset, upsert_outline};
    use serde_json::json;
    use std::collections::{BTreeMap, HashMap};
    use std::path::Path;

    const KEY: &str = "---\ntitle: Quiz\n---\n\n- (4 points) One\n  - **Correct**\n    - a\n\n- (6 points) Two\n  - **Correct**\n    - b\n";
    const NAME: [f64; 4] = [0.1, 0.02, 0.5, 0.06];
    const ID: [f64; 4] = [0.6, 0.02, 0.3, 0.06];
    const ANSWER: [f64; 4] = [0.1, 0.2, 0.8, 0.25];

    fn at(page: i64, bbox: [f64; 4]) -> RegionBox {
        RegionBox { page, bbox }
    }

    /// A course whose assignment `a` prints three pages, with the name on
    /// page 1 and the student ID on page 2.
    fn course() -> (tempfile::TempDir, Course) {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
        let regions = json!({
            "source": { "file": "t.pdf", "pages": 3, "page_size": [612.0, 792.0] },
            "fields": {
                "name": { "page": 1, "bbox": NAME },
                "student_id": { "page": 2, "bbox": ID },
            },
            "questions": [],
        });
        course
            .write(|db| {
                db.execute("INSERT INTO assignments VALUES ('a', 'Quiz', ?1)", [KEY])?;
                Ok(upsert_outline(db, "a", "", "unused.pdf", &regions)?)
            })
            .unwrap();
        (dir, course)
    }

    /// Where a paper of `pages` PDF pages is, with question 1 cut from page 1
    /// and nothing cut for question 2.
    fn places(pages: usize, printed_pages: &[u32], boxes: Option<PaperBoxes>) -> PaperPlaces {
        let (_dir, course) = course();
        let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/Assignment Template/Course Default Assignment.pdf");
        let picked: Vec<usize> = (0..pages).collect();
        let pdf = crate::pdf::split_pages(&std::fs::read(sample).unwrap(), &picked).unwrap();
        let paper = SubmissionDocument {
            source_pdf: add_asset(&course, &pdf, "pdf").unwrap(),
            printed_pages: printed_pages.to_vec(),
            paper_boxes: boxes,
            questions: vec![SubmissionQuestion {
                question_id: "q1".into(),
                source_segments: vec![SourceSegment {
                    page_number: 1,
                    bbox_norm: ANSWER,
                }],
                ..SubmissionQuestion::default()
            }],
            ..SubmissionDocument::default()
        };
        let id = publish(&course, "a", paper, &HashMap::new(), "scan").unwrap();
        paper_places(&course, "a", id).unwrap()
    }

    fn boxes_of(places: &PaperPlaces) -> Vec<(&str, Vec<RegionBox>)> {
        places
            .questions
            .iter()
            .map(|q| (q.question_id.as_str(), q.boxes.clone()))
            .collect()
    }

    #[test]
    fn a_printed_papers_places_are_its_cuts_and_the_outlines_fields() {
        let found = places(3, &[], None);
        assert_eq!(
            boxes_of(&found),
            [("q1", vec![at(1, ANSWER)]), ("q2", vec![])]
        );
        assert_eq!(found.identity, [at(1, NAME), at(2, ID)]);
        assert!(found.identity_known);
    }

    #[test]
    fn fields_follow_their_printed_page_and_a_missing_one_is_in_doubt() {
        let moved = places(3, &[3, 1, 2], None);
        assert_eq!(moved.identity, [at(2, NAME), at(3, ID)]);
        assert!(moved.identity_known);

        let no_name_page = places(2, &[2, 3], None);
        assert_eq!(no_name_page.identity, [at(1, ID)]);
        assert!(!no_name_page.identity_known);

        let no_id_page = places(2, &[1, 3], None);
        assert_eq!(no_id_page.identity, [at(1, NAME)]);
        assert!(!no_id_page.identity_known);
    }

    #[test]
    fn a_page_count_that_does_not_fit_leaves_the_name_in_doubt() {
        // Two of three pages, and the scan could not say which they are.
        let short = places(2, &[], None);
        assert_eq!(short.identity, [at(1, NAME), at(2, ID)]);
        assert!(!short.identity_known);
    }

    #[test]
    fn boxes_drawn_on_a_printed_paper_are_added() {
        let drawn = PaperBoxes {
            name_box: Some(at(2, ANSWER)),
            questions: BTreeMap::from([("q1".into(), vec![at(1, ANSWER)])]),
            ..PaperBoxes::default()
        };
        // The outline's name page is missing, but the name was boxed here.
        let found = places(2, &[2, 3], Some(drawn.clone()));
        assert_eq!(found.identity, [at(2, ANSWER), at(1, ID)]);
        assert!(found.identity_known);
        assert_eq!(boxes_of(&found)[0], ("q1", vec![at(1, ANSWER)]));
    }

    #[test]
    fn own_sheets_have_only_the_boxes_drawn_on_them() {
        let mut own = PaperBoxes {
            own_paper: true,
            ..PaperBoxes::default()
        };
        // Question 1's stored segment is then a whole page, not a place.
        let without = places(1, &[], Some(own.clone()));
        assert_eq!(boxes_of(&without), [("q1", vec![]), ("q2", vec![])]);
        assert!(without.identity.is_empty());
        assert!(!without.identity_known);

        own.name_box = Some(at(1, NAME));
        own.questions = BTreeMap::from([("q1".into(), vec![at(1, ANSWER)])]);
        let with = places(1, &[], Some(own));
        assert_eq!(boxes_of(&with)[0], ("q1", vec![at(1, ANSWER)]));
        assert_eq!(with.identity, [at(1, NAME)]);
        assert!(with.identity_known);
    }

    #[test]
    fn no_name_is_known_and_an_unchecked_paper_never_is() {
        let mut boxes = PaperBoxes {
            own_paper: true,
            no_name: true,
            ..PaperBoxes::default()
        };
        assert!(places(1, &[], Some(boxes.clone())).identity_known);
        boxes.unchecked = true;
        assert!(!places(1, &[], Some(boxes)).identity_known);
        assert!(!places(1, &[], Some(PaperBoxes::suspected())).identity_known);
    }

    #[test]
    fn an_unknown_paper_is_not_found() {
        let (_dir, course) = course();
        assert!(matches!(
            paper_places(&course, "a", 99),
            Err(SubmissionError::NotFound(_))
        ));
    }
}
