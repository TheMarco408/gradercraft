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
fn select_all_that_apply_prints_only_on_questions_marked_so() {
    const LINE: &str = "Select all that apply.";
    let choices =
        |indent: &str| format!("{indent}- **Choices**\n{indent}  - A) x\n{indent}  - B) y\n");
    let mark = |indent: &str| format!("{indent}- **Type**\n{indent}  - select all\n");
    let texts = |questions: &str| {
        let made = try_print("", questions, None).unwrap();
        made.page_ops[0]
            .texts()
            .iter()
            .map(|text| text.to_string())
            .collect::<Vec<_>>()
    };
    let count = |questions: &str| texts(questions).iter().filter(|text| *text == LINE).count();
    let (two, four) = (choices("  "), choices("    "));
    // Not without the mark, even when several choices are correct: that would
    // tell students about the answer.
    let several = format!("- (1 points) Q\n{two}  - **Correct**\n    - A\n    - B\n");
    assert_eq!(count(&several), 0);
    assert_eq!(count(&format!("- (1 points) Q\n{two}")), 0);
    // On a question, a part, and a question without a text of its own.
    let marked = format!("- (1 points) Q\n{}{two}", mark("  "));
    assert_eq!(count(&marked), 1);
    assert_eq!(count(&format!("- (1 points)\n{}{two}", mark("  "))), 1);
    let part = format!(
        "- (1 points) P\n  - (1 points) Part\n{}{four}",
        mark("    ")
    );
    assert_eq!(count(&part), 1);
    // Not twice when the teacher wrote it.
    let written = format!(
        "- (1 points) Q (select all that apply)\n{}{two}",
        mark("  ")
    );
    assert_eq!(count(&written), 0);
    // The line stands between the question and its choices.
    let made = try_print("", &marked, None).unwrap();
    let page = &made.page_ops[0];
    let line = y_of(page, LINE).unwrap();
    assert!(y_of(page, "Q").is_some_and(|y| y < line));
    assert!(y_of(page, "B)").is_some_and(|y| y > line));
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

/// Every text on a page, in one string.
fn words(page: &PageOps) -> String {
    page.texts().join("|")
}

/// The x, width and size of the text that is exactly `text`.
fn span_of(page: &PageOps, wanted: &str) -> (f64, f64, f64) {
    let fonts = Fonts::new();
    page.ops
        .iter()
        .find_map(|op| match op {
            Op::Text {
                x,
                text,
                size,
                font,
                ..
            } if text.starts_with(wanted) => {
                let bold = matches!(font, super::fonts::FontKind::Bold);
                Some((*x, fonts.width(text, *size, bold), *size))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{wanted} is not on the page"))
}

#[test]
fn a_subtitle_prints_under_the_title_above_the_date() {
    let plain = print("");
    let a = print("subtitle: |\n  Unit 3\n  Show your work\ndate: March 3\n");
    let page = &a.page_ops[0];
    let y = |words| y_of(page, words).unwrap();
    assert!(y("Quiz") < y("Unit 3") && y("Unit 3") < y("Show your work"));
    assert!(y("Show your work") < y("Date: March 3") && y("Date: March 3") < y("Name"));
    // The title and its click area stay; the rest moves down.
    assert_eq!(a.layout.fields.title, plain.layout.fields.title);
    assert!(a.layout.name_field().y > plain.layout.name_field().y);

    // A long one wraps instead of leaving the page.
    let long = print(&format!("subtitle: {}\n", "word ".repeat(60)));
    let lines = long.page_ops[0]
        .texts()
        .into_iter()
        .filter(|text| text.starts_with("word"))
        .count();
    assert!(lines > 1, "{lines}");
}

#[test]
fn a_subtitle_follows_the_title_row_of_a_built_header() {
    let rows = [("", "{title}", ""), ("", "Instructor", "")];
    let a = try_print("subtitle: Unit 3\n", QUESTIONS, Some(&built(&rows))).unwrap();
    let page = &a.page_ops[0];
    let y = |words| y_of(page, words).unwrap();
    assert!(y("Quiz") < y("Unit 3") && y("Unit 3") < y("Instructor"));
    // Without a row for the title it goes below the rows.
    let rows = [("", "My course", "")];
    let a = try_print(
        "subtitle: Unit 3\ninstructions: Read.\n",
        QUESTIONS,
        Some(&built(&rows)),
    )
    .unwrap();
    let page = &a.page_ops[0];
    assert!(y_of(page, "Name").unwrap() < y_of(page, "Unit 3").unwrap());
    assert!(y_of(page, "Unit 3").unwrap() < y_of(page, "Instructions").unwrap());
}

#[test]
fn page_numbers_can_be_worded_or_left_out() {
    let numbers = |front: &str| {
        let a = print(&format!(
            "blank_pages: 1\nformula_sheet: assets/f.pdf\n{front}"
        ));
        a.page_ops
            .iter()
            .take(2)
            .map(|page| page.texts().last().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(numbers(""), ["1", "2"]);
    assert_eq!(numbers("page_numbers: page\n"), ["Page 1", "Page 2"]);
    // The formula sheet's two pages count.
    assert_eq!(
        numbers("page_numbers: page_of\n"),
        ["Page 1 of 4", "Page 2 of 4"]
    );
    let none = print("page_numbers: none\n");
    assert!(!none.page_ops[0].texts().contains(&"1"));
    // The default written out prints the very same file.
    assert_eq!(print("page_numbers: number\n").pdf, print("").pdf);
}

#[test]
fn a_footer_never_runs_into_the_page_number() {
    let text = "An extraordinarily long footer line ".repeat(4);
    let a = print(&format!(
        "footer: {}\npage_numbers: page_of\n",
        &text[..120]
    ));
    let page = &a.page_ops[0];
    let (x, width, size) = span_of(page, "An extra");
    let (number_x, _, _) = span_of(page, "Page 1 of 1");
    assert!(x + width < number_x && size >= 7.0);
    assert!(words(page).contains("..."));
    // With no number it has the whole line.
    let a = print(&format!("footer: {}\npage_numbers: none\n", &text[..120]));
    let (x, width, _) = span_of(&a.page_ops[0], "An extra");
    assert!(x + width <= 612.0 - x + 0.1);
    // A short one is left as it is, on every page, below the questions.
    let a = print("footer: Good luck\nblank_pages: 1\n");
    for (index, page) in a.page_ops.iter().enumerate() {
        assert_eq!(span_of(page, "Good luck").2, 9.0, "{index}");
        assert!(page.texts().contains(&(index + 1).to_string().as_str()));
    }
    let y = y_of(&a.page_ops[0], "Good luck").unwrap();
    assert!(y <= 792.0 - PRINT_SAFE_MARGIN);
    assert!(a.layout.drawn.iter().all(|q| q.rect.y1 < y - 10.0));
}

#[test]
fn the_key_wins_over_a_built_footer_only_where_it_says_something() {
    let mut applied = built(&[("", "{title}", "")]);
    applied.style.built.as_mut().unwrap().footer.text = "Style text".into();
    let last = |front: &str| {
        let a = try_print(front, QUESTIONS, Some(&applied)).unwrap();
        words(&a.page_ops[0])
    };
    let style_only = last("");
    assert!(
        style_only.ends_with("Page 1 of 1|Style text"),
        "{style_only}"
    );
    assert!(last("footer: Mine\n").ends_with("Page 1 of 1|Mine"));
    assert!(last("page_numbers: page\n").ends_with("Page 1|Style text"));
    assert!(last("page_numbers: none\n").ends_with("|Style text"));
    assert!(!last("page_numbers: none\n").contains("Page 1"));
}

/// Scanned pages are told apart by their details; the same footer on every
/// page must not make them look alike.
#[test]
fn pages_with_a_footer_are_still_told_apart() {
    use crate::page_match::{features_of, printed_page, score_page};

    let a = print(&format!(
        "footer: {}\npage_numbers: page_of\nblank_pages: 3\n",
        "Lincoln High School chemistry ".repeat(4).trim()
    ));
    let document = crate::pdf::PdfDocument::open(a.pdf.clone()).unwrap();
    let features: Vec<_> = (0..a.pages)
        .map(|index| features_of(&document, index).unwrap())
        .collect();
    let references = [("A".to_string(), features.clone())].into();
    for (index, page) in features.iter().enumerate() {
        let number = index as u32 + 1;
        let scores = [(number, score_page(page, &references).0)].into();
        assert_eq!(printed_page(number, "A", &scores), Some(number));
    }
}

/// A built header like the usual one: a title row, then Name and Student ID.
fn plain_built() -> AppliedStyle {
    built(&[("", "{title}", "")])
}

/// Every field box has its line: across the box but 14 points in at each end,
/// a little below its middle.
fn assert_lines_match_boxes(a: &GeneratedAssignment) {
    let fields = &a.layout.fields;
    for rect in [Some(fields.student_name), fields.student_id]
        .into_iter()
        .flatten()
    {
        let line_y = rect.y0 + rect.height() * 0.63;
        let drawn = a.page_ops[0].ops.iter().any(|op| {
            matches!(op, Op::Line { x0, y0, x1, .. }
                if (x0 - rect.x0 - 14.0).abs() < 0.01
                    && (x1 - rect.x1 + 14.0).abs() < 0.01
                    && (y0 - line_y).abs() < 0.01)
        });
        assert!(drawn, "no line for {rect:?}");
    }
}

/// Nothing but the two labels and their lines is as high as the corner fields.
fn assert_corner_is_clear(a: &GeneratedAssignment) {
    let bottom = a.layout.fields.student_id.unwrap().y1;
    let high: Vec<&Op> = a.page_ops[0]
        .ops
        .iter()
        .filter(|op| {
            let alone = PageOps {
                ops: vec![(*op).clone()],
            };
            alone.vertical_bounds().unwrap().0 < bottom
        })
        .collect();
    assert_eq!(high.len(), 4, "{high:?}");
}

#[test]
fn name_lines_are_where_the_boxes_say_in_every_position() {
    let style = plain_built();
    for applied in [None, Some(&style)] {
        for front in ["", "name_position: left\n", "name_position: right\n"] {
            let a = try_print(front, QUESTIONS, applied).unwrap();
            assert_lines_match_boxes(&a);
        }
    }
}

#[test]
fn corner_fields_are_stacked_inside_the_printable_margins() {
    let style = plain_built();
    for applied in [None, Some(&style)] {
        let at = |front: &str| try_print(front, QUESTIONS, applied).unwrap();
        let left = at("name_position: left\n").layout.fields;
        let right = at("name_position: right\n").layout.fields;
        for fields in [&left, &right] {
            let (name, id) = (fields.student_name, fields.student_id.unwrap());
            assert_eq!(name.y0, PRINT_SAFE_MARGIN);
            assert!(id.y0 >= name.y1);
            assert_eq!(name.x0, id.x0);
            assert!(name.width() - 28.0 >= 170.0);
        }
        assert!(left.student_name.x1 < 306.0);
        assert!(right.student_name.x0 > 306.0);
        assert_eq!(right.student_name.x1, 612.0 - PRINT_SAFE_MARGIN);
        // The label is left of its line and inside the margin too.
        let a = at("name_position: left\n");
        assert!(a.page_ops[0].ops.iter().any(|op| matches!(op,
            Op::Text { text, x, .. } if text == "Name" && *x == PRINT_SAFE_MARGIN)));
    }
}

#[test]
fn nothing_overlaps_corner_fields() {
    let long = "An extraordinarily long assignment title about everything ".repeat(2);
    let style = plain_built();
    for applied in [None, Some(&style)] {
        for position in ["left", "right"] {
            for front in [
                String::new(),
                "heading: |\n  Lincoln High School, Department of Natural Sciences and Mathematics\n  Chemistry\n".into(),
                "heading_image: ![](assets/logo.png){width=100%}\n".into(),
                format!("subtitle: {long}\n"),
            ] {
                let a = try_print(
                    &format!("{front}name_position: {position}\n"),
                    QUESTIONS,
                    applied,
                )
                .unwrap();
                assert_corner_is_clear(&a);
            }
        }
    }
}

#[test]
fn corner_fields_leave_their_room_to_what_follows() {
    let usual = print("instructions: Show your work.\n");
    let corner = print("instructions: Show your work.\nname_position: left\n");
    let at = |a: &GeneratedAssignment, words: &str| y_of(&a.page_ops[0], words).unwrap();
    // The title stays at its usual height and the instructions move up.
    assert_eq!(at(&usual, "Quiz"), at(&corner, "Quiz"));
    assert!(at(&corner, "Instructions:") < at(&usual, "Instructions:") - 80.0);
    assert!(corner.layout.drawn[0].rect.y0 < usual.layout.drawn[0].rect.y0 - 80.0);
}

#[test]
fn a_cover_page_centers_its_header_and_starts_questions_on_page_two() {
    let front = "subtitle: Unit 3\ninstructions: Show your work.\n";
    let usual = print(front);
    let cover = print(&format!("{front}cover_page: yes\n"));
    assert_eq!(cover.pages, usual.pages + 1);
    assert!(cover.layout.drawn.iter().all(|q| q.page_number == 2));
    let (top, bottom) = cover.page_ops[0].vertical_bounds().unwrap();
    assert!(((top + bottom) / 2.0 - 396.0).abs() < 1.0, "{top} {bottom}");
    assert_lines_match_boxes(&cover);
    let header = cover.layout.fields.header;
    assert!(header.y0 <= top + 0.01 && header.y1 >= bottom && header.y0 > 150.0);
    let title = cover.layout.fields.title.unwrap();
    let baseline = y_of(&cover.page_ops[0], "Quiz").unwrap();
    assert!(title.y0 < baseline && baseline < title.y1);
}

#[test]
fn a_cover_page_leaves_corner_fields_in_the_corner() {
    let cover = print("cover_page: yes\nname_position: right\n");
    let corner = print("name_position: right\n");
    assert_eq!(
        cover.layout.fields.student_name,
        corner.layout.fields.student_name
    );
    assert_lines_match_boxes(&cover);
    assert_corner_is_clear(&cover);
    assert_eq!(cover.layout.fields.header.y0, 0.0);
    assert!(y_of(&cover.page_ops[0], "Quiz").unwrap() > 300.0);
}

#[test]
fn a_cover_page_under_a_built_header_keeps_the_header_in_place() {
    let style = plain_built();
    let usual = try_print("", QUESTIONS, Some(&style)).unwrap();
    let cover = try_print("cover_page: yes\n", QUESTIONS, Some(&style)).unwrap();
    assert_eq!(cover.layout.fields, usual.layout.fields);
    assert!(cover.layout.drawn.iter().all(|q| q.page_number == 2));
}

#[test]
fn a_header_too_tall_to_center_stays_where_it_is() {
    let front = format!("instructions: {}\n", "Read every question. ".repeat(160));
    // Too little of page 1 is left for a question, with or without a cover.
    let usual = print(&format!("{front}questions_start_page: 2\n"));
    let cover = print(&format!("{front}cover_page: yes\n"));
    assert!(cover.page_ops[0].vertical_bounds().unwrap().1 > 676.0);
    assert_eq!(
        cover.layout.fields.student_name,
        usual.layout.fields.student_name
    );
    let too_long = format!(
        "instructions: {}\ncover_page: yes\n",
        "Read it. ".repeat(900)
    );
    assert!(try_print(&too_long, QUESTIONS, None).is_err());
}

#[test]
fn the_usual_choices_written_out_change_nothing() {
    let style = plain_built();
    for applied in [None, Some(&style)] {
        let at = |front: &str| try_print(front, QUESTIONS, applied).unwrap().pdf;
        assert_eq!(at("name_position: center\ncover_page: no\n"), at(""));
    }
}
