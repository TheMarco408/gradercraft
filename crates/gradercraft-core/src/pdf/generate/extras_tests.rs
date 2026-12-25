//! Tests of what prints around the questions: the heading, the pictures, the
//! date and time limit, the version, extra pages and the formula sheet.

use super::built_header::{HeaderValues, without_hidden};
use super::canvas::{Op, Rect};
use super::constants::PRINT_SAFE_MARGIN;
use super::fonts::Fonts;
use super::*;
use crate::pdf::page_count;
use crate::qa::parse_qa_markdown;
use crate::styles::{BuiltHeader, HeaderRow, PageFooter, Style};

const QUESTIONS: &str = "- (5 points) One?\n- (5 points) Two?\n";

/// A PNG twice as wide as it is tall.
fn picture() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(200, 100)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

/// A PDF of two pages, A4 so that it has to be made to fit Letter.
fn two_pages() -> Vec<u8> {
    let mut page = PageOps::default();
    page.rect(
        Rect::new(100.0, 100.0, 400.0, 300.0),
        Some((0.0, 0.0, 0.0)),
        None,
    );
    canvas::render_pdf(&[page.clone(), page], 595.0, 842.0, &Fonts::new()).unwrap()
}

fn files(src: &str) -> Result<Vec<u8>, String> {
    match src {
        "assets/logo.png" => Ok(picture()),
        "assets/f.pdf" => Ok(two_pages()),
        _ => Err(format!("Image not found: {src}.")),
    }
}

fn try_print(
    front: &str,
    questions: &str,
    applied: Option<&AppliedStyle>,
) -> Result<GeneratedAssignment, GenerateError> {
    let document = parse_qa_markdown(&format!("---\ntitle: Quiz\n{front}---\n\n{questions}"))
        .unwrap_or_else(|e| panic!("{e}"));
    render_assignment_styled(
        &document,
        None,
        Some(&files),
        AssignmentStyle::default(),
        applied,
    )
}

fn print(front: &str) -> GeneratedAssignment {
    try_print(front, QUESTIONS, None).unwrap()
}

/// The baseline of the first text holding `words`.
fn y_of(page: &PageOps, words: &str) -> Option<f64> {
    page.ops.iter().find_map(|op| match op {
        Op::Text { text, y, .. } if text.contains(words) => Some(*y),
        _ => None,
    })
}

fn image_rect(page: &PageOps) -> Option<Rect> {
    page.ops.iter().find_map(|op| match op {
        Op::Image { rect, .. } => Some(*rect),
        _ => None,
    })
}

fn built(rows: &[(&str, &str, &str)]) -> AppliedStyle {
    let mut style = Style::new("Built");
    style.built = Some(BuiltHeader {
        rows: rows
            .iter()
            .map(|(left, center, right)| HeaderRow {
                kind: "text".into(),
                left: left.to_string(),
                center: center.to_string(),
                right: right.to_string(),
                ..HeaderRow::default()
            })
            .chain([HeaderRow {
                kind: "name_id".into(),
                ..HeaderRow::default()
            }])
            .collect(),
        footer: PageFooter::default(),
    });
    AppliedStyle {
        style,
        source_pdf: None,
    }
}

#[test]
fn the_version_prints_only_when_there_are_versions() {
    let texts = print("").page_ops[0].texts().join("|");
    assert!(texts.contains("Quiz") && !texts.contains("(A)"), "{texts}");
    let versions = format!("## Version A\n\n{QUESTIONS}\n## Version B\n\n{QUESTIONS}");
    let a = try_print("", &versions, None).unwrap();
    assert!(a.page_ops[0].texts().contains(&"Quiz (A)"));
}

#[test]
fn the_date_and_time_limit_print_under_the_title_unless_hidden() {
    let shown = print("date: March 3\ntime_limit: 50 minutes\n");
    let page = &shown.page_ops[0];
    let line = y_of(page, "Date: March 3    Time limit: 50 minutes").unwrap();
    assert!(line > y_of(page, "Quiz").unwrap() && line < y_of(page, "Name").unwrap());

    let texts = print("date: March 3\nshow_date: no\ntime_limit: 50 minutes\n").page_ops[0]
        .texts()
        .join("|");
    assert!(!texts.contains("Date") && texts.contains("Time limit: 50 minutes"));
    // Hidden or missing altogether, the page is as it is without them.
    let plain = print("");
    let hidden = print("date: March 3\nshow_date: no\n");
    assert_eq!(plain.page_ops[0].texts(), hidden.page_ops[0].texts());
    assert_eq!(plain.layout, hidden.layout);
}

#[test]
fn a_built_header_leaves_no_trace_of_what_is_hidden() {
    let rows = [
        ("", "**{title}** ({version})", ""),
        (
            "Date: {date}",
            "Time: {time_limit}",
            "Total: {total_points} points",
        ),
        ("", "Version {version}", ""),
    ];
    let applied = built(&rows);
    let texts = |front: &str| {
        try_print(front, QUESTIONS, Some(&applied))
            .unwrap()
            .page_ops[0]
            .texts()
            .join("")
    };
    let hidden = texts("date: March 3\nshow_date: no\nshow_time_limit: no\n");
    for gone in ["Date", "March", "Time", "____", "Version", "(", "A)"] {
        // The questions' own "(5 pts)" comes after the header.
        let header = hidden.split("1.").next().unwrap();
        assert!(!header.contains(gone), "{gone}: {header}");
    }
    assert!(hidden.contains("Quiz") && hidden.contains("10 points"));
    // Shown without a value there is a line to write on, as before.
    assert!(texts("").contains("________"));
}

