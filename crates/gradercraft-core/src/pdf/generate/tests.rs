//! Tests of the assignment generator, on US Letter pages (612 x 792 points,
//! `LETTER_W` and `LETTER_H`).

use std::path::{Path, PathBuf};

use super::answer_boxes::{self, LINE_SPACING, part_label, question_label};
use super::constants::*;
use super::fonts::FontKind;
use super::*;
use super::{input, media};
use crate::pdf::{PdfDocument, page_count, page_geometry};
use crate::qa::{Points, parse_qa_markdown};

fn samples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples")
}

fn key_dir() -> PathBuf {
    samples().join("Answer Key")
}

fn folder_resolver(dir: PathBuf) -> impl Fn(&str) -> Result<Vec<u8>, String> {
    move |src| std::fs::read(dir.join(src)).map_err(|_| format!("Image not found: {src}"))
}

fn generate_with(key: &str, style: AssignmentStyle) -> Result<GeneratedAssignment, GenerateError> {
    let document = parse_qa_markdown(&format!("---\ntitle: Space\n---\n\n{key}")).unwrap();
    let resolver = folder_resolver(key_dir());
    render_assignment(&document, None, Some(&resolver), style)
}

fn generate(key: &str) -> GeneratedAssignment {
    generate_with(key, AssignmentStyle::default()).unwrap()
}

fn sample_assignment() -> GeneratedAssignment {
    let content = std::fs::read_to_string(key_dir().join("course-default-answer-key.md")).unwrap();
    let document = parse_qa_markdown(&content).unwrap();
    let resolver = folder_resolver(key_dir());
    render_assignment(&document, None, Some(&resolver), AssignmentStyle::default()).unwrap()
}

fn height(rect: Rect) -> f64 {
    rect.height()
}

fn question<'a>(assignment: &'a GeneratedAssignment, id: &str) -> &'a DrawnQuestion {
    assignment.layout.drawn.iter().find(|q| q.id == id).unwrap()
}

fn all_texts(assignment: &GeneratedAssignment) -> Vec<String> {
    assignment
        .page_ops
        .iter()
        .flat_map(|page| page.texts().into_iter().map(str::to_string))
        .collect()
}

// The sample answer key.

#[test]
fn the_sample_key_makes_a_letter_pdf_that_opens_and_has_ink() {
    let assignment = sample_assignment();
    assert!(assignment.pdf.starts_with(b"%PDF-"));

    let document = PdfDocument::open(assignment.pdf.clone()).unwrap();
    assert_eq!(document.page_count(), assignment.pages);
    assert_eq!(page_count(&assignment.pdf).unwrap(), assignment.pages);
    // The key starts questions 2, 3, 6, 8 and 10 on new pages, so at least 6 pages.
    assert!(assignment.pages >= 6, "pages = {}", assignment.pages);
    for index in 0..assignment.pages {
        assert_eq!(
            page_geometry(&assignment.pdf, index).unwrap().shown_size(),
            (LETTER_W, LETTER_H),
            "page {index}"
        );
    }
    // Page 1 (header, first question, a picture) and a page with code.
    for index in [0, assignment.pages - 1] {
        let page = document.render_page(index, 72).unwrap();
        assert_eq!((page.width, page.height), (612, 792));
        let dark = page.rgb.chunks(3).filter(|p| p[0] < 128).count();
        assert!(dark > 300, "page {index} has {dark} dark pixels");
    }
}

#[test]
fn the_sample_keys_questions_land_where_the_key_says() {
    let assignment = sample_assignment();
    let pages: Vec<(String, usize)> = assignment
        .layout
        .drawn
        .iter()
        .map(|q| (q.id.clone(), q.page_number))
        .collect();
    assert_eq!(pages.len(), 11);
    // Question 1 (a tall picture and two 3-line parts) is about 555 points tall
    // and page 1 has only about 440 under its header, so it
    // starts page 2: page 1 may stay without questions.
    assert_eq!(pages[0], ("q1".to_string(), 2));
    assert!(assignment.page_ops[0].texts().contains(&"1"));
    // A question with `New page` starts a page; the ones before it do not share it.
    for id in ["q2", "q3", "q6", "q8", "q10"] {
        let index = pages.iter().position(|(q, _)| q == id).unwrap();
        assert!(
            pages[index].1 > pages[index - 1].1,
            "{id} should start a new page: {pages:?}"
        );
    }
    // Pages never go backwards and are numbered without gaps.
    assert!(
        pages
            .windows(2)
            .all(|w| w[1].1 >= w[0].1 && w[1].1 - w[0].1 <= 1)
    );
    assert_eq!(pages.last().unwrap().1, assignment.pages);
    // `rest of page` takes the page: question 11's box reaches the bottom of the content area.
    let q = question(&assignment, "q11");
    assert!(q.rect.y1 > 650.0, "{:?}", q.rect);
}

