//! The student-facing assignment PDF and where its parts are.
//!
//! `render` makes the PDF of an answer key with the style an assignment is
//! printed with; `assignment_layout` says where its header and questions are,
//! so the browser can edit them in place on the preview.
//!
//! A saved style prints whole: its own header page or built header and
//! footer, its page size and its answer boxes (`pdf::generate::AppliedStyle`).

use crate::assignments::AssignmentError;
use crate::course::{Course, CourseError};
use crate::pdf::generate::answer_boxes::LINE_SPACING;
use crate::pdf::generate::{
    AppliedStyle, AssignmentStyle, GenerateError, GeneratedAssignment, LayoutBox,
    render_assignment_styled,
};
use crate::qa::{QaDocument, Space};
use crate::styles::{self, StyleError};
use rusqlite::OptionalExtension;
use serde::Serialize;

/// Why a PDF or template could not be made, with the message for the teacher.
#[derive(Debug, thiserror::Error)]
pub enum TemplateError {
    /// Something that cannot be used as asked (422).
    #[error("{0}")]
    Invalid(String),
    /// Something that is not there (404).
    #[error("{0}")]
    NotFound(String),
    /// What is stored clashes with the request (409).
    #[error("{0}")]
    Conflict(String),
    /// The server could not do its work (500).
    #[error("{0}")]
    Internal(String),
    #[error(transparent)]
    Assignment(#[from] AssignmentError),
    #[error(transparent)]
    Course(#[from] CourseError),
}

impl From<rusqlite::Error> for TemplateError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Course(CourseError::Database(e))
    }
}

impl From<StyleError> for TemplateError {
    fn from(e: StyleError) -> Self {
        match e {
            StyleError::Invalid(message) => Self::Invalid(message),
            StyleError::NotFound(message) => Self::NotFound(message),
            StyleError::Conflict(message) => Self::Conflict(message),
            StyleError::Course(e) => Self::Course(e),
            StyleError::Parse(e) => Self::Invalid(e.message),
            StyleError::Failed(message) => Self::Internal(message),
            StyleError::Io(e) => {
                Self::Internal(format!("The course's files could not be used: {e}"))
            }
        }
    }
}

impl From<GenerateError> for TemplateError {
    fn from(e: GenerateError) -> Self {
        match e {
            GenerateError::Invalid(message) => Self::Invalid(message),
            GenerateError::Write(_) => Self::Internal(
                "Could not generate the PDF. Check server storage and try again.".into(),
            ),
        }
    }
}

impl From<std::io::Error> for TemplateError {
    fn from(e: std::io::Error) -> Self {
        Self::Internal(format!("The course's files could not be used: {e}"))
    }
}

/// Find an answer key's `assets/...` images in the course's assets
/// (`workspace_images`).
pub fn course_images(course: &Course) -> impl Fn(&str) -> Result<Vec<u8>, String> + '_ {
    move |src| {
        let missing = || {
            format!("Image not found: {src}. Remove it and add the picture again in the editor.")
        };
        if !src.starts_with("assets/") {
            return Err(missing());
        }
        let path = styles::asset_path(course, src).map_err(|_| missing())?;
        std::fs::read(path).map_err(|_| missing())
    }
}

/// How a saved style prints (`applied_style`): the style with its header
/// page, or `None` (the standard look) for `None` or an empty id. A style
/// that is not in the course, or whose header page is gone, is not found.
pub fn applied_style(
    course: &Course,
    style_id: Option<&str>,
) -> Result<Option<AppliedStyle>, TemplateError> {
    let Some(style_id) = style_id.filter(|id| !id.is_empty()) else {
        return Ok(None);
    };
    let stored = styles::get(course, style_id)?;
    let source_pdf = if stored.source.is_empty() {
        None
    } else {
        Some(std::fs::read(styles::asset_path(course, &stored.source)?)?)
    };
    Ok(Some(AppliedStyle {
        style: stored.style,
        source_pdf,
    }))
}

/// The style an assignment's template was last generated with.
pub fn assignment_style_id(
    course: &Course,
    assignment_id: &str,
) -> Result<Option<String>, CourseError> {
    course.read(|db| {
        Ok(db
            .query_row(
                "SELECT style_id FROM assignment_styles WHERE assignment_id=?1",
                [assignment_id],
                |row| row.get(0),
            )
            .optional()?)
    })
}