#[test]
fn hidden_details_take_their_own_words_with_them() {
    let values = HeaderValues {
        hidden: vec!["version", "date", "time_limit"],
        ..HeaderValues::default()
    };
    for (text, left) in [
        ("{title} ({version})", "{title}"),
        ("{title} - Version {version}", "{title}"),
        ("**Date:** {date}", ""),
        ("**Date: {date}**", ""),
        (
            "Date: {date} | Points: {total_points}",
            "Points: {total_points}",
        ),
        ("{title} | {date} | {time_limit}", "{title}"),
        ("Time allowed: {time_limit}", ""),
        ("Exam date: {date}", ""),
        ("Held on: {date}", ""),
        ("*{title}*, form {version}", "*{title}*"),
        ("Write the date here", "Write the date here"),
    ] {
        assert_eq!(without_hidden(text, &values), left, "{text}");
    }
    let shown = HeaderValues::default();
    assert_eq!(without_hidden("Date: {date}", &shown), "Date: {date}");
}

#[test]
fn a_heading_stands_above_the_title_and_moves_it_only_when_tall() {
    let plain = print("");
    let short = print("heading: Lincoln High School\n");
    let page = &short.page_ops[0];
    assert!(y_of(page, "Lincoln").unwrap() < y_of(page, "Quiz").unwrap());
    // It fits in the room above the title, so nothing else moves.
    assert_eq!(short.layout, plain.layout);

    let tall = print("heading: Lincoln\nheading_image: ![Logo](assets/logo.png){width=60%}\n");
    let page = &tall.page_ops[0];
    let logo = image_rect(page).unwrap();
    assert!(logo.y0 >= PRINT_SAFE_MARGIN && logo.y1 < y_of(page, "Lincoln").unwrap());
    assert!(y_of(page, "Quiz").unwrap() > y_of(&plain.page_ops[0], "Quiz").unwrap());
    assert!(tall.layout.name_field().y > plain.layout.name_field().y);

    // In a built header too.
    let a = try_print(
        "heading: Lincoln\n",
        QUESTIONS,
        Some(&built(&[("", "{title}", "")])),
    )
    .unwrap();
    let page = &a.page_ops[0];
    assert!(y_of(page, "Lincoln").unwrap() < y_of(page, "Quiz").unwrap());
}

#[test]
fn the_picture_by_the_instructions_goes_where_it_is_put() {
    let place = |place: &str| {
        let a = print(&format!(
            "instructions: Read each question twice before you answer it.\ninstructions_image: ![Setup](assets/logo.png){{width=40% place={place}}}\n"
        ));
        let page = &a.page_ops[0];
        let picture = image_rect(page).unwrap();
        let first = &a.layout.drawn[0];
        // Questions start below it.
        assert!(picture.y1 <= first.rect.y0, "{place}");
        let text = page
            .ops
            .iter()
            .find_map(|op| match op {
                Op::Text { text, x, y, .. } if text.contains("Instructions") => Some((*x, *y)),
                _ => None,
            })
            .unwrap();
        (picture, text)
    };
    let (picture, (_, y)) = place("above");
    assert!(picture.y1 < y);
    let (picture, (_, y)) = place("below");
    assert!(picture.y0 > y);
    let (picture, (x, y)) = place("left");
    assert!(picture.x1 < x && picture.y0 < y && y < picture.y1);
    let (picture, (x, y)) = place("right");
    assert!(x < picture.x0 && picture.y0 < y && y < picture.y1);
}

#[test]
fn extra_pages_follow_the_questions_and_say_which_they_are() {
    let plain = print("");
    let a = print("blank_pages: 2\n");
    assert_eq!(a.pages, plain.pages + 2);
    assert_eq!(page_count(&a.pdf).unwrap(), a.pages);
    assert_eq!(a.layout.drawn, plain.layout.drawn);
    let texts = |index: usize| a.page_ops[index].texts().join("|");
    assert!(texts(plain.pages).contains("EXTRA PAGE 1 of 2"));
    assert!(texts(plain.pages + 1).contains("EXTRA PAGE 2 of 2"));
    assert!(texts(plain.pages).contains("number of the question"));
    // The same key always prints the same pages.
    let bars = |a: &GeneratedAssignment, index: usize| {
        let ops = a.page_ops[index].ops.iter();
        ops.filter_map(|op| match op {
            Op::Rect { rect, .. } => Some((rect.x0, rect.y0, rect.x1)),
            _ => None,
        })
        .collect::<Vec<_>>()
    };
    let again = print("blank_pages: 2\n");
    assert_eq!(bars(&a, plain.pages), bars(&again, plain.pages));
    assert_ne!(bars(&a, plain.pages), bars(&a, plain.pages + 1));
}

#[test]
fn the_formula_sheet_is_last_and_whole() {
    let plain = print("");
    let a = print("blank_pages: 1\nformula_sheet: assets/f.pdf\n");
    assert_eq!(a.pages, plain.pages + 3);
    assert_eq!(page_count(&a.pdf).unwrap(), a.pages);
    for page in &a.page_ops[plain.pages + 1..] {
        // An A4 page made to fit Letter's height, in the middle, and nothing
        // else on it.
        let rect = image_rect(page).unwrap();
        assert_eq!(page.ops.len(), 1);
        assert!((rect.height() - 792.0).abs() < 0.01 && rect.x0 > 0.0);
    }
    let error = try_print("formula_sheet: assets/gone.pdf\n", QUESTIONS, None).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Formula sheet not found: assets/gone.pdf. Remove it and add the PDF again."
    );
}
