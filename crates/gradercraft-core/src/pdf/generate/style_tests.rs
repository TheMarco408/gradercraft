//! Tests of a style's own header and built header and footer.
//!
//! The old title's text stays in the PDF's text layer, so no test checks that
//! it is gone.

use super::built_header::{HeaderValues, fill_tokens, page_number_text};
use super::canvas::{Op, Rect};
use super::constants::*;
use super::fonts::{FontKind, Fonts};
use super::*;
use crate::pdf::PdfDocument;
use crate::qa::parse_qa_markdown;
use crate::styles::{BuiltHeader, HeaderRow, PageFooter, Style, StyleBox};

const A4: (f64, f64) = (595.0, 842.0);

fn key(count: usize) -> QaDocument {
    let mut text = String::from(
        "---\ntitle: Final Exam\ninstructions: Show your work.\ndate: March 3\ntime_limit: 50 minutes\n---\n\n",
    );
    for index in 1..=count {
        text.push_str(&format!("- (10 points) Question {index} asks something.\n"));
    }
    parse_qa_markdown(&text).unwrap()
}

/// The teacher's blank assignment: a black bar in the header, a black bar
/// where the old title is, and a black bar below the header that must not be
/// copied.
fn blank_assignment() -> Vec<u8> {
    let mut page = PageOps::default();
    let black = Some(COLOR_BLACK);
    // Header: logo bar at the top.
    page.rect(Rect::new(60.0, 20.0, 200.0, 40.0), black, None);
    // The old title (inside the title area, 0.09..0.13 of 842 = 75.8..109.5).
    page.rect(Rect::new(60.0, 80.0, 535.0, 105.0), black, None);
    // Below the header (20% of 842 = 168.4): the old assignment's questions,
    // in the left margin where the new ones print nothing.
    page.rect(Rect::new(10.0, 400.0, 50.0, 600.0), black, None);
    page.text(
        60.0,
        300.0,
        "Old question below the header",
        12.0,
        FontKind::Regular,
        COLOR_BLACK,
    );
    canvas::render_pdf(&[page], A4.0, A4.1, &Fonts::new()).unwrap()
}

fn style(changes: impl FnOnce(&mut Style)) -> Style {
    let mut style = Style::new("Department");
    style.page_size = A4;
    style.header = Some(StyleBox {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 0.2,
    });
    style.name_field = Some(StyleBox {
        x: 0.08,
        y: 0.15,
        width: 0.45,
        height: 0.04,
    });
    style.student_id_field = Some(StyleBox {
        x: 0.54,
        y: 0.15,
        width: 0.4,
        height: 0.04,
    });
    style.title = Some(StyleBox {
        x: 0.08,
        y: 0.09,
        width: 0.84,
        height: 0.04,
    });
    changes(&mut style);
    style
}

fn own(style: Style) -> AppliedStyle {
    AppliedStyle {
        style,
        source_pdf: Some(blank_assignment()),
    }
}

fn render(count: usize, applied: &AppliedStyle) -> GeneratedAssignment {
    render_assignment_styled(
        &key(count),
        None,
        None,
        AssignmentStyle::default(),
        Some(applied),
    )
    .unwrap()
}

/// Dark pixels (at 72 dpi, one per point) in `rect` of page `index`.
fn dark_in(assignment: &GeneratedAssignment, index: usize, rect: Rect) -> usize {
    let page = PdfDocument::open(assignment.pdf.clone())
        .unwrap()
        .render_page(index, 72)
        .unwrap();
    let mut dark = 0;
    for y in rect.y0 as usize..(rect.y1 as usize).min(page.height as usize) {
        for x in rect.x0 as usize..(rect.x1 as usize).min(page.width as usize) {
            if page.rgb[(y * page.width as usize + x) * 3] < 128 {
                dark += 1;
            }
        }
    }
    dark
}