#[test]
fn answer_areas_are_inside_the_page_ordered_and_apart() {
    let assignment = sample_assignment();
    let layout = &assignment.layout;
    let inside = |rect: Rect| {
        rect.x0 >= 0.0 && rect.y0 >= 0.0 && rect.x1 <= layout.page_w && rect.y1 <= layout.page_h
    };
    let mut last: Option<(usize, f64)> = None;
    for q in &layout.drawn {
        assert!(inside(q.rect) && inside(q.prompt_rect), "{}", q.id);
        assert_eq!(
            (q.rect.x0, q.rect.x1),
            (CONTENT_SIDE_MARGIN, LETTER_W - CONTENT_SIDE_MARGIN)
        );
        if let Some(answer) = q.answer_rect {
            assert!(inside(answer));
            assert!(answer.y0 >= q.rect.y0 && answer.y1 <= q.rect.y1);
        }
        // Questions go down the page and start at the top of the next.
        if let Some((page, bottom)) = last {
            if q.page_number == page {
                assert!(q.rect.y0 >= bottom + QUESTION_GAP - 1e-6, "{}", q.id);
            } else {
                assert!(q.page_number == page + 1 && q.rect.y0 < bottom);
            }
        }
        last = Some((q.page_number, q.rect.y1));
        let mut part_bottom = q.rect.y0;
        for part in &q.subquestions {
            assert!(inside(part.rect));
            assert!(part.rect.y0 >= part_bottom, "{}", part.id);
            assert!(part.rect.y0 >= q.rect.y0 && part.rect.y1 <= q.rect.y1);
            if let Some(answer) = part.answer_rect {
                assert!(answer.y0 >= part.rect.y0 && answer.y1 <= part.rect.y1);
            }
            part_bottom = part.rect.y1;
        }
        // Everything stays above the page number.
        assert!(q.rect.y1 <= LETTER_H - PRINT_SAFE_MARGIN - PAGE_NUMBER_FONTSIZE_FOR_TESTS);
    }
    // The region map: every graded part, numbered from 1, as shares of the page.
    let mapped = layout.questions();
    let ids: Vec<&str> = mapped.iter().map(|m| m.question_id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "q1a", "q1b", "q2", "q3", "q4", "q5", "q6", "q7a", "q7b", "q7c", "q8a", "q8b", "q8c",
            "q9a", "q9b", "q10", "q11"
        ]
    );
    for (i, m) in mapped.iter().enumerate() {
        assert_eq!(m.number, i + 1);
        let b = m.bbox;
        assert!(b.x >= 0.0 && b.y >= 0.0 && b.x + b.width <= 1.0001 && b.y + b.height <= 1.0001);
    }
    // A part under a picture maps only its own box; q2 (picture, no parts) only the
    // writing space under the picture.
    let q2 = question(&assignment, "q2");
    let region = q2.region_rect.unwrap();
    assert!(region.y0 > q2.rect.y0 + 100.0);
    let mapped_q2 = mapped.iter().find(|m| m.question_id == "q2").unwrap();
    assert_eq!(mapped_q2.bbox.y, (region.y0 / LETTER_H * 1e4).round() / 1e4);
}

const PAGE_NUMBER_FONTSIZE_FOR_TESTS: f64 = 11.0;

#[test]
fn the_sample_keys_text_is_printed() {
    let assignment = sample_assignment();
    let texts = all_texts(&assignment);
    let joined = texts.join("\n");
    // The title carries no version, since the key has none.
    assert!(joined.contains("Science and Math Sampler"));
    assert!(!joined.contains("(A)"));
    for needle in [
        "Name",
        "Student ID",
        "Instructions:",
        "1.  (4 pts)",
        "a) (2 pts)",
        "A)",
        "Mitochondrion",
    ] {
        assert!(
            texts.iter().any(|t| t == needle) || joined.contains(needle),
            "{needle}"
        );
    }
    // The later pages carry the running title and their number.
    let page2 = assignment.page_ops[1].texts();
    assert!(page2.contains(&"Science and Math Sampler"));
    assert!(page2.contains(&"2"));
    // The answer key's answers are never printed.
    for secret in [
        "Chlorophyll absorbs",
        "120",
        "is_palindrome(s) that returns",
    ] {
        if secret == "120" {
            assert!(!texts.iter().any(|t| t == "120"));
        } else if secret.starts_with("Chlorophyll") {
            assert!(!joined.contains(secret));
        }
    }
    assert!(
        !joined.contains("return s == s[::-1]"),
        "the answer code is not printed"
    );
    assert!(
        joined.contains("return n * f(n - 1)"),
        "the question's code is printed"
    );
}