/// The PDF of an answer key (`render_assignment`): `version` (the first when
/// `None`) printed with the style `style_id` (the standard look when `None`).
pub fn render(
    course: &Course,
    document: &QaDocument,
    version: Option<&str>,
    style_id: Option<&str>,
) -> Result<GeneratedAssignment, TemplateError> {
    // Without versions the key's one version is "A".
    if document.versions.is_empty() && version.is_some_and(|v| v != "A") {
        return Err(TemplateError::Invalid(
            "Choose an available assignment version.".into(),
        ));
    }
    let applied = applied_style(course, style_id)?;
    let images = course_images(course);
    Ok(render_assignment_styled(
        document,
        version,
        Some(&images),
        AssignmentStyle::default(),
        applied.as_ref(),
    )?)
}

/// A box on one page, each side a fraction (0 to 1) of the page from the
/// top-left corner (the contract's `LayoutBox`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PageBox {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl From<LayoutBox> for PageBox {
    fn from(b: LayoutBox) -> Self {
        Self {
            page: b.page,
            x: b.x,
            y: b.y,
            width: b.width,
            height: b.height,
        }
    }
}

/// A part of a question, or the question itself without its parts.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayoutPart {
    pub id: String,
    #[serde(rename = "box")]
    pub area: PageBox,
    /// Where the question's own text is printed.
    pub text_box: PageBox,
    /// Where students write, when it is a writing space (not choices or parts).
    pub space_box: Option<PageBox>,
    /// Its height in ruled lines, to one decimal.
    pub space_lines: Option<f64>,
    /// What the answer key asks for: lines, "rest" (of the page), or `None`.
    pub space: Option<Space>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayoutQuestion {
    #[serde(flatten)]
    pub question: LayoutPart,
    pub parts: Vec<LayoutPart>,
}

/// The contract's `AssignmentLayout`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AssignmentLayout {
    pub pages: usize,
    pub page_size: (f64, f64),
    /// Page 1's header: the title, name and ID lines, and the instructions.
    pub header: PageBox,
    pub questions: Vec<LayoutQuestion>,
    /// One ruled line of answer space, as a fraction of the page height.
    pub line_height: f64,
}

fn round_to(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (value * scale).round_ties_even() / scale
}