fn page_texts(assignment: &GeneratedAssignment, index: usize) -> String {
    assignment.page_ops[index]
        .texts()
        .into_iter()
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn an_own_header_is_copied_the_title_replaced_and_the_fields_placed() {
    let a = render(2, &own(style(|_| {})));
    let layout = &a.layout;
    assert_eq!((layout.page_w, layout.page_h), A4);
    assert_eq!(layout.name_field().x, 0.08);
    assert_eq!(layout.name_field().y, 0.15);
    assert_eq!(layout.name_field().width, 0.45);
    assert_eq!(layout.name_field().height, 0.04);
    let id = layout.student_id_field().unwrap();
    assert_eq!((id.x, id.y, id.width, id.height), (0.54, 0.15, 0.4, 0.04));
    let ids: Vec<_> = layout
        .questions()
        .iter()
        .map(|q| q.question_id.clone())
        .collect();
    assert_eq!(ids, ["q1", "q2"]);
    assert!(layout.questions().iter().all(|q| q.bbox.y >= 0.2));
    // The new title is printed, the new question too.
    let first = page_texts(&a, 0);
    assert!(first.contains("Final Exam"));
    assert!(first.contains("Show your work."));
    assert!(first.contains("Question 1 asks something."));
    // The first page is an A4 page.
    let document = PdfDocument::open(a.pdf.clone()).unwrap();
    assert_eq!(document.page_pixels(0, 72).unwrap(), (595, 842));
}

#[test]
fn the_header_area_shows_and_the_rest_of_the_blank_assignment_does_not() {
    let a = render(2, &own(style(|_| {})));
    // The logo bar of the header: 140 x 20 points of ink.
    assert!(dark_in(&a, 0, Rect::new(60.0, 20.0, 200.0, 40.0)) > 2500);
    // The old questions' bar and text below the header are not copied.
    assert_eq!(dark_in(&a, 0, Rect::new(10.0, 400.0, 50.0, 600.0)), 0);
    assert!(!page_texts(&a, 0).contains("Old question"));
    // The old title bar is covered by white and the new title: mostly white.
    let title = a.layout.fields.title.unwrap();
    let area = title.width() * title.height();
    assert!((dark_in(&a, 0, title) as f64) < area * 0.4);
    // The white box is drawn after the header and before the title text.
    let ops = &a.page_ops[0].ops;
    let picture = ops
        .iter()
        .position(|op| matches!(op, Op::ClippedImage { .. }))
        .unwrap();
    let white = ops
        .iter()
        .position(|op| matches!(op, Op::Rect { fill: Some(c), .. } if *c == COLOR_WHITE))
        .unwrap();
    let text = ops
        .iter()
        .position(|op| matches!(op, Op::Text { text, .. } if text == "Final Exam"))
        .unwrap();
    assert!(picture < white && white < text);
}

#[test]
fn the_areas_become_points_of_the_style_page() {
    let a = render(1, &own(style(|_| {})));
    let fields = &a.layout.fields;
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(near(fields.student_name.x0, 0.08 * 595.0));
    assert!(near(fields.student_name.y0, 0.15 * 842.0));
    assert!(near(fields.student_name.x1, 0.53 * 595.0));
    let title = fields.title.unwrap();
    assert!(near(title.y0, 0.09 * 842.0) && near(title.y1, 0.13 * 842.0));
    // Questions start 22 points below the header, as on the standard page
    // (no instructions: the key above has some, so they come first).
    assert!(a.layout.drawn[0].rect.y0 > 0.2 * 842.0 + 22.0);
}

#[test]
fn questions_start_below_the_header_and_inside_it_no_instructions() {
    let mut document = key(1);
    document.instructions = None;
    let applied = own(style(|_| {}));
    let a = render_assignment_styled(
        &document,
        None,
        None,
        AssignmentStyle::default(),
        Some(&applied),
    )
    .unwrap();
    let expected = 0.2 * 842.0 + 22.0;
    assert!((a.layout.drawn[0].rect.y0 - expected).abs() < 1e-9);
    assert_eq!(a.layout.fields.header, Rect::new(0.0, 0.0, 595.0, expected));
}

#[test]
fn a_style_without_a_title_area_or_id_line_reports_none() {
    let applied = own(style(|s| {
        s.title = None;
        s.student_id_field = None;
    }));
    let a = render(1, &applied);
    assert!(a.layout.fields.title.is_none());
    assert!(a.layout.student_id_field().is_none());
    // Without a title area the old title is not covered: nothing is whited.
    assert!(
        !a.page_ops[0]
            .ops
            .iter()
            .any(|op| matches!(op, Op::Rect { .. }))
    );
}

#[test]
fn a_tall_header_moves_the_first_question_to_page_two() {
    let applied = own(style(|s| {
        s.header = Some(StyleBox {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 0.8,
        });
        s.name_field = Some(StyleBox {
            x: 0.08,
            y: 0.15,
            width: 0.45,
            height: 0.04,
        });
    }));
    let a = render(2, &applied);
    assert_eq!(a.layout.questions()[0].page, 2);
}

#[test]
fn a_style_with_a_header_but_no_page_keeps_the_standard_header() {
    let applied = AppliedStyle {
        style: style(|_| {}),
        source_pdf: None,
    };
    let a = render(1, &applied);
    // The standard page: Letter, with its own fields.
    assert_eq!((a.layout.page_w, a.layout.page_h), (LETTER_W, LETTER_H));
    assert!(a.layout.fields.title.is_some());
}

#[test]
fn a_blank_assignment_that_is_not_a_pdf_is_refused() {
    let applied = AppliedStyle {
        style: style(|_| {}),
        source_pdf: Some(b"not a pdf".to_vec()),
    };
    let error = render_assignment_styled(
        &key(1),
        None,
        None,
        AssignmentStyle::default(),
        Some(&applied),
    )
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "The blank assignment of this style can't be read. Upload it again."
    );
}