// Placement rules.

#[test]
fn a_sized_question_gets_exactly_its_lines() {
    let a = generate("- (5 points) Sized\n  - **Space**\n    - 6 lines\n- (5 points) Auto\n");
    let sized = question(&a, "q1").answer_rect.unwrap();
    assert!((height(sized) - 6.0 * LINE_SPACING).abs() < 1e-9);
    // The unsized question takes the rest of the page.
    assert!(height(question(&a, "q2").answer_rect.unwrap()) > 6.0 * LINE_SPACING);
}

#[test]
fn sized_questions_do_not_grow_when_alone() {
    let a = generate("- (5 points) Sized\n  - **Space**\n    - 3 lines\n");
    assert!((height(a.layout.drawn[0].answer_rect.unwrap()) - 3.0 * LINE_SPACING).abs() < 1e-9);
}

#[test]
fn a_sized_part_gets_its_lines_and_the_other_part_the_rest() {
    let a = generate(
        "- (4 points) Parts\n  - (2 points) a\n    - **Space**\n      - 4 lines\n  - (2 points) b\n",
    );
    let [first, second] = &a.layout.drawn[0].subquestions[..] else {
        panic!("two parts");
    };
    assert!((height(first.answer_rect.unwrap()) - 4.0 * LINE_SPACING).abs() < 1e-9);
    assert!(height(second.answer_rect.unwrap()) > 4.0 * LINE_SPACING);
    assert_eq!(first.space, Some(crate::qa::Space::Lines(4)));
}

#[test]
fn new_page_starts_a_question_on_the_next_page() {
    let a = generate(
        "- (1 points) One\n  - **Space**\n    - 2 lines\n- (1 points) Two\n  - **New page**\n  - **Space**\n    - 2 lines\n",
    );
    assert_eq!(question(&a, "q1").page_number, 1);
    assert_eq!(question(&a, "q2").page_number, 2);
    assert_eq!(a.pages, 2);
}

#[test]
fn new_page_on_the_first_question_changes_nothing() {
    let plain = generate("- (1 points) One\n");
    let flagged = generate("- (1 points) One\n  - **New page**\n");
    assert_eq!(flagged.layout.drawn[0].rect, plain.layout.drawn[0].rect);
    assert_eq!(flagged.layout.drawn[0].page_number, 1);
}

#[test]
fn rest_of_page_takes_the_page_and_the_next_question_moves_on() {
    let a = generate(
        "- (1 points) First\n- (1 points) Rest\n  - **Space**\n    - rest of page\n- (1 points) After\n",
    );
    assert_eq!(question(&a, "q2").page_number, 1);
    assert_eq!(question(&a, "q3").page_number, 2);
    let alone = generate("- (1 points) Alone\n");
    let alone = &alone.layout.drawn[0];
    assert!(height(question(&a, "q1").rect) < height(question(&a, "q2").rect));
    assert!((question(&a, "q2").rect.y1 - alone.rect.y1).abs() < 1e-9);
}

#[test]
fn a_sized_question_that_does_not_fit_moves_to_the_next_page() {
    let a = generate(
        "- (1 points) One\n  - **Space**\n    - 10 lines\n- (1 points) Two\n  - **Space**\n    - 15 lines\n",
    );
    assert_eq!(
        (
            question(&a, "q1").page_number,
            question(&a, "q2").page_number
        ),
        (1, 2)
    );
    assert!((height(question(&a, "q2").answer_rect.unwrap()) - 15.0 * LINE_SPACING).abs() < 1e-9);
}

#[test]
fn a_first_question_too_tall_for_page_one_starts_on_page_two() {
    let a = generate("- (1 points) Big\n  - **Space**\n    - 25 lines\n");
    assert_eq!(a.layout.drawn[0].page_number, 2);
    assert!((height(a.layout.drawn[0].answer_rect.unwrap()) - 25.0 * LINE_SPACING).abs() < 1e-9);
    assert_eq!(a.pages, 2);
    // Page 1 keeps its header and number even without a question.
    assert!(a.page_ops[0].texts().contains(&"1"));
}

