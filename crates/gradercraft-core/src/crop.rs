//! Cutting a student's paper into its answers along the outline's boxes.
//!
//! Answers are never read here; the name and ID are, to say whose paper it is, and
//! so is a choice marked on a multiple-choice question.

use crate::assignments;
use crate::choice_reading::choice_questions;
use crate::course::{Course, CourseError};
use crate::outline::{self, RegionBox, region_box};
use crate::outline_edit::{question_id, segments_of};
use crate::page_match::{PageLookup, in_parallel};
use crate::pdf::{PdfDocument, PdfError, RenderedPage};
use crate::qa::parse_qa_markdown;
use crate::scans::ScanStudent;
use crate::submissions::{SourceSegment, SubmissionDocument, SubmissionError, SubmissionQuestion};
use crate::template;
use gradercraft_vision::Rgb;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(crate) const CROP_DPI: u32 = 200;

/// The boxes of one version's outline, as papers are cut by them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Regions {
    /// How many pages the printed assignment has.
    pub pages: usize,
    pub name: Option<RegionBox>,
    pub student_id: Option<RegionBox>,
    /// Each graded question's boxes, in the order they are joined.
    pub questions: Vec<(String, Vec<RegionBox>)>,
}

impl Regions {
    pub fn from_json(regions: &Value) -> Self {
        Self {
            pages: regions["source"]["pages"].as_u64().unwrap_or(0) as usize,
            name: region_box(&regions["fields"]["name"]),
            student_id: region_box(&regions["fields"]["student_id"]),
            questions: regions["questions"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .enumerate()
                .map(|(index, raw)| (question_id(raw, index), segments_of(raw)))
                .collect(),
        }
    }

    fn boxes(&self) -> impl Iterator<Item = &RegionBox> {
        self.questions
            .iter()
            .flat_map(|(_, segments)| segments)
            .chain(&self.name)
            .chain(&self.student_id)
    }
}

/// What a paper is cut with.
#[derive(Debug, Clone)]
pub struct CropInputs {
    pub regions: Regions,
    pub title: String,
    pub version: Option<String>,
    /// The student the paper was uploaded for: no name is read then.
    pub student: Option<ScanStudent>,
    /// The version's blank PDF, and its multiple-choice questions as
    /// (id, wording): marked choices are read against it.
    pub template: String,
    pub choice_questions: Vec<(String, String)>,
}

fn invalid(message: impl Into<String>) -> SubmissionError {
    SubmissionError::Invalid(message.into())
}

/// Check that a paper of `version` can be cut, for `student_id` when the
/// paper is one student's. The error says what is missing.
pub fn crop_inputs(
    course: &Course,
    assignment_id: &str,
    version: Option<&str>,
    student_id: Option<&str>,
) -> Result<CropInputs, SubmissionError> {
    let source = assignments::source(course, assignment_id)?;
    let key = parse_qa_markdown(&source).map_err(|e| invalid(e.message))?;
    let label = version.unwrap_or_default();
    if !outline::outline_versions(&key).iter().any(|v| v == label) {
        return Err(invalid(
            "Choose the assignment version for this submission.",
        ));
    }
    let (template, regions) = template::stored_outline(course, assignment_id, label)?
        .map(|(template, regions)| (template, Regions::from_json(&regions)))
        .filter(|(_, regions)| !regions.questions.is_empty())
        .ok_or_else(|| invalid("Draw the outline before creating submissions."))?;
    let student = match student_id {
        None => None,
        Some(sid) => {
            let student = roster(course)?
                .into_iter()
                .find(|student| student.student_id == sid)
                .ok_or_else(|| invalid(format!("No student on the roster has SID {sid}.")))?;
            check_has_no_paper(course, assignment_id, &student)?;
            Some(student)
        }
    };
    Ok(CropInputs {
        regions,
        title: assignments::title_of(&key),
        version: version.map(str::to_string),
        student,
        template,
        choice_questions: choice_questions(outline::version_questions(&key, label)),
    })
}

/// A paper for one student is refused when they have one.
pub(crate) fn check_has_no_paper(
    course: &Course,
    assignment_id: &str,
    student: &ScanStudent,
) -> Result<(), SubmissionError> {
    let taken = course
        .submissions(assignment_id)?
        .iter()
        .any(|submission| submission.student_id == student.student_id);
    if taken {
        return Err(invalid(format!(
            "{} already has a submission.",
            student.name
        )));
    }
    Ok(())
}

/// The roster as papers are matched to it: student IDs and whole names.
pub fn roster(course: &Course) -> Result<Vec<ScanStudent>, CourseError> {
    Ok(course
        .students()?
        .into_iter()
        .map(|student| ScanStudent {
            name: [student.first_name.as_str(), student.last_name.as_str()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
            student_id: student.sid,
        })
        .collect())
}

/// A picture cut from a paper, and where from.
#[derive(Debug, Clone, PartialEq)]
pub struct Crop {
    pub image: Rgb,
    pub segments: Vec<SourceSegment>,
}

/// A paper cut up, before it is kept.
#[derive(Debug, Clone)]
pub struct CutPaper {
    pub name: Option<Crop>,
    pub student_id: Option<Crop>,
    /// Each question with a box, and its picture; `None` when its page is
    /// missing from the paper.
    pub answers: Vec<(String, Option<Crop>)>,
    pub printed_pages: Vec<u32>,
    pub extra_pages: Vec<i64>,
}

/// The pixels of a box given as fractions of the page, cut to the page.
fn cut_box(page: &Rgb, [x, y, width, height]: [f64; 4]) -> Option<Rgb> {
    let pixel = |value: f64, size: usize| {
        (value * size as f64)
            .round_ties_even()
            .clamp(0.0, size as f64) as usize
    };
    let (left, right) = (pixel(x, page.width), pixel(x + width, page.width));
    let (top, bottom) = (pixel(y, page.height), pixel(y + height, page.height));
    page.crop(
        left,
        top,
        right.saturating_sub(left),
        bottom.saturating_sub(top),
    )
}

/// Join pictures one under the other on white.
fn stacked(mut crops: Vec<Rgb>) -> Option<Rgb> {
    if crops.len() < 2 {
        return crops.pop();
    }
    let width = crops.iter().map(|crop| crop.width).max()?;
    let height = crops.iter().map(|crop| crop.height).sum();
    let mut image = Rgb::filled(width, height, [255; 3]);
    let mut top = 0;
    for crop in &crops {
        image.paste(crop, 0, top);
        top += crop.height;
    }
    Some(image)
}

/// Cut a paper's PDF along the outline.
///
/// `printed` is the printed page each PDF page is, when known: boxes are
/// then cut from the page they were printed on, so a paper missing a page
/// leaves that page's questions without a picture instead of giving them the
/// next page's answers. Without it, pages go by position.
pub fn cut_paper(
    pdf: &[u8],
    regions: &Regions,
    printed: &[Option<u32>],
) -> Result<CutPaper, PdfError> {
    let document = PdfDocument::open(pdf.to_vec())?;
    let lookup = PageLookup::new(printed, document.page_count(), regions.pages);
    let wanted: Vec<usize> = regions
        .boxes()
        .filter_map(|region| lookup.pdf_page(region.page))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let pages: BTreeMap<usize, Rgb> = in_parallel(&wanted, |&page| {
        let drawn = document.render_page(page - 1, CROP_DPI)?;
        Ok((
            page,
            Rgb {
                width: drawn.width as usize,
                height: drawn.height as usize,
                data: drawn.rgb,
            },
        ))
    })
    .into_iter()
    .collect::<Result<_, PdfError>>()?;
    let cut = |boxes: &[RegionBox]| -> Option<Crop> {
        let (images, segments): (Vec<Rgb>, Vec<SourceSegment>) = boxes
            .iter()
            .filter_map(|region| {
                let page = lookup.pdf_page(region.page)?;
                let image = cut_box(pages.get(&page)?, region.bbox)?;
                // Where a grader finds the answer: the page of this PDF.
                let segment = SourceSegment {
                    page_number: page as i64,
                    bbox_norm: region.bbox,
                };
                Some((image, segment))
            })
            .unzip();
        Some(Crop {
            image: stacked(images)?,
            segments,
        })
    };
    Ok(CutPaper {
        name: cut(regions.name.as_slice()),
        student_id: cut(regions.student_id.as_slice()),
        answers: regions
            .questions
            .iter()
            .map(|(id, boxes)| (id.clone(), cut(boxes)))
            .collect(),
        printed_pages: lookup.printed_pages(),
        extra_pages: lookup
            .extra_pages(regions.pages)
            .into_iter()
            .map(|page| page as i64)
            .collect(),
    })
}

/// Each answer picture's width and height in pixels, by question.
pub type PictureSizes = HashMap<String, (u32, u32)>;

/// Keep a picture in the course's assets: its path.
pub(crate) fn keep_picture(course: &Course, image: &Rgb) -> Result<String, SubmissionError> {
    let png = RenderedPage {
        width: image.width as u32,
        height: image.height as u32,
        rgb: image.data.clone(),
    }
    .to_png()
    .map_err(|e| SubmissionError::Failed(e.to_string()))?;
    Ok(template::add_asset(course, &png, "png")?)
}

/// Keep a cut paper's pictures and PDF in the course's assets: the document
/// to publish, and each answer picture's size.
pub fn keep_paper(
    course: &Course,
    pdf: &[u8],
    inputs: &CropInputs,
    paper: CutPaper,
) -> Result<(SubmissionDocument, PictureSizes), SubmissionError> {
    let mut sizes = HashMap::new();
    let mut questions = Vec::new();
    // Writing a picture takes longer than cutting it.
    let pictures = in_parallel(&paper.answers, |(_, crop)| {
        crop.as_ref()
            .map(|crop| keep_picture(course, &crop.image))
            .transpose()
    });
    for ((question_id, crop), picture) in paper.answers.into_iter().zip(pictures) {
        let mut question = SubmissionQuestion {
            question_id,
            ..SubmissionQuestion::default()
        };
        if let Some(crop) = crop {
            question.response_image_path = picture?;
            question.source_segments = crop.segments;
            sizes.insert(
                question.question_id.clone(),
                (crop.image.width as u32, crop.image.height as u32),
            );
        }
        questions.push(question);
    }
    let keep = |crop: &Option<Crop>| {
        crop.as_ref()
            .map(|crop| keep_picture(course, &crop.image))
            .transpose()
    };
    let student = inputs.student.clone();
    let document = SubmissionDocument {
        student_name: student.as_ref().map(|s| s.name.clone()).unwrap_or_default(),
        student_id: student.map(|s| s.student_id).unwrap_or_default(),
        assignment_title: inputs.title.clone(),
        assignment_version: inputs.version.clone(),
        source_pdf: template::add_asset(course, pdf, "pdf")?,
        name_image_path: keep(&paper.name)?,
        id_image_path: keep(&paper.student_id)?,
        extra_pages: paper.extra_pages,
        printed_pages: paper.printed_pages,
        questions,
        ..SubmissionDocument::default()
    };
    Ok((document, sizes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_cut_to_the_page_and_boxes_stack_on_white() {
        let mut page = Rgb::filled(100, 200, [255; 3]);
        page.paste(&Rgb::filled(10, 10, [0; 3]), 90, 190);
        let corner = cut_box(&page, [0.9, 0.95, 0.5, 0.5]).unwrap();
        assert_eq!((corner.width, corner.height), (10, 10));
        assert!(corner.data.iter().all(|&v| v == 0));
        assert!(cut_box(&page, [1.0, 0.0, 0.1, 0.1]).is_none());

        let joined = stacked(vec![corner, Rgb::filled(20, 5, [9; 3])]).unwrap();
        assert_eq!((joined.width, joined.height), (20, 15));
        assert_eq!(&joined.data[10 * 3..10 * 3 + 3], &[255; 3]);
    }
}