#[test]
fn the_answer_boxes_of_the_style_are_used() {
    let applied = own(style(|s| {
        s.boxes.label = "problem".into();
        s.boxes.space = "lined".into();
        s.boxes.border = true;
    }));
    let a = render(1, &applied);
    assert!(page_texts(&a, 0).contains("Problem 1"));
    let bad = own(style(|s| s.boxes.label = "nonsense".into()));
    let error =
        render_assignment_styled(&key(1), None, None, AssignmentStyle::default(), Some(&bad))
            .unwrap_err();
    assert_eq!(error.to_string(), "Choose how questions are labeled.");
}

#[test]
fn a_font_family_other_than_serif_prints_in_serif_and_says_so() {
    let applied = own(style(|s| s.font = "times".into()));
    let a = render(1, &applied);
    assert_eq!(a.font_substituted.as_deref(), Some("times"));
    let serif = render(1, &own(style(|_| {})));
    assert_eq!(serif.font_substituted, None);
}

// Built headers.

fn built(footer: PageFooter) -> AppliedStyle {
    AppliedStyle {
        style: Style {
            built: Some(BuiltHeader {
                footer,
                ..BuiltHeader::starter()
            }),
            ..Style::new("Uni")
        },
        source_pdf: None,
    }
}

#[test]
fn the_generator_draws_the_built_header_and_footer() {
    let applied = built(PageFooter {
        numbers: "page_of".into(),
        position: "right".into(),
        text: "Good luck".into(),
    });
    let a = render(6, &applied);
    assert!(a.pages >= 2);
    let first = page_texts(&a, 0);
    for text in [
        "Course name",
        "Final Exam",
        "Date: March 3",
        "Time: 50 minutes",
        "Total: 60 points",
        "Good luck",
    ] {
        assert!(first.contains(text), "{text} missing from {first}");
    }
    // The page number is printed once per page by the footer, as "Page i of n".
    for index in 0..a.pages {
        let texts = a.page_ops[index].texts();
        let footer = format!("Page {} of {}", index + 1, a.pages);
        assert_eq!(texts.iter().filter(|t| **t == footer).count(), 1);
        assert!(!texts.contains(&(index + 1).to_string().as_str()));
    }
    let fields = &a.layout.fields;
    assert!(fields.student_name.y0 >= 90.0 && fields.student_name.y1 < fields.header.y1);
    assert!(a.layout.student_id_field().is_some());
    assert!(fields.title.is_none());
    // The header's text is ink.
    assert!(dark_in(&a, 0, Rect::new(74.0, 90.0, 538.0, 150.0)) > 100);
}

#[test]
fn an_empty_date_and_time_limit_print_as_lines_to_write_on() {
    let mut document = key(1);
    document.date = None;
    document.time_limit = None;
    let applied = built(PageFooter::default());
    let a = render_assignment_styled(
        &document,
        None,
        None,
        AssignmentStyle::default(),
        Some(&applied),
    )
    .unwrap();
    let first = page_texts(&a, 0);
    assert!(first.contains("Date: ________"));
    assert!(first.contains("Time: ________"));
}