#[test]
fn a_space_taller_than_a_page_is_refused_with_what_fits() {
    let error = generate_with(
        "- (1 points) Huge\n  - **Space**\n    - 60 lines\n",
        AssignmentStyle::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.starts_with("Question 1's answer space of 60 lines is taller than a page; at most "),
        "{error}"
    );
}

#[test]
fn the_region_map_follows_the_sized_boxes() {
    let a = generate("- (1 points) One\n  - **Space**\n    - 5 lines\n- (1 points) Two\n");
    let first = &a.layout.questions()[0];
    let rect = a.layout.drawn[0].rect;
    assert!((first.bbox.height - (rect.height() / LETTER_H * 1e4).round() / 1e4).abs() < 1e-9);
}

// The rest of the layout rules.

#[test]
fn the_letter_page_and_the_standard_header() {
    let a = generate("- (2 points) Short?\n- (3 points) Also short?\n");
    assert_eq!((a.layout.page_w, a.layout.page_h), (LETTER_W, LETTER_H));
    for q in &a.layout.drawn {
        assert!(q.region_rect.is_none());
        // The writing space starts 32 points below the box (header 30 + 2).
        assert!((q.answer_rect.unwrap().y0 - (q.rect.y0 + 32.0)).abs() < 1e-9);
    }
    // Page 1's header: name and student ID lines, centred on the page.
    let f = &a.layout.fields;
    assert_eq!(
        f.header,
        Rect::new(0.0, 0.0, LETTER_W, a.layout.drawn[0].rect.y0)
    );
    assert_eq!(height(f.student_name), 34.0);
    assert_eq!(f.student_name.width(), 240.0);
    assert!(f.student_id.unwrap().y0 - f.student_name.y1 == 16.0);
    assert_eq!(a.layout.name_field().page, 1);
    // The first question starts 22 points under the student ID line.
    assert!((a.layout.drawn[0].rect.y0 - (f.student_id.unwrap().y1 + 22.0)).abs() < 1e-9);
    assert!(a.page_ops[0].texts().contains(&"Space"));
}

#[test]
fn questions_that_do_not_fit_together_go_to_the_next_page() {
    let key: String = (1..=9)
        .map(|n| format!("- (1 points) Question {n}\n"))
        .collect();
    let a = generate(&key);
    assert!(a.pages >= 2);
    let on_page_1 = a.layout.drawn.iter().filter(|q| q.page_number == 1).count();
    assert!((1..9).contains(&on_page_1));
    // Later pages start under the running header: 36 + size + 24.
    let first_on_2 = a.layout.drawn.iter().find(|q| q.page_number == 2).unwrap();
    assert!(
        first_on_2.rect.y0 > 60.0 && first_on_2.rect.y0 < 80.0,
        "{}",
        first_on_2.rect.y0
    );
}

#[test]
fn long_text_wraps_instead_of_being_cut() {
    let long = "Explain in your own words why the loop below stops after exactly three \
                passes, and what each pass prints, before you trace it by hand.";
    let a = generate(&format!("- (2 points) {long}\n"));
    let texts = all_texts(&a);
    assert!(texts.len() > 1);
    let printed: Vec<&String> = texts
        .iter()
        .filter(|t| long.contains(t.as_str()) && t.len() > 6)
        .collect();
    assert!(
        printed.len() >= 2,
        "the prompt is on several lines: {texts:?}"
    );
    assert!(texts.iter().all(|t| !t.contains("...")));
    assert_eq!(
        printed
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        long
    );
    let q = &a.layout.drawn[0];
    // Wrapping makes the header taller than a one-line question's 30 points.
    assert!(q.answer_rect.unwrap().y0 > q.rect.y0 + 32.0);
    // Every printed line stays inside the box.
    let right = q.rect.x1;
    for op in &a.page_ops[0].ops {
        if let Op::Text { x, text, size, .. } = op {
            let width = Fonts::new().width(text, *size, false);
            assert!(x + width <= right + 1.0, "{text}");
        }
    }
}