/// Where everything is on a generated assignment (`assignment_layout`).
pub fn assignment_layout(generated: &GeneratedAssignment) -> AssignmentLayout {
    let layout = &generated.layout;
    let part = |id: &str,
                page: usize,
                rect,
                prompt_rect,
                answer_rect: Option<crate::pdf::generate::Rect>,
                space: Option<Space>| LayoutPart {
        id: id.to_string(),
        area: layout.box_of(page, rect).into(),
        text_box: layout.box_of(page, prompt_rect).into(),
        space_box: answer_rect.map(|r| layout.box_of(page, r).into()),
        space_lines: answer_rect.map(|r| round_to(r.height() / LINE_SPACING, 1)),
        space: answer_rect.and(space),
    };
    let questions = layout
        .drawn
        .iter()
        .map(|drawn| LayoutQuestion {
            question: part(
                &drawn.id,
                drawn.page_number,
                drawn.rect,
                drawn.prompt_rect,
                drawn.answer_rect,
                drawn.space,
            ),
            parts: drawn
                .subquestions
                .iter()
                .map(|p| {
                    part(
                        &p.id,
                        drawn.page_number,
                        p.rect,
                        p.prompt_rect,
                        p.answer_rect,
                        p.space,
                    )
                })
                .collect(),
        })
        .collect();
    AssignmentLayout {
        pages: generated.pages,
        page_size: (layout.page_w, layout.page_h),
        header: layout.box_of(1, layout.fields.header).into(),
        questions,
        line_height: round_to(LINE_SPACING / layout.page_h, 5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qa::parse_qa_markdown;

    const KEY: &str = "---\ntitle: Quiz 1\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n\n- (4 points) Explain.\n  - (2 points) First\n  - (2 points) Second\n";

    fn scratch() -> (tempfile::TempDir, Course) {
        let dir = tempfile::tempdir().unwrap();
        let course = Course::create(&dir.path().join("c"), Some("t")).unwrap();
        (dir, course)
    }

    #[test]
    fn the_layout_says_where_the_header_questions_and_parts_are() {
        let (_dir, course) = scratch();
        let document = parse_qa_markdown(KEY).unwrap();
        let generated = render(&course, &document, None, None).unwrap();
        assert!(generated.pdf.starts_with(b"%PDF"));
        let layout = assignment_layout(&generated);
        assert_eq!(layout.pages, generated.pages);
        assert_eq!(layout.page_size, (612.0, 792.0));
        assert_eq!(layout.line_height, 0.02778);
        assert_eq!(layout.header.page, 1);
        assert_eq!((layout.header.x, layout.header.y), (0.0, 0.0));
        assert_eq!(layout.questions.len(), 2);
        let [first, second] = &layout.questions[..] else {
            panic!()
        };
        assert_eq!(first.question.id, "q1");
        assert!(first.parts.is_empty());
        assert!(first.question.space_box.is_some());
        assert!(first.question.space_lines.unwrap() > 0.0);
        assert!(first.question.box_inside_page());
        assert_eq!(second.parts.len(), 2);
        assert_eq!(second.parts[0].id, "q2a");
        // Questions run down the page, in order.
        assert!(second.question.area.y > first.question.area.y);
        let json = serde_json::to_value(&layout).unwrap();
        assert!(json["questions"][0]["box"].is_object());
        assert!(json["questions"][0]["parts"].is_array());
        assert!(json["questions"][1]["space_box"].is_null());
    }

    #[test]
    fn a_saved_style_prints_its_built_header_and_footer() {
        let (_dir, course) = scratch();
        let style = styles::create(
            &course,
            styles::NewStyle {
                name: "Department".into(),
                page: None,
                header: None,
                name_field: None,
                student_id_field: None,
                title: None,
                boxes: Default::default(),
                built: Some(styles::BuiltHeader::starter()),
                font: "serif".into(),
            },
        )
        .unwrap();
        let document = parse_qa_markdown(KEY).unwrap();
        let plain = render(&course, &document, None, None).unwrap();
        let styled = render(&course, &document, None, Some(&style.id)).unwrap();
        let texts = |made: &GeneratedAssignment| made.page_ops[0].texts().join("|");
        // The starter header's rows and its "Page 1 of N" footer are printed
        // only with the style.
        assert!(texts(&styled).contains("Course name"), "{}", texts(&styled));
        assert!(texts(&styled).contains("Page 1 of"), "{}", texts(&styled));
        assert!(!texts(&plain).contains("Course name"));
        assert!(styled.pdf.starts_with(b"%PDF"));
    }

    impl LayoutPart {
        fn box_inside_page(&self) -> bool {
            let b = self.area;
            b.x >= 0.0 && b.y >= 0.0 && b.x + b.width <= 1.0001 && b.y + b.height <= 1.0001
        }
    }

    #[test]
    fn an_unavailable_version_or_style_is_refused() {
        let (_dir, course) = scratch();
        let document = parse_qa_markdown(KEY).unwrap();
        // A key without versions has only version A.
        assert!(render(&course, &document, Some("A"), None).is_ok());
        assert!(matches!(
            render(&course, &document, Some("Z"), None),
            Err(TemplateError::Invalid(_))
        ));
        let versioned = parse_qa_markdown(&format!(
            "---\ntitle: T\n---\n\n## Version A\n\n{}\n## Version B\n\n{}",
            "- (1 point) a\n  - **Answer**\n    - x\n", "- (1 point) b\n  - **Answer**\n    - y\n"
        ))
        .unwrap();
        match render(&course, &versioned, Some("Z"), None) {
            Err(TemplateError::Invalid(m)) => {
                assert_eq!(m, "Choose an available assignment version.")
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(render(&course, &versioned, Some("B"), None).is_ok());
        match render(&course, &document, None, Some("missing")) {
            Err(TemplateError::NotFound(m)) => assert_eq!(m, "Assignment style not found."),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn a_picture_outside_the_course_is_refused_by_name() {
        let (_dir, course) = scratch();
        let document =
            parse_qa_markdown("- (2 points) Q\n  - **Image**\n    - ![x](images/a.png)\n").unwrap();
        match render(&course, &document, None, None) {
            Err(TemplateError::Invalid(m)) => {
                assert!(m.contains("Image not found: images/a.png"), "{m}")
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}