#[test]
fn a_name_only_header_has_no_id_field() {
    let header = BuiltHeader {
        rows: vec![
            HeaderRow {
                center: "{title}".into(),
                size: 14.0,
                ..HeaderRow::default()
            },
            HeaderRow {
                kind: "name_id".into(),
                student_id: false,
                ..HeaderRow::default()
            },
        ],
        footer: PageFooter::default(),
    };
    let applied = AppliedStyle {
        style: Style {
            built: Some(header),
            ..Style::new("N")
        },
        source_pdf: None,
    };
    let a = render(1, &applied);
    assert!(a.layout.student_id_field().is_none());
    assert_eq!(a.layout.name_field().page, 1);
}

#[test]
fn a_built_header_too_tall_for_the_page_is_refused() {
    let tall = BuiltHeader {
        rows: vec![
            HeaderRow {
                kind: "space".into(),
                size: 28.0,
                ..HeaderRow::default()
            };
            20
        ]
        .into_iter()
        .chain([HeaderRow {
            kind: "name_id".into(),
            ..HeaderRow::default()
        }])
        .collect(),
        footer: PageFooter::default(),
    };
    let applied = AppliedStyle {
        style: Style {
            built: Some(tall),
            ..Style::new("T")
        },
        source_pdf: None,
    };
    let error = render_assignment_styled(
        &key(1),
        None,
        None,
        AssignmentStyle::default(),
        Some(&applied),
    )
    .unwrap_err();
    assert!(error.to_string().starts_with("The header is too tall."));
}

#[test]
fn a_style_without_a_built_header_changes_nothing() {
    let plain = AppliedStyle {
        style: Style::new("Plain"),
        source_pdf: None,
    };
    let styled = render(3, &plain);
    let default = render_assignment(&key(3), None, None, AssignmentStyle::default()).unwrap();
    let texts = |a: &GeneratedAssignment| -> Vec<Vec<String>> {
        a.page_ops
            .iter()
            .map(|p| p.texts().into_iter().map(str::to_string).collect())
            .collect()
    };
    assert_eq!(texts(&styled), texts(&default));
    assert_eq!(styled.layout, default.layout);
    assert!(page_texts(&default, 0).ends_with('1'));
}

#[test]
fn tokens_are_filled_and_escaped() {
    let values = HeaderValues {
        title: "C** and *you*".into(),
        time_limit: "1 hour".into(),
        ..HeaderValues::default()
    };
    assert_eq!(
        fill_tokens("{title} on {date} for {time_limit}", &values),
        r"C\*\* and \*you\* on ________ for 1 hour"
    );
    assert_eq!(
        fill_tokens("{nothing} {title}", &values),
        r"{nothing} C\*\* and \*you\*"
    );
}

#[test]
fn page_number_formats_read_back_as_the_page() {
    assert_eq!(page_number_text("number", 3, 5), "3");
    assert_eq!(page_number_text("page", 3, 5), "Page 3");
    assert_eq!(page_number_text("page_of", 3, 5), "Page 3 of 5");
}

#[test]
fn a_subtitle_goes_under_a_teachers_own_header() {
    let mut document = key(1);
    document.subtitle = Some("Unit 3".into());
    document.heading = Some("Lincoln".into());
    let applied = own(style(|_| {}));
    let a = render_assignment_styled(
        &document,
        None,
        None,
        AssignmentStyle::default(),
        Some(&applied),
    )
    .unwrap();
    let y = |wanted: &str| {
        a.page_ops[0]
            .ops
            .iter()
            .find_map(|op| match op {
                Op::Text { text, y, .. } if text.contains(wanted) => Some(*y),
                _ => None,
            })
            .unwrap()
    };
    let plain = render(1, &applied);
    let header_bottom = applied
        .style
        .header
        .as_ref()
        .unwrap()
        .points(612.0, 792.0)
        .3;
    assert!(y("Unit 3") > header_bottom && y("Unit 3") < y("Lincoln"));
    assert_eq!(a.layout.fields.title, plain.layout.fields.title);
    assert!(a.layout.drawn[0].rect.y0 > plain.layout.drawn[0].rect.y0);
}