#[test]
fn multiple_choice_options_are_printed_and_a_numeric_answer_gets_a_hint() {
    let a = generate(
        "- (4 points) Which structure is FIFO?\n  - **Choices**\n    - A) Stack\n    - B) Queue\n    - C) Tree\n    - D) Graph\n  - **Correct**\n    - B\n\n\
         - (4 points) Answer both parts.\n  - (2 points) Pick the prime number.\n    - **Choices**\n      - A) 4\n      - B) 5\n      - C) 6\n    - **Correct**\n      - B\n  - (2 points) Explain why.\n    - **Correct**\n      - 5 is only divisible by 1 and 5\n\n\
         - (5 points) How many milliliters are in a liter?\n  - **Correct**\n    - 1000 ±10 units:mL\n",
    );
    let texts = all_texts(&a);
    for needle in [
        "A)",
        "B)",
        "Stack",
        "Queue",
        "Pick the prime number.",
        "Answer in mL",
    ] {
        assert!(texts.iter().any(|t| t == needle), "{needle} in {texts:?}");
    }
    // A question with choices has no writing space; its parts with choices neither.
    assert!(question(&a, "q1").answer_rect.is_none());
    let q2 = question(&a, "q2");
    assert!(q2.subquestions[0].answer_rect.is_none());
    assert!(q2.subquestions[1].answer_rect.is_some());
    assert!(question(&a, "q3").answer_rect.is_some());
}

#[test]
fn the_continued_header_and_page_number_stay_inside_the_printable_area() {
    let questions = [QuestionInput::plain(
        "q1",
        Points::ZERO,
        "Explain the result.",
    )];
    let spec = TemplateSpec {
        continued_page_header: Some("Template Quiz Continued"),
        start_questions_on_first_page: false,
        ..TemplateSpec::letter("Template Quiz (A)")
    };
    let a = generate_template_pdf(&questions, &spec).unwrap();
    assert_eq!(a.pages, 2);
    assert_eq!(a.layout.drawn[0].page_number, 2);
    // Page 1 is only the header; its questions start on page 2.
    assert!(!a.page_ops[0].texts().contains(&"1"));
    let header = a.page_ops[1]
        .ops
        .iter()
        .find_map(|op| match op {
            Op::Text { text, y, size, .. } if text == "Template Quiz Continued" => {
                Some((*y, *size))
            }
            _ => None,
        })
        .unwrap();
    // The text's top (baseline minus its size) is at the print-safe margin.
    assert!(header.0 - header.1 >= PRINT_SAFE_MARGIN - 1.0);
    let number_baseline = a.page_ops[1]
        .ops
        .iter()
        .find_map(|op| match op {
            Op::Text { text, y, .. } if text == "2" => Some(*y),
            _ => None,
        })
        .unwrap();
    assert!(number_baseline <= LETTER_H - PRINT_SAFE_MARGIN + 1.0);
    PdfDocument::open(a.pdf).unwrap();
}

#[test]
fn a_question_that_can_never_fit_is_refused() {
    let mut question = QuestionInput::plain("q1", Points::ZERO, "x");
    question.choices = (0..40)
        .map(|i| input::ChoiceInput {
            label: format!("{i}"),
            text: "x".into(),
        })
        .collect();
    let error = generate_template_pdf(&[question], &TemplateSpec::letter("T")).unwrap_err();
    assert!(
        error.to_string().contains("does not fit on page 1"),
        "{error}"
    );
}

// Labels, borders and writing space.

#[test]
fn labels_follow_the_style() {
    let p = |v: f64| crate::qa::normalize_points(v, "p").unwrap();
    for (label, q, part) in [
        (LabelFormat::Standard, "1.  (10 pts)", "a) (3 pts)"),
        (
            LabelFormat::Problem,
            "Problem 1  [10 points]",
            "(a) [3 points]",
        ),
        (
            LabelFormat::Question,
            "Question 1  (10 points)",
            "(a) (3 points)",
        ),
    ] {
        assert_eq!(question_label("1", p(10.0), label), q);
        assert_eq!(part_label("a", p(3.0), label), part);
        assert_eq!(part_label("a)", p(3.0), label), part);
    }
    assert_eq!(
        question_label("2", p(1.0), LabelFormat::Problem),
        "Problem 2  [1 point]"
    );
    assert_eq!(
        question_label("2", p(2.5), LabelFormat::Standard),
        "2.  (2.5 pts)"
    );
}

const KEY_WITH_PARTS: &str = "- (10 points) Explain collisions.\n  - **Correct**\n    - 25 units:m\n\
    - (6 points) Compute.\n  - (3 points) 2 + 2\n  - (3 points) Pick one\n    - **Choices**\n      - A) yes\n      - B) no\n    - **Correct**\n      - A\n\
    - (1 points) Draw a graph.\n";

fn lines_of(a: &GeneratedAssignment, color: Color) -> Vec<(f64, f64, f64, f64)> {
    a.page_ops
        .iter()
        .flat_map(|p| &p.ops)
        .filter_map(|op| match op {
            Op::Line {
                x0,
                y0,
                x1,
                y1,
                color: c,
                ..
            } if *c == color => Some((*x0, *y0, *x1, *y1)),
            _ => None,
        })
        .collect()
}

#[test]
fn settings_change_the_look_but_never_where_answers_are() {
    let plain = generate(KEY_WITH_PARTS);
    for space in [AnswerSpace::Lined, AnswerSpace::Grid] {
        let styled = generate_with(
            KEY_WITH_PARTS,
            AssignmentStyle {
                boxes: AnswerBoxStyle {
                    label: LabelFormat::Problem,
                    space,
                    border: true,
                },
            },
        )
        .unwrap();
        assert_eq!(styled.layout, plain.layout);
        let texts = all_texts(&styled);
        for needle in [
            "Problem 1  [10 points]",
            "(a) [3 points]",
            "Problem 3  [1 point]",
            "Answer in m",
        ] {
            assert!(texts.iter().any(|t| t == needle), "{needle}: {texts:?}");
        }
        let color = if space == AnswerSpace::Lined {
            answer_boxes::LINE_GRAY
        } else {
            answer_boxes::GRID_GRAY
        };
        assert!(!lines_of(&styled, color).is_empty());
        // One black border rectangle per question.
        let borders = styled
            .page_ops
            .iter()
            .flat_map(|p| &p.ops)
            .filter(|op| {
                matches!(
                    op,
                    Op::Rect {
                        stroke: Some(_),
                        fill: None,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(borders, 3);
        PdfDocument::open(styled.pdf).unwrap();
    }
}

#[test]
fn ruled_lines_stay_out_of_choices_and_are_lighter_than_ink() {
    let a = generate_with(
        KEY_WITH_PARTS,
        AssignmentStyle {
            boxes: AnswerBoxStyle {
                space: AnswerSpace::Lined,
                ..Default::default()
            },
        },
    )
    .unwrap();
    let choices = &question(&a, "q2").subquestions[1];
    assert!(choices.answer_rect.is_none());
    for (_, y0, _, _) in lines_of(&a, answer_boxes::LINE_GRAY) {
        assert!(
            !(choices.rect.y0 + 20.0 < y0 && y0 < choices.rect.y1 - 2.0),
            "line over the choices"
        );
    }
    // Lines are spaced LINE_SPACING apart, starting one spacing below the top
    // of the space (below the hint when there is one).
    let q1 = question(&a, "q1");
    let ys: Vec<f64> = lines_of(&a, answer_boxes::LINE_GRAY)
        .into_iter()
        .map(|l| l.1)
        .filter(|y| *y > q1.rect.y0 && *y < q1.rect.y1)
        .collect();
    assert!(ys.len() >= 3, "{ys:?} in {:?}", q1.answer_rect);
    let first = q1.answer_rect.unwrap().y0 + answer_boxes::HINT_HEIGHT + LINE_SPACING;
    assert!((ys[0] - first).abs() < 1e-9);
    assert!(
        ys.windows(2)
            .all(|w| (w[1] - w[0] - LINE_SPACING).abs() < 1e-9)
    );
    // 0.80 gray is about 204 of 255, well above the 180 that counts as ink on a scan.
    assert!(answer_boxes::LINE_GRAY.0 * 255.0 > 180.0 + 15.0);
    assert!(answer_boxes::GRID_GRAY.0 * 255.0 > 180.0 + 15.0);
}

#[test]
fn a_grid_is_whole_squares_centred_in_the_space() {
    let a = generate_with(
        "- (1 points) Draw\n",
        AssignmentStyle {
            boxes: AnswerBoxStyle {
                space: AnswerSpace::Grid,
                ..Default::default()
            },
        },
    )
    .unwrap();
    let space = a.layout.drawn[0].answer_rect.unwrap();
    let grid = lines_of(&a, answer_boxes::GRID_GRAY);
    let vertical: Vec<f64> = grid.iter().filter(|l| l.0 == l.2).map(|l| l.0).collect();
    let columns = (space.width() / answer_boxes::GRID_SPACING).floor() as usize;
    assert_eq!(vertical.len(), columns + 1);
    let (left, right) = (vertical[0], *vertical.last().unwrap());
    assert!(
        (left - space.x0 - (space.x1 - right)).abs() < 1e-9,
        "centred"
    );
    assert!(
        vertical
            .windows(2)
            .all(|w| (w[1] - w[0] - answer_boxes::GRID_SPACING).abs() < 1e-9)
    );
}

// Code and images.

#[test]
fn the_writing_space_starts_below_code_and_images() {
    let key = "- (4 points) What prints?\n  - **Code**\n    ```python\n    for i in range(3):\n        print(i)\n    ```\n\
        - (6 points) Use the graph.\n  - **Image**\n    - ![Graph](assets/plant-growth-chart.png){width=100%}\n  - (3 points) Largest value?\n  - (3 points) Sketch it.\n    - **Image**\n      - ![Small](assets/plant-growth-chart.png){width=35%}\n";
    let a = generate(key);
    let q1 = question(&a, "q1");
    let region = q1.region_rect.unwrap();
    assert_eq!(
        (region.x0, region.x1, region.y1),
        (q1.rect.x0, q1.rect.x1, q1.rect.y1)
    );
    // Two code lines: 30 header + 2 * 10.5 lines + 2 * 5 padding + 6 gap.
    assert!((region.y0 - (q1.rect.y0 + 30.0 + 2.0 * 10.5 + 10.0 + 6.0)).abs() < 1e-9);
    // The code is printed above the region, in the fixed-width font, on a light box.
    let page = &a.page_ops[q1.page_number - 1];
    let code_y: Vec<f64> = page
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Text {
                font: FontKind::Mono,
                y,
                ..
            } => Some(*y),
            _ => None,
        })
        .collect();
    assert_eq!(code_y.len(), 2);
    assert!(code_y.iter().all(|y| *y <= region.y0));
    assert!(
        page.ops
            .iter()
            .any(|op| matches!(op, Op::Rect { fill: Some(f), .. } if *f == media::CODE_BACKGROUND))
    );

    let q2 = question(&a, "q2");
    let [part_a, part_b] = &q2.subquestions[..] else {
        panic!("two parts")
    };
    assert!(part_a.region_rect.is_none());
    assert!(part_b.region_rect.unwrap().y0 > part_b.rect.y0 + 18.0);
    let images: Vec<Rect> = a.page_ops[q2.page_number - 1]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Image { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(images.len(), 2);
    // The question's picture sits above its parts, the part's above its writing space;
    // widths are shares of the width available.
    assert!(images[0].y1 <= part_a.rect.y0);
    assert!(
        (images[0].width() - (q2.rect.width() - 16.0)).abs() < 1e-6
            || images[0].height() <= 792.0 * 0.4 + 1e-6
    );
    assert!(images[1].y1 <= part_b.region_rect.unwrap().y0);
    assert!((images[1].width() - (part_b.rect.width() - 22.0) * 0.35).abs() < 1e-6);
    // The region map cuts out only the writing space.
    let mapped = a.layout.questions();
    let m1 = mapped.iter().find(|m| m.question_id == "q1").unwrap();
    assert_eq!(m1.bbox.y, (region.y0 / LETTER_H * 1e4).round() / 1e4);
}

#[test]
fn a_picture_students_draw_on_is_inside_the_answer_box() {
    // A question with code, a printed table, then axes to sketch on; and a
    // part whose only picture is axes to sketch on.
    let key = "- (4 points) Sketch it.\n  - **Code**\n    ```\n    f(x) = x^2 - 4\n    ```\n  - **Image**\n    - ![Table](assets/plant-growth-chart.png){width=35%}\n    - ![Axes](assets/blank-axes.png){width=35% draw}\n\
        - (6 points) Two parts.\n  - (3 points) Label it.\n    - **Image**\n      - ![Axes](assets/blank-axes.png){width=35% draw}\n  - (3 points) Explain.\n";
    let a = generate(key);
    let images = |page: usize| -> Vec<Rect> {
        a.page_ops[page - 1]
            .ops
            .iter()
            .filter_map(|op| match op {
                Op::Image { rect, .. } => Some(*rect),
                _ => None,
            })
            .collect()
    };
    let q1 = question(&a, "q1");
    let region = q1.region_rect.unwrap();
    let [table, axes] = images(q1.page_number)[..2] else {
        panic!("two pictures")
    };
    // The code and the table stay out; the box starts at the axes.
    assert!(table.y1 <= region.y0);
    assert!((region.y0 - axes.y0).abs() < 1e-9, "{region:?} {axes:?}");
    assert_eq!(region.y1, q1.rect.y1);

    let q2 = question(&a, "q2");
    let part = &q2.subquestions[0];
    let part_region = part.region_rect.unwrap();
    let axes = *images(q2.page_number).last().unwrap();
    assert!((part_region.y0 - axes.y0).abs() < 1e-9);
    assert!(part_region.y0 > part.rect.y0, "the part's text stays out");
    // The region map students' answers are cut by says the same.
    let mapped = a.layout.questions();
    let m1 = mapped.iter().find(|m| m.question_id == "q1").unwrap();
    assert_eq!(m1.bbox.y, (region.y0 / LETTER_H * 1e4).round() / 1e4);
}

#[test]
fn tall_pictures_are_capped_and_keep_their_shape() {
    let a =
        generate("- (2 points) Q\n  - **Image**\n    - ![T](assets/blank-axes.png){width=100%}\n");
    let Some(Op::Image { rect, .. }) = a.page_ops[0]
        .ops
        .iter()
        .find(|op| matches!(op, Op::Image { .. }))
    else {
        panic!("an image");
    };
    // 764 x 1016: at full width it would be 600 tall; the cap is 40% of the page.
    assert!((rect.height() - LETTER_H * 0.4).abs() < 1e-9);
    assert!((rect.height() / rect.width() - 1016.0 / 764.0).abs() < 1e-9);
    PdfDocument::open(a.pdf).unwrap();
}

#[test]
fn a_missing_picture_or_resolver_is_reported() {
    let error = generate_with(
        "- (2 points) Q\n  - **Image**\n    - ![x](nope.png)\n",
        AssignmentStyle::default(),
    )
    .unwrap_err();
    assert_eq!(error.to_string(), "Image not found: nope.png");
    let document = parse_qa_markdown("- (2 points) Q\n  - **Image**\n    - ![x](a.png)\n").unwrap();
    let error = render_assignment(&document, None, None, AssignmentStyle::default()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "This answer key has images, but no folder to find them in."
    );
    let garbage = |_: &str| Ok(b"not a picture".to_vec());
    let error =
        render_assignment(&document, None, Some(&garbage), AssignmentStyle::default()).unwrap_err();
    assert_eq!(error.to_string(), "Can't read the image a.png.");
}

#[test]
fn versions_are_chosen_and_labelled() {
    let document = parse_qa_markdown(
        "---\ntitle: V\n---\n\n## Version A\n\n- (1 points) First\n\n## Version B\n\n- (1 points) Second\n- (1 points) Third\n",
    )
    .unwrap();
    let b = render_assignment(&document, Some("B"), None, AssignmentStyle::default()).unwrap();
    assert_eq!(b.layout.drawn.len(), 2);
    assert!(b.page_ops[0].texts().contains(&"V (B)"));
    let error =
        render_assignment(&document, Some("C"), None, AssignmentStyle::default()).unwrap_err();
    assert_eq!(error.to_string(), "Choose an available assignment version.");
}

#[test]
fn formatted_text_prints_in_runs() {
    let a = generate("- (1 points) Find **the** *value* of x.\n");
    let ops = &a.page_ops[0].ops;
    let bold = ops
        .iter()
        .any(|op| matches!(op, Op::Text { text, font: FontKind::Bold, .. } if text == "the"));
    let slanted = ops
        .iter()
        .any(|op| matches!(op, Op::Text { text, slant: true, .. } if text == "value"));
    assert!(bold && slanted);
    PdfDocument::open(a.pdf).unwrap();
}

/// Writes page images when `GC_RENDER_DIR` is set, to look at them by eye.
#[test]
fn render_sample_pages_for_a_look() {
    let Some(dir) = std::env::var_os("GC_RENDER_DIR") else {
        return;
    };
    let assignment = sample_assignment();
    std::fs::write(Path::new(&dir).join("sample.pdf"), &assignment.pdf).unwrap();
    let document = PdfDocument::open(assignment.pdf).unwrap();
    for index in 0..assignment.pages {
        let page = document.render_page(index, 100).unwrap();
        let mut ppm = format!("P6\n{} {}\n255\n", page.width, page.height).into_bytes();
        ppm.extend_from_slice(&page.rgb);
        std::fs::write(Path::new(&dir).join(format!("page-{}.ppm", index + 1)), ppm).unwrap();
    }
}

/// Every character of a chemical formula or a power in a prompt is one the
/// bundled fonts can draw, once subscripts are cut out, so none prints as a box.
#[test]
fn a_formula_prints_without_boxes() {
    let made = generate(
        "- (4 points) Balance **C₃H₈** + O₂ = CO₂ + H₂O, with 10²⁴ molecules.\n  - **Correct**\n    - 5\n",
    );
    let fonts = Fonts::new();
    let mut lowered = String::new();
    for op in made.page_ops.iter().flat_map(|page| &page.ops) {
        let Op::Text { text, font, .. } = op else {
            continue;
        };
        let face = fonts.face(*font);
        for piece in face.pieces(text) {
            assert_eq!(face.drawable(&piece.text), piece.text);
            if piece.drop > 0.0 {
                lowered.push_str(&piece.text);
            }
        }
    }
    assert_eq!(lowered, "38222");
}
