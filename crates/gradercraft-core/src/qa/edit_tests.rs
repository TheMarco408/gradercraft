//! Tests for rendering, editing and replacing rubric options.

use super::editing::{DocumentEdit, QuestionEdit, QuestionOrder, SpaceEdit, VersionEdit};
use super::error::QaEditError;
use super::scoring::{RubricOptionKind, RubricSelectionMode};
use super::tests::{
    HEAD, MEDIA_KEY, OPEN_CHOICES, SUBQ, flat, markdown_files, outcomes_doc, points_key,
    rubric_with_comments,
};
use super::*;

fn parse(content: &str) -> QaDocument {
    parse_qa_markdown(content).unwrap_or_else(|e| panic!("should parse: {e}\n{content}"))
}

fn pts(value: f64) -> Points {
    normalize_points(value, "test").unwrap()
}

fn lines(n: u32) -> Option<Space> {
    Some(Space::Lines(n))
}

fn edit_ok(source: &str, edits: &[QuestionEdit], meta: Option<&DocumentEdit>) -> String {
    edit_qa_markdown(source, edits, meta).unwrap_or_else(|e| panic!("edit failed: {e}"))
}

fn edit_err(source: &str, edits: &[QuestionEdit], meta: Option<&DocumentEdit>) -> String {
    edit_qa_markdown(source, edits, meta)
        .expect_err("edit should fail")
        .to_string()
}

/// An edit that changes nothing.
fn same(question: &QaQuestion) -> QuestionEdit {
    QuestionEdit {
        source_line: question.source_line.0.unwrap() as i64,
        prompt: question.prompt.clone(),
        points: question.points,
        answers: question.answers.clone(),
        rubric: question.rubric.clone(),
        ..QuestionEdit::default()
    }
}

fn same_part(part: &QaSubquestion) -> QuestionEdit {
    QuestionEdit {
        source_line: part.source_line.0.unwrap() as i64,
        prompt: part.prompt.clone(),
        points: part.points,
        answers: part.answers.clone(),
        rubric: part.rubric.clone(),
        ..QuestionEdit::default()
    }
}

fn new_question(line: i64, prompt: &str, points: f64) -> QuestionEdit {
    QuestionEdit {
        source_line: line,
        prompt: prompt.to_string(),
        points: pts(points),
        ..QuestionEdit::default()
    }
}

fn new_part(line: i64, parent: i64, prompt: &str) -> QuestionEdit {
    QuestionEdit {
        parent_source_line: Some(parent),
        points: pts(1.0),
        ..new_question(line, prompt, 1.0)
    }
}

fn code(text: &str, language: &str) -> QaCode {
    QaCode {
        text: text.to_string(),
        language: language.to_string(),
    }
}

fn image(src: &str, alt: &str, width: u32) -> QaImage {
    QaImage {
        src: src.to_string(),
        alt: alt.to_string(),
        width,
        draw: false,
    }
}

fn labels_deltas(rubric: &[QaRubricItem]) -> Vec<(&str, Option<f64>)> {
    rubric
        .iter()
        .map(|item| (item.label.as_str(), item.points_delta))
        .collect()
}

// ---- replacing rubric options ----------------------------------------------

const CONVERT: &str = "\n- (10 points) Convert.\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct (-5)\n    - Incorrect (-10)\n";

#[test]
fn replace_qa_rubric_options_updates_nested_partial_items() {
    let mut document = parse(CONVERT);
    replace_qa_rubric_options(
        &mut document,
        "q1",
        &[
            flat(
                "Correct",
                0.0,
                RubricOptionKind::Correct,
                RubricSelectionMode::Exclusive,
            ),
            flat(
                "Partially Correct - Minor issue",
                -2.0,
                RubricOptionKind::Partial,
                RubricSelectionMode::Checklist,
            ),
            flat(
                "Partially Correct - Major issue",
                -8.0,
                RubricOptionKind::Partial,
                RubricSelectionMode::Checklist,
            ),
            flat(
                "Incorrect",
                -10.0,
                RubricOptionKind::Incorrect,
                RubricSelectionMode::Exclusive,
            ),
        ],
        None,
    )
    .unwrap();

    let reparsed = parse(&render_qa_markdown(&document));
    let rubric = &reparsed.questions[0].rubric;
    assert_eq!(
        labels_deltas(rubric),
        [
            ("Correct", Some(0.0)),
            ("Partially Correct", None),
            ("Incorrect", Some(-10.0))
        ]
    );
    assert_eq!(
        labels_deltas(&rubric[1].subitems),
        [("Minor issue", Some(-2.0)), ("Major issue", Some(-8.0))]
    );
}

fn exclusive(label: &str, delta: f64) -> QaRubricFlatOption {
    let kind = match label {
        "Correct" => RubricOptionKind::Correct,
        "Incorrect" => RubricOptionKind::Incorrect,
        _ => RubricOptionKind::Partial,
    };
    flat(label, delta, kind, RubricSelectionMode::Exclusive)
}

#[test]
fn replace_qa_rubric_options_rejects_missing_required_categories() {
    let mut document = parse(CONVERT);
    let error = replace_qa_rubric_options(
        &mut document,
        "q1",
        &[
            exclusive("Correct", 0.0),
            exclusive("Partially Correct", -5.0),
        ],
        None,
    )
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "rubric must contain exactly one Incorrect option"
    );
    // Nothing changed.
    assert_eq!(document, parse(CONVERT));
}

#[test]
fn replace_qa_rubric_options_other_errors() {
    let mut document = parse(CONVERT);
    let mut run = |options: &[QaRubricFlatOption]| {
        replace_qa_rubric_options(&mut document, "q1", options, None)
            .unwrap_err()
            .to_string()
    };
    assert_eq!(run(&[]), "rubric must include at least one option");
    assert_eq!(
        run(&[exclusive(" ", 0.0)]),
        "rubric option labels cannot be blank"
    );
    assert_eq!(
        run(&[exclusive("Correct", 0.0), exclusive("Correct", 0.0)]),
        "rubric option labels must be unique"
    );
    assert_eq!(
        run(&[exclusive("Incorrect", -10.0), exclusive("Partial", -2.0)]),
        "rubric must contain exactly one Correct option"
    );
    assert_eq!(
        run(&[exclusive("Correct", 0.0), exclusive("Incorrect", -10.0)]),
        "rubric must include at least one partial-credit option"
    );
    // `Partially Correct - ` and `Bonus - ` are stripped before the prefix is
    // looked for, so a blank name after them cannot be reached.
    let missing = replace_qa_rubric_options(&mut parse(CONVERT), "q9", &[], None).unwrap_err();
    assert!(matches!(missing, QaEditError::Lookup(_)));
    assert_eq!(missing.to_string(), "question not found in QA file: q9");
}

#[test]
fn replace_qa_rubric_options_rejects_mixed_awards_and_deductions() {
    let mut document = parse(CONVERT);
    let error = replace_qa_rubric_options(
        &mut document,
        "q1",
        &[
            exclusive("Correct", 0.0),
            flat(
                "Partially Correct - No",
                2.0,
                RubricOptionKind::Partial,
                RubricSelectionMode::Checklist,
            ),
            exclusive("Incorrect", -10.0),
        ],
        None,
    )
    .unwrap_err();
    assert!(error.to_string().contains("mixes awards"), "{error}");
}

#[test]
fn replace_qa_rubric_options_updates_only_selected_version() {
    let mut document = parse(
        "---
title: Quiz
---

## Version A

- (10 points) Convert A.
  - **Rubric**
    - Correct (+0)
    - Partially Correct (-5)
    - Incorrect (-10)

## Version B

- (10 points) Convert B.
  - **Rubric**
    - Correct (+0)
    - Partially Correct (-4)
    - Incorrect (-10)
",
    );
    replace_qa_rubric_options(
        &mut document,
        "q1",
        &[
            exclusive("Correct", 0.0),
            exclusive("Partially Correct", -2.0),
            exclusive("Incorrect", -10.0),
        ],
        Some("B"),
    )
    .unwrap();

    assert_eq!(
        flatten_rubric_options(&document.version_questions.get("A").unwrap()[0].rubric),
        [
            exclusive("Correct", 0.0),
            exclusive("Partially Correct", -5.0),
            exclusive("Incorrect", -10.0)
        ]
    );
    assert_eq!(
        flatten_rubric_options(&document.version_questions.get("B").unwrap()[0].rubric),
        [
            exclusive("Correct", 0.0),
            exclusive("Partially Correct", -2.0),
            exclusive("Incorrect", -10.0)
        ]
    );
    // `questions` is still the first version's.
    assert_eq!(
        &document.questions,
        document.version_questions.get("A").unwrap()
    );

    // Replacing in the first version keeps `questions` in step.
    replace_qa_rubric_options(
        &mut document,
        "q1",
        &[
            exclusive("Correct", 0.0),
            exclusive("Partially Correct", -1.0),
            exclusive("Incorrect", -10.0),
        ],
        None,
    )
    .unwrap();
    assert_eq!(
        flatten_rubric_options(&document.questions[0].rubric)[1].points_delta,
        -1.0
    );
    assert_eq!(
        &document.questions,
        document.version_questions.get("A").unwrap()
    );
}

#[test]
fn replace_qa_rubric_options_preserves_default_comments() {
    let mut document = parse(&rubric_with_comments());
    let options = flatten_rubric_options(&document.questions[0].rubric);
    replace_qa_rubric_options(&mut document, "q1", &options, None).unwrap();
    let preserved = flatten_rubric_options(&document.questions[0].rubric);
    assert_eq!(
        preserved
            .iter()
            .map(|o| &o.default_comment)
            .collect::<Vec<_>>(),
        options
            .iter()
            .map(|o| &o.default_comment)
            .collect::<Vec<_>>()
    );
}

#[test]
fn replace_qa_rubric_options_works_on_a_part() {
    let mut document = parse(
        "- (6 points) Q\n  - (3 points) a\n    - **Rubric**\n      - Correct (+0)\n      - Partially Correct (-1)\n      - Incorrect (-3)\n",
    );
    replace_qa_rubric_options(
        &mut document,
        "q1a",
        &[
            exclusive("Correct", 0.0),
            exclusive("Partially Correct", -2.0),
            exclusive("Incorrect", -3.0),
        ],
        None,
    )
    .unwrap();
    assert_eq!(
        document.questions[0].subquestions[0].rubric[1].points_delta,
        Some(-2.0)
    );
}

// ---- rendering -------------------------------------------------------------

#[test]
fn rubric_default_comments_round_trip() {
    let document = parse(&rubric_with_comments());
    let rendered = render_qa_markdown(&document);
    assert!(rendered.contains("**Comment** Clear explanation of the base case."));
    assert_eq!(render_qa_markdown(&parse(&rendered)), rendered);
    let reparsed = flatten_rubric_options(&parse(&rendered).questions[0].rubric);
    assert_eq!(
        reparsed
            .iter()
            .map(|o| &o.default_comment)
            .collect::<Vec<_>>(),
        flatten_rubric_options(&document.questions[0].rubric)
            .iter()
            .map(|o| &o.default_comment)
            .collect::<Vec<_>>()
    );
}

#[test]
fn rubric_without_comments_renders_no_comment() {
    let document = parse(CONVERT);
    assert!(!render_qa_markdown(&document).contains("**Comment**"));
}

#[test]
fn select_all_round_trips_its_labels() {
    let document = parse(
        "\n- (2 points) Pick every prime\n  - **Choices**\n    - A) 2\n    - B) 4\n    - C) 5\n  - **Correct**\n    - C\n    - A\n",
    );
    assert_eq!(
        parse(&render_qa_markdown(&document)).questions[0].correct_choice_labels,
        ["A", "C"]
    );
}

#[test]
fn render_round_trip_preserves_versions_and_question_structure() {
    let content = "---
title: Round Trip Quiz
instructions: Show all work.
questions_start_page: 1
---

## Version A

- (6 points) A root question
  - **Rubric**
    - Correct (+0)
    - Partially Correct (-2)
    - Incorrect (-6)
  - (3 points) A part one
    - **Correct**
      - alpha
  - (3 points) A part two
    - **Correct**
      - beta

## Version B

- (6 points) B root question
  - **Correct**
    - gamma
";
    let parsed = parse(content);
    let rendered = render_qa_markdown(&parsed);
    // Canonical input renders back to itself.
    assert_eq!(rendered, content);
    let reparsed = parse(&rendered);
    assert_eq!(reparsed, parsed);
    assert_eq!(reparsed.title.as_deref(), Some("Round Trip Quiz"));
    assert_eq!(reparsed.versions, ["A", "B"]);
    assert_eq!(
        reparsed.version_questions.get("B").unwrap()[0].answers,
        ["gamma"]
    );
}

#[test]
fn render_round_trip_preserves_multiple_choice_structure() {
    let content = "---
title: Multiple Choice Quiz
questions_start_page: 1
---

## Version A

- (4 points) Which one is a queue operation?
  - **Choices**
    - A) push
    - B) enqueue
    - C) pop
  - **Correct**
    - B

- (4 points) Answer both parts.
  - (2 points) Pick the prime number.
    - **Choices**
      - A) 4
      - B) 5
      - C) 6
    - **Correct**
      - B
  - (2 points) Explain why.
    - **Correct**
      - 5 has exactly two positive divisors
";
    let parsed = parse(content);
    let rendered = render_qa_markdown(&parsed);
    assert_eq!(rendered, content);
    assert_eq!(parse(&rendered), parsed);
}

#[test]
fn crlf_source_lines_do_not_take_part_in_rendering() {
    let content = "---
title: Line locations
instructions: |
  This frontmatter contains a bullet.
  - (2 points) Repeated prompt.
---

## Version A

- (2 points) Repeated prompt.
  - (1 point) Repeated prompt.
    - **Correct**
      - An answer.
  - (1 point) Repeated prompt.
    - **Correct**
      - Another answer.

## Version B

- (2 points) Repeated prompt.
  - **Correct**
    - A different answer.
"
    .replace('\n', "\r\n");
    let document = parse(&content);
    let rendered = render_qa_markdown(&document);
    assert!(!rendered.contains("source_line"));
    assert_eq!(parse(&rendered), document);
}

#[test]
fn render_edge_cases() {
    // Blank choice text, blank criterion label, comment, notes, 1 point.
    let mut document = parse("- (1 point) Q\n  - **Correct**\n    - x\n");
    assert_eq!(
        render_qa_markdown(&document),
        "---\nquestions_start_page: 1\n---\n\n- (1 point) Q\n  - **Correct**\n    - x\n"
    );
    document.questions[0].prompt = "line one\nline two  ".to_string();
    document.questions[0].answers = vec!["a\nb".to_string(), " ".to_string()];
    assert_eq!(
        render_qa_markdown(&document),
        "---\nquestions_start_page: 1\n---\n\n- (1 point) line one\n  line two\n  - **Correct**\n    - a\n      b\n"
    );
    document.questions[0].prompt = "   ".to_string();
    assert!(render_qa_markdown(&document).contains("- (1 point)\n"));
    assert_eq!(render_space(Space::Lines(1)), "1 line");
    assert_eq!(render_space(Space::Lines(12)), "12 lines");
    assert_eq!(render_space(Space::RestOfPage), "rest of page");
}

#[test]
fn frontmatter_renders_every_field() {
    let source = "---\ntitle: T\ninstructions: |\n  one\n  two\ncontinued_page_header: Cont\nquestions_start_page: 2\ndate: D\ntime_limit: 20 min\n---\n\n- (1 points) Q\n";
    let document = parse(source);
    assert_eq!(
        render_qa_markdown(&document),
        "---\ntitle: T\ninstructions: |\n  one\n  two\ncontinued_page_header: Cont\nquestions_start_page: 2\ndate: D\ntime_limit: 20 min\n---\n\n- (1 point) Q\n"
    );
}

// ---- answer space ----------------------------------------------------------

#[test]
fn space_round_trips() {
    let key = format!(
        "{HEAD}- (5 points) Graph it.
  - **New page**
  - **Space**
    - 12 lines
- (4 points) Parts
  - (2 points) a
    - **Space**
      - 1 line
  - (2 points) b
- (1 points) Last
  - **Space**
    - Rest of the page
"
    );
    let document = parse(&key);
    let rendered = render_qa_markdown(&document);
    assert!(rendered.contains("    - 12 lines\n"));
    assert!(rendered.contains("      - 1 line\n"));
    assert!(rendered.contains("    - rest of page\n"));
    assert_eq!(parse(&rendered), document);
}

#[test]
fn keys_without_space_render_without_space() {
    let rendered = render_qa_markdown(&parse(&format!(
        "{HEAD}- (2 points) Q\n  - **Correct**\n    - 2\n"
    )));
    assert!(!rendered.contains("Space") && !rendered.contains("New page"));
}

const EDIT_SOURCE: &str = "---
title: Q
---

- (2 points) One
  - **Correct**
    - 2
- (2 points) Two
  - **Space**
    - 5 lines
- (2 points) Three
  - (1 points) a
    - **Space**
      - 2 lines
  - (1 points) b
";

#[test]
fn an_edit_adds_space_and_a_new_page() {
    let one = &parse(EDIT_SOURCE).questions[0];
    let out = edit_ok(
        EDIT_SOURCE,
        &[QuestionEdit {
            space: Some(SpaceEdit::Space(Space::Lines(8))),
            new_page: Some(true),
            ..same(one)
        }],
        None,
    );
    assert!(out.contains("  - **Space**\n    - 8 lines\n  - **New page**\n- (2 points) Two"));
    let first = &parse(&out).questions[0];
    assert_eq!((first.space, first.new_page), (lines(8), true));
}

#[test]
fn an_edit_changes_or_removes_space() {
    let two = &parse(EDIT_SOURCE).questions[1];
    let rest = edit_ok(
        EDIT_SOURCE,
        &[QuestionEdit {
            space: Some(SpaceEdit::Space(Space::RestOfPage)),
            ..same(two)
        }],
        None,
    );
    assert_eq!(parse(&rest).questions[1].space, Some(Space::RestOfPage));
    let auto = edit_ok(
        EDIT_SOURCE,
        &[QuestionEdit {
            space: Some(SpaceEdit::Auto),
            ..same(two)
        }],
        None,
    );
    assert!(
        !auto
            .split("- (2 points) Three")
            .next()
            .unwrap()
            .contains("**Space**")
    );
    assert_eq!(parse(&auto).questions[1].space, None);
}

#[test]
fn an_edit_that_leaves_space_alone_keeps_the_file() {
    let document = parse(EDIT_SOURCE);
    let edits = [
        same(&document.questions[1]),
        same_part(&document.questions[2].subquestions[0]),
    ];
    assert_eq!(edit_ok(EDIT_SOURCE, &edits, None), EDIT_SOURCE);
}

#[test]
fn an_edit_sizes_a_part() {
    let part = &parse(EDIT_SOURCE).questions[2].subquestions[1];
    let out = edit_ok(
        EDIT_SOURCE,
        &[QuestionEdit {
            space: Some(SpaceEdit::Space(Space::Lines(3))),
            ..same_part(part)
        }],
        None,
    );
    let document = parse(&out);
    let parts = &document.questions[2].subquestions;
    assert_eq!((parts[0].space, parts[1].space), (lines(2), lines(3)));
}

#[test]
fn a_part_never_starts_a_new_page() {
    let part = &parse(EDIT_SOURCE).questions[2].subquestions[0];
    let out = edit_ok(
        EDIT_SOURCE,
        &[QuestionEdit {
            new_page: Some(true),
            ..same_part(part)
        }],
        None,
    );
    let error = parse_qa_markdown(&out).unwrap_err();
    assert!(error.message.to_lowercase().contains("new page"), "{error}");
}

// ---- code and images -------------------------------------------------------

#[test]
fn media_round_trips() {
    let document = parse(MEDIA_KEY);
    assert_eq!(parse(&render_qa_markdown(&document)), document);
}

#[test]
fn code_with_fences_inside_gets_a_longer_fence() {
    let lines = media::render_code(&code("print('```')\n```", ""));
    assert_eq!(lines[0], "````");
    assert_eq!(lines.last().unwrap(), "````");
    assert_eq!(
        media::render_code(&code("x", "python")),
        ["```python", "x", "```"]
    );
    // A run of two backticks needs no longer fence.
    assert_eq!(media::render_code(&code("``", ""))[0], "```");
    assert_eq!(
        media::render_image(&image("a.png", "has ] and\nnewline ", 35)),
        "![has  and newline](a.png){width=35%}"
    );
}

#[test]
fn visual_edits_change_images_and_code_only() {
    let document = parse(MEDIA_KEY);
    let [first, second] = &document.questions[..] else {
        panic!("two questions")
    };
    let edited = edit_ok(
        MEDIA_KEY,
        &[
            QuestionEdit {
                code: Some(code("print(1)", "python")),
                ..same(first)
            },
            QuestionEdit {
                images: Some(vec![image("assets/graph.png", "Graph of f", 100)]),
                ..same(second)
            },
        ],
        None,
    );
    let changed = parse(&edited);
    assert_eq!(changed.questions[0].code, Some(code("print(1)", "python")));
    assert_eq!(changed.questions[0].answers, ["4"]);
    assert_eq!(
        changed.questions[1].images,
        [image("assets/graph.png", "Graph of f", 100)]
    );
    assert_eq!(changed.questions[1].subquestions, second.subquestions);

    let removed = parse(&edit_ok(
        MEDIA_KEY,
        &[
            QuestionEdit {
                code: Some(code("", "")),
                ..same(first)
            },
            QuestionEdit {
                images: Some(vec![]),
                ..same(second)
            },
        ],
        None,
    ));
    assert!(removed.questions[0].code.is_none());
    assert_eq!(removed.questions[0].answers, ["4"]);
    assert!(removed.questions[1].images.is_empty());
    assert_eq!(removed.questions[1].subquestions.len(), 2);

    let added = parse(&edit_ok(
        MEDIA_KEY,
        &[QuestionEdit {
            images: Some(vec![image("assets/d.png", "Diagram", 60)]),
            ..new_question(-1, "Label the diagram.", 2.0)
        }],
        None,
    ));
    assert_eq!(
        added.questions[2].images,
        [image("assets/d.png", "Diagram", 60)]
    );
}

const ANSWER_MEDIA_KEY: &str = "---
title: Answers
---

- (4 points) Write a function.
  - **Code**
    ```python
    def f(n):
        pass
    ```
  - **Answer**
    - see code
  - **Answer code**
    ```python
    def f(n):
        return SECRET_ANSWER_MARKER  # kept

        ## not a version
    ```

- (3 points) Draw a parabola.
  - **Answer image**
    - ![Parabola y = x^2](assets/parabola.png){width=60%}
    - ![Second](assets/second.jpg)

- (6 points) Two parts.
  - (3 points) Part with picture.
    - **Answer image**
      - ![Part](assets/part.png){width=35%}
  - (3 points) Part with code.
    - **Answer code**
      ```text
      42
      ```
";

#[test]
fn round_trip_keeps_answer_images_and_code() {
    let document = parse(ANSWER_MEDIA_KEY);
    assert_eq!(parse(&render_qa_markdown(&document)), document);
}

#[test]
fn visual_edit_sets_and_clears_answer_media() {
    let document = parse(ANSWER_MEDIA_KEY);
    let [first, second, _] = &document.questions[..] else {
        panic!("three questions")
    };
    let edited = parse(&edit_ok(
        ANSWER_MEDIA_KEY,
        &[
            QuestionEdit {
                answer_code: Some(code("return 1", "python")),
                ..same(first)
            },
            QuestionEdit {
                answer_images: Some(vec![image("assets/new.png", "New", 100)]),
                answer_code: Some(code("x = 1", "")),
                ..same(second)
            },
        ],
        None,
    ));
    assert_eq!(
        edited.questions[0].answer_code,
        Some(code("return 1", "python"))
    );
    assert_eq!(edited.questions[0].answers, ["see code"]);
    assert_eq!(
        edited.questions[1].answer_images,
        [image("assets/new.png", "New", 100)]
    );
    assert_eq!(edited.questions[1].answer_code, Some(code("x = 1", "")));

    let cleared = parse(&edit_ok(
        ANSWER_MEDIA_KEY,
        &[
            QuestionEdit {
                answer_code: Some(code("", "")),
                ..same(first)
            },
            QuestionEdit {
                answer_images: Some(vec![]),
                ..same(second)
            },
        ],
        None,
    ));
    assert!(cleared.questions[0].answer_code.is_none() && cleared.questions[0].code.is_some());
    assert!(cleared.questions[1].answer_images.is_empty());

    let added = parse(&edit_ok(
        ANSWER_MEDIA_KEY,
        &[QuestionEdit {
            answer_images: Some(vec![image("assets/d.png", "D", 60)]),
            answer_code: Some(code("y", "")),
            ..new_question(-1, "New", 1.0)
        }],
        None,
    ));
    assert_eq!(
        added.questions[3].answer_images,
        [image("assets/d.png", "D", 60)]
    );
    assert_eq!(added.questions[3].answer_code, Some(code("y", "")));
}

// ---- outcomes, points and question types -----------------------------------

#[test]
fn outcomes_survive_a_round_trip() {
    let document = outcomes_doc(
        "- (4 points) Explain.\n  - **Correct**\n    - x\n  - **Outcome** CLO1\n  - **Outcome** CLO2\n",
    );
    let rendered = render_qa_markdown(&document);
    assert!(rendered.contains("**Outcome** CLO1"));
    assert_eq!(parse(&rendered).questions[0].outcomes, ["CLO1", "CLO2"]);
}

#[test]
fn outcomes_rendering_is_stable_across_round_trips() {
    let document = outcomes_doc(
        "- (4 points) Explain.\n  - **Correct**\n    - x\n  - **Outcomes** CLO1, CLO2\n",
    );
    let once = render_qa_markdown(&document);
    assert_eq!(render_qa_markdown(&parse(&once)), once);
}

#[test]
fn a_file_without_outcomes_emits_no_outcome_line() {
    let document = outcomes_doc("- (4 points) Explain.\n  - **Correct**\n    - x\n");
    assert!(!render_qa_markdown(&document).contains("Outcome"));
}

#[test]
fn subquestion_outcomes_round_trip() {
    let document = outcomes_doc(SUBQ);
    let reparsed = parse(&render_qa_markdown(&document));
    assert_eq!(reparsed.questions[0].outcomes, ["CLO2"]);
    assert_eq!(reparsed.questions[0].subquestions[1].outcomes, ["CLO4"]);
}

#[test]
fn half_points_survive_a_round_trip() {
    let rendered = render_qa_markdown(&parse(&points_key("2.5")));
    assert!(rendered.contains("(2.5 points) What is 1 + 1?"));
    assert!(rendered.contains("(1.5 points) First part"));
    assert_eq!(parse(&rendered).questions[0].points, pts(2.5));
}

#[test]
fn whole_points_render_as_before() {
    let rendered = render_qa_markdown(&parse(&points_key("10")));
    assert!(rendered.contains("(10 points) What is 1 + 1?"));
}

#[test]
fn true_false_round_trips_idempotently() {
    let document = parse("- (2 points) The sky is blue.\n  - **Correct**\n    - True\n");
    let rendered = render_qa_markdown(&document);
    assert_eq!(render_qa_markdown(&parse(&rendered)), rendered);
    assert_eq!(parse(&rendered), document);
}

// ---- editing parts ---------------------------------------------------------

const PART_KEY: &str = "- (4 points) Solve x + 1 = 2.
  - **Answer**
    - 1
  - **Space**
    - 6 lines

- (2 points) Name a prime.
  - **New page**
  - (1 points) An even one.
  - (1 points) An odd one.
";

fn part(line: i64, parent: i64, prompt: &str, points: f64) -> QuestionEdit {
    QuestionEdit {
        points: pts(points),
        ..new_part(line, parent, prompt)
    }
}

fn split(question: &QaQuestion) -> Vec<QuestionEdit> {
    let line = question.source_line.0.unwrap() as i64;
    vec![
        QuestionEdit {
            source_line: line,
            prompt: question.prompt.clone(),
            points: pts(5.0),
            choices: Some(vec![]),
            correct_choice_labels: Some(vec![]),
            space: Some(SpaceEdit::Auto),
            ..QuestionEdit::default()
        },
        QuestionEdit {
            answers: vec!["1".into()],
            space: Some(SpaceEdit::Space(Space::Lines(6))),
            from_parent: true,
            ..part(-1, line, "", 4.0)
        },
        part(-2, line, "", 1.0),
    ]
}

#[test]
fn splitting_a_question_moves_its_answer_and_space_to_part_a() {
    let solve = &parse(PART_KEY).questions[0];
    let document = parse(&edit_ok(PART_KEY, &split(solve), None));
    let question = &document.questions[0];
    assert_eq!(question.prompt, "Solve x + 1 = 2.");
    assert_eq!(question.points, pts(5.0));
    assert!(question.answers.is_empty());
    assert_eq!(question.space, None);
    let [a, b] = &question.subquestions[..] else {
        panic!("two parts")
    };
    assert_eq!(
        (a.id.as_str(), a.points, a.space),
        ("q1a", pts(4.0), lines(6))
    );
    assert_eq!(a.answers, ["1"]);
    assert_eq!(
        (b.id.as_str(), b.prompt.as_str(), b.points),
        ("q1b", "", pts(1.0))
    );
    assert!(b.answers.is_empty());
}

#[test]
fn a_new_part_goes_after_the_saved_parts() {
    let prime = &parse(PART_KEY).questions[1];
    let out = edit_ok(
        PART_KEY,
        &[part(
            -1,
            prime.source_line.0.unwrap() as i64,
            "A square one.",
            1.0,
        )],
        None,
    );
    let document = parse(&out);
    let question = &document.questions[1];
    let prompts: Vec<&str> = question
        .subquestions
        .iter()
        .map(|p| p.prompt.as_str())
        .collect();
    assert_eq!(prompts, ["An even one.", "An odd one.", "A square one."]);
    assert!(question.new_page);
    assert!(out.ends_with("  - (1 point) A square one.\n"), "{out:?}");
}

#[test]
fn a_new_question_can_have_new_parts_and_they_reorder() {
    let edits = [
        new_question(-1, "Group", 2.0),
        part(-2, -1, "First", 1.0),
        part(-3, -1, "Second", 1.0),
    ];
    let meta = DocumentEdit {
        question_orders: Some(vec![QuestionOrder {
            version: String::new(),
            parent_source_line: Some(-1),
            source_lines: vec![-3, -2],
        }]),
        ..DocumentEdit::default()
    };
    let document = parse(&edit_ok(PART_KEY, &edits, Some(&meta)));
    let prompts: Vec<&str> = document.questions[2]
        .subquestions
        .iter()
        .map(|p| p.prompt.as_str())
        .collect();
    assert_eq!(prompts, ["Second", "First"]);
}

#[test]
fn new_and_saved_parts_reorder_together() {
    let prime = &parse(PART_KEY).questions[1];
    let [even, odd] = &prime.subquestions[..] else {
        panic!("two parts")
    };
    let line = prime.source_line.0.unwrap() as i64;
    let meta = DocumentEdit {
        question_orders: Some(vec![QuestionOrder {
            version: String::new(),
            parent_source_line: Some(line),
            source_lines: vec![
                -1,
                odd.source_line.0.unwrap() as i64,
                even.source_line.0.unwrap() as i64,
            ],
        }]),
        ..DocumentEdit::default()
    };
    let document = parse(&edit_ok(
        PART_KEY,
        &[part(-1, line, "A square one.", 1.0)],
        Some(&meta),
    ));
    let prompts: Vec<&str> = document.questions[1]
        .subquestions
        .iter()
        .map(|p| p.prompt.as_str())
        .collect();
    assert_eq!(prompts, ["A square one.", "An odd one.", "An even one."]);
}

#[test]
fn a_part_of_a_deleted_question_goes_with_it() {
    let edits = [
        QuestionEdit {
            remove: true,
            ..new_question(-1, "Group", 2.0)
        },
        part(-2, -1, "First", 1.0),
    ];
    assert_eq!(parse(&edit_ok(PART_KEY, &edits, None)).questions.len(), 2);
}

#[test]
fn parts_cannot_have_parts() {
    let even = &parse(PART_KEY).questions[1].subquestions[0];
    let message = edit_err(
        PART_KEY,
        &[part(-1, even.source_line.0.unwrap() as i64, "Nested", 1.0)],
        None,
    );
    assert_eq!(
        message,
        "A new part must go under a question, not under a part."
    );
}

// ---- header details --------------------------------------------------------

const HEADER_QA: &str = "---
title: Quiz 3
date: March 3
time_limit: 20 minutes
---

- (5 points) First?
";

#[test]
fn date_and_time_limit_render_and_round_trip() {
    let document = parse(HEADER_QA);
    let again = parse(&render_qa_markdown(&document));
    assert_eq!(again.date.as_deref(), Some("March 3"));
    assert_eq!(again.time_limit.as_deref(), Some("20 minutes"));
}

#[test]
fn visual_edits_change_header_fields_and_leave_them_when_not_sent() {
    let changed = edit_ok(
        HEADER_QA,
        &[],
        Some(&DocumentEdit {
            title: "Quiz 3".into(),
            date: Some("March 4".into()),
            time_limit: Some(String::new()),
            ..DocumentEdit::default()
        }),
    );
    let document = parse(&changed);
    assert_eq!(document.date.as_deref(), Some("March 4"));
    assert_eq!(document.time_limit, None);
    let kept = parse(&edit_ok(
        HEADER_QA,
        &[],
        Some(&DocumentEdit {
            title: "Quiz 4".into(),
            ..DocumentEdit::default()
        }),
    ));
    assert_eq!(kept.title.as_deref(), Some("Quiz 4"));
    assert_eq!(kept.date.as_deref(), Some("March 3"));
    assert_eq!(kept.time_limit.as_deref(), Some("20 minutes"));
}

#[test]
fn header_fields_are_added_when_the_file_has_none() {
    let out = edit_ok(
        "- (1 points) Q\n",
        &[],
        Some(&DocumentEdit {
            title: "New".into(),
            instructions: "a\nb".into(),
            ..DocumentEdit::default()
        }),
    );
    assert_eq!(
        out,
        "---\ntitle: New\ninstructions: |\n  a\n  b\n---\n\n- (1 points) Q\n"
    );
    let again = edit_ok(
        &out,
        &[],
        Some(&DocumentEdit {
            title: "New".into(),
            instructions: String::new(),
            ..DocumentEdit::default()
        }),
    );
    assert_eq!(again, "---\ntitle: New\n---\n\n- (1 points) Q\n");
}

// ---- blank names -----------------------------------------------------------

const BLANK_SOURCE: &str = "---\ntitle: T\n---\n\n- (10 points) Q\n";

fn blank_edit(changes: impl FnOnce(&mut QuestionEdit)) -> String {
    let question = &parse(BLANK_SOURCE).questions[0];
    let mut edit = QuestionEdit {
        answers: vec![],
        ..same(question)
    };
    changes(&mut edit);
    edit_ok(BLANK_SOURCE, &[edit], None)
}

fn choice(label: &str, text: &str) -> QaChoice {
    QaChoice {
        label: label.into(),
        text: text.into(),
    }
}

#[test]
fn blank_choices_are_saved_as_choice_letter() {
    let saved = blank_edit(|edit| {
        edit.choices = Some(vec![
            choice("A", ""),
            choice("B", "  "),
            choice("C", "Seven"),
        ]);
        edit.correct_choice_labels = Some(vec!["A".into()]);
    });
    let choices = parse(&saved).questions[0].choices.clone();
    assert_eq!(
        choices,
        [
            choice("A", "Choice A"),
            choice("B", "Choice B"),
            choice("C", "Seven")
        ]
    );
}

#[test]
fn blank_criteria_are_kept_as_criterion_number() {
    let item = |label: &str, delta: Option<f64>, subitems: Vec<QaRubricItem>| QaRubricItem {
        label: label.into(),
        points_delta: delta,
        subitems,
        ..QaRubricItem::default()
    };
    let saved = blank_edit(|edit| {
        edit.rubric = vec![
            item("Correct", Some(0.0), vec![]),
            item(
                "Partially Correct",
                None,
                vec![
                    item("", Some(-2.0), vec![]),
                    item("Units", Some(-1.0), vec![]),
                    item("", Some(-3.0), vec![]),
                ],
            ),
            item("Incorrect", Some(-10.0), vec![]),
        ];
    });
    let partial = &parse(&saved).questions[0].rubric[1];
    assert_eq!(
        labels_deltas(&partial.subitems),
        [
            ("Criterion 1", Some(-2.0)),
            ("Units", Some(-1.0)),
            ("Criterion 3", Some(-3.0))
        ]
    );
}

// ---- editing: more behaviour of edit_qa_markdown ---------------------------

const EDIT_KEY: &str = "---
title: Quiz
---

- (4 points) First
  - **Answer**
    - one
  - **Rubric**
    - Correct (+0)
    - Partially Correct (-2)
    - Incorrect (-4)

- (3 points) Second
  - **Answer**
    - two
";

#[test]
fn an_edit_that_changes_nothing_keeps_the_file() {
    let document = parse(EDIT_KEY);
    let edits: Vec<_> = document.questions.iter().map(same).collect();
    assert_eq!(edit_ok(EDIT_KEY, &edits, None), EDIT_KEY);
    assert_eq!(edit_ok(EDIT_KEY, &[], None), EDIT_KEY);
}

#[test]
fn an_edit_changes_prompt_points_and_answers() {
    let document = parse(EDIT_KEY);
    let second = &document.questions[1];
    let out = edit_ok(
        EDIT_KEY,
        &[QuestionEdit {
            prompt: "Second, changed".into(),
            points: pts(2.5),
            answers: vec!["deux".into(), "2".into()],
            ..same(second)
        }],
        None,
    );
    assert_eq!(
        out,
        EDIT_KEY.replace(
            "- (3 points) Second\n  - **Answer**\n    - two\n",
            "- (2.5 points) Second, changed\n  - **Answer**\n    - deux\n    - 2\n"
        )
    );
    // Points of 1 are written as `points` here: an edit never rewrites a
    // prompt line to `point`.
    let first = &document.questions[0];
    let out = edit_ok(
        EDIT_KEY,
        &[QuestionEdit {
            points: pts(1.0),
            ..same(first)
        }],
        None,
    );
    assert!(out.contains("- (1 points) First\n"));
}

#[test]
fn an_edit_removes_a_question_and_its_answer_section() {
    let document = parse(EDIT_KEY);
    let out = edit_ok(
        EDIT_KEY,
        &[QuestionEdit {
            remove: true,
            ..same(&document.questions[0])
        }],
        None,
    );
    assert_eq!(
        out,
        "---\ntitle: Quiz\n---\n\n\n- (3 points) Second\n  - **Answer**\n    - two\n"
    );
    let cleared = edit_ok(
        EDIT_KEY,
        &[QuestionEdit {
            answers: vec![],
            rubric: vec![],
            ..same(&document.questions[1])
        }],
        None,
    );
    assert!(cleared.ends_with("- (3 points) Second\n"), "{cleared:?}");
}

#[test]
fn an_edit_changes_the_rubric_in_place() {
    let document = parse(EDIT_KEY);
    let mut rubric = document.questions[0].rubric.clone();
    rubric[1].points_delta = Some(-1.0);
    let out = edit_ok(
        EDIT_KEY,
        &[QuestionEdit {
            rubric,
            ..same(&document.questions[0])
        }],
        None,
    );
    assert_eq!(
        out,
        EDIT_KEY.replace("Partially Correct (-2)", "Partially Correct (-1)")
    );
}

#[test]
fn new_questions_are_added_at_the_end() {
    let out = edit_ok(
        EDIT_KEY,
        &[QuestionEdit {
            answers: vec!["x".into()],
            ..new_question(-1, "Third", 1.0)
        }],
        None,
    );
    assert_eq!(
        out,
        format!("{EDIT_KEY}- (1 point) Third\n  - **Correct**\n    - x\n\n")
            .replace("    - two\n\n- (1", "    - two\n- (1")
    );
    assert_eq!(parse(&out).questions.len(), 3);
}

#[test]
fn edits_keep_crlf_line_endings() {
    let source = EDIT_KEY.replace('\n', "\r\n");
    let document = parse(&source);
    let out = edit_ok(
        &source,
        &[QuestionEdit {
            answers: vec!["deux".into()],
            ..same(&document.questions[1])
        }],
        None,
    );
    assert_eq!(out, source.replace("two", "deux"));
}

#[test]
fn edit_errors() {
    let document = parse(EDIT_KEY);
    let first = same(&document.questions[0]);
    assert_eq!(
        edit_err(EDIT_KEY, &[first.clone(), first.clone()], None),
        "Each edit must identify a different question in the source."
    );
    assert_eq!(
        edit_err(EDIT_KEY, &[new_question(99, "x", 1.0)], None),
        "Each edit must identify a different question in the source."
    );
    assert_eq!(
        edit_err(
            EDIT_KEY,
            &[QuestionEdit {
                version: Some("Z".into()),
                ..new_question(-1, "x", 1.0)
            }],
            None
        ),
        "Choose an existing version for the new question."
    );
    assert!(matches!(
        edit_qa_markdown("- (1 points) Q\n  - **Space**\n    - lots\n", &[], None),
        Err(QaEditError::Parse(_))
    ));
}

const VERSIONED: &str = "---
title: V
---

## Version A

- (1 points) Qa
  - **Answer**
    - a

## Version B

- (1 points) Qb
  - **Answer**
    - b
";

fn version(key: &str, original: Option<&str>, label: &str) -> VersionEdit {
    VersionEdit {
        key: key.into(),
        original_label: original.map(str::to_string),
        label: label.into(),
    }
}

fn meta_versions(versions: Vec<VersionEdit>) -> DocumentEdit {
    DocumentEdit {
        title: "V".into(),
        versions: Some(versions),
        ..DocumentEdit::default()
    }
}

#[test]
fn versions_can_be_renamed_removed_and_added() {
    let rename = edit_ok(
        VERSIONED,
        &[],
        Some(&meta_versions(vec![
            version("a", Some("A"), "First"),
            version("b", Some("B"), "B"),
        ])),
    );
    assert_eq!(
        rename,
        VERSIONED.replace("## Version A", "## Version First")
    );

    let removed = edit_ok(
        VERSIONED,
        &[],
        Some(&meta_versions(vec![version("a", Some("A"), "A")])),
    );
    assert_eq!(
        removed,
        "---\ntitle: V\n---\n\n## Version A\n\n- (1 points) Qa\n  - **Answer**\n    - a\n\n"
    );

    let added = edit_ok(
        VERSIONED,
        &[QuestionEdit {
            version: Some("c".into()),
            ..new_question(-1, "Qc", 2.0)
        }],
        Some(&meta_versions(vec![
            version("a", Some("A"), "A"),
            version("b", Some("B"), "B"),
            version("c", None, "C"),
        ])),
    );
    let document = parse(&added);
    assert_eq!(document.versions, ["A", "B", "C"]);
    assert_eq!(document.version_questions.get("C").unwrap()[0].prompt, "Qc");
}

#[test]
fn version_edit_errors() {
    let run = |versions: Vec<VersionEdit>| edit_err(VERSIONED, &[], Some(&meta_versions(versions)));
    assert_eq!(
        run(vec![]),
        "Keep at least one version, with a unique key for each version."
    );
    assert_eq!(
        run(vec![
            version("a", Some("A"), "A"),
            version("a", Some("B"), "B")
        ]),
        "Keep at least one version, with a unique key for each version."
    );
    assert_eq!(
        run(vec![
            version("a", Some("A"), "X"),
            version("b", Some("B"), "X")
        ]),
        "Give each version a different, nonempty name."
    );
    assert_eq!(
        run(vec![
            version("a", Some("A"), "A"),
            version("b", Some("Z"), "B")
        ]),
        "A version must refer to a different existing version or be new."
    );
}

#[test]
fn questions_reorder_within_a_version() {
    let source = "- (1 points) One\n  - **Answer**\n    - 1\n\n- (1 points) Two\n- (1 points) Three\n  - **Answer**\n    - 3\n";
    let document = parse(source);
    let lines: Vec<i64> = document
        .questions
        .iter()
        .map(|q| q.source_line.0.unwrap() as i64)
        .collect();
    let meta = DocumentEdit {
        question_orders: Some(vec![QuestionOrder {
            version: String::new(),
            parent_source_line: None,
            source_lines: vec![lines[2], lines[0], lines[1]],
        }]),
        ..DocumentEdit::default()
    };
    let out = edit_ok(source, &[], Some(&meta));
    let reordered = parse(&out);
    let prompts: Vec<&str> = reordered
        .questions
        .iter()
        .map(|q| q.prompt.as_str())
        .collect();
    assert_eq!(prompts, ["Three", "One", "Two"]);
    assert_eq!(reordered.questions[0].answers, ["3"]);

    let bad = DocumentEdit {
        question_orders: Some(vec![QuestionOrder {
            version: String::new(),
            parent_source_line: None,
            source_lines: vec![42],
        }]),
        ..DocumentEdit::default()
    };
    assert_eq!(
        edit_err(source, &[], Some(&bad)),
        "Reorder questions only within their version or parent question."
    );
}

// ---- the sample answer keys ------------------------------------------------

#[test]
fn sample_answer_keys_round_trip() {
    let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
    let mut files = Vec::new();
    markdown_files(&samples, &mut files);
    assert!(!files.is_empty());
    for file in files {
        let content = std::fs::read_to_string(&file).unwrap();
        let document = parse(&content);
        let rendered = render_qa_markdown(&document);
        assert_eq!(parse(&rendered), document, "{}", file.display());
        assert_eq!(
            render_qa_markdown(&parse(&rendered)),
            rendered,
            "{} is not stable",
            file.display()
        );
        // Editing with no changes leaves the file alone.
        assert_eq!(
            edit_qa_markdown(&content, &[], None).unwrap(),
            content,
            "{}",
            file.display()
        );
    }
}

#[test]
fn groups_survive_being_written_again() {
    let document = parse(&super::tests::grouped_key());
    let written = render_qa_markdown(&document);
    assert!(
        written.contains("- **Group** Logic (pick one)\n"),
        "{written}"
    );
    assert_eq!(parse(&written), document);
    assert_eq!(render_qa_markdown(&parse(&written)), written);

    // Rebuilt from the options graders see, as when a suggestion is accepted.
    let options = flatten_rubric_options(&document.questions[0].rubric);
    let mut changed = document.clone();
    replace_qa_rubric_options(&mut changed, "q1", &options, None).unwrap();
    assert_eq!(
        changed.questions[0].rubric[1].subitems.len(),
        document.questions[0].rubric[1].subitems.len()
    );
    assert_eq!(
        flatten_rubric_options(&changed.questions[0].rubric),
        options
    );
}

#[test]
fn what_prints_around_the_questions_is_set_and_taken_away_again() {
    let source = "---\ntitle: T\ninstructions: Read.\ndate: March 3\n---\n\n- (1 point) One?\n";
    let meta = |json: serde_json::Value| -> DocumentEdit {
        let mut edit = serde_json::json!({ "title": "T", "instructions": "Read." });
        edit.as_object_mut()
            .unwrap()
            .extend(json.as_object().unwrap().clone());
        serde_json::from_value(edit).unwrap()
    };
    let set = edit_ok(
        source,
        &[],
        Some(&meta(serde_json::json!({
            "show_date": false,
            "show_time_limit": true,
            "heading": "Lincoln High School\n\n--- Science: 1 ---",
            "heading_image": { "src": "assets/logo.png", "alt": "Logo", "width": 30 },
            "instructions_image": { "src": "assets/a.png", "width": 40, "place": "left" },
            "blank_pages": 2,
            "formula_sheet": "assets/f.pdf",
        }))),
    );
    let document = parse(&set);
    assert!(!document.show_date && document.show_time_limit);
    assert_eq!(
        document.heading.as_deref().map(str::trim),
        Some("Lincoln High School\n\n--- Science: 1 ---")
    );
    assert_eq!(document.heading_image.as_ref().unwrap().width, 30);
    let placed = document.instructions_image.as_ref().unwrap();
    assert_eq!(placed.place, Place::Left);
    assert_eq!(document.blank_pages, 2);
    assert_eq!(document.formula_sheet.as_deref(), Some("assets/f.pdf"));

    // An editor that does not know them leaves them alone.
    assert_eq!(edit_ok(&set, &[], Some(&meta(serde_json::json!({})))), set);
    assert_eq!(parse(&render_qa_markdown(&document)), document);

    let cleared = edit_ok(
        &set,
        &[],
        Some(&meta(serde_json::json!({
            "show_date": true,
            "heading": "",
            "heading_image": { "src": "" },
            "instructions_image": { "src": "" },
            "blank_pages": 0,
            "formula_sheet": "",
        }))),
    );
    assert_eq!(parse(&cleared), parse(source));
    assert_eq!(cleared, source);
}

#[test]
fn an_edit_sets_keeps_and_removes_the_subtitle_and_footer() {
    let source = "---\ntitle: Quiz\n---\n\n- (1 point) a\n";
    let meta = |subtitle: Option<&str>, numbers, footer: Option<&str>| DocumentEdit {
        title: "Quiz".into(),
        subtitle: subtitle.map(str::to_string),
        page_numbers: numbers,
        footer: footer.map(str::to_string),
        ..DocumentEdit::default()
    };
    let added = edit_ok(
        source,
        &[],
        Some(&meta(
            Some("Unit 3\r\nPart A"),
            Some(PageNumbers::Page),
            Some("Room\n4"),
        )),
    );
    let document = parse(&added);
    assert_eq!(document.subtitle.as_deref(), Some("Unit 3\nPart A"));
    assert_eq!(document.page_numbers, PageNumbers::Page);
    assert_eq!(document.footer.as_deref(), Some("Room 4"));
    // Left out, they stay; empty or the default, they go.
    assert_eq!(edit_ok(&added, &[], Some(&meta(None, None, None))), added);
    let removed = edit_ok(
        &added,
        &[],
        Some(&meta(Some(""), Some(PageNumbers::Number), Some(" "))),
    );
    assert_eq!(removed, source);
}

// ---- choices without an answer, and select all -----------------------------

#[test]
fn open_choices_survive_being_written_again() {
    let document = parse(OPEN_CHOICES);
    let written = render_qa_markdown(&document);
    assert_eq!(parse(&written), document);
    assert_eq!(render_qa_markdown(&parse(&written)), written);
    assert_eq!(written.matches("- select all").count(), 2);
    assert!(!written.contains("Correct"), "{written}");
}

#[test]
fn an_edit_sets_and_takes_away_the_correct_choice_and_select_all() {
    let document = parse(OPEN_CHOICES);
    // Other fields change; the choices and the mark stay as they are.
    let renamed = QuestionEdit {
        prompt: "Pick all primes".into(),
        ..same(&document.questions[1])
    };
    let text = edit_ok(OPEN_CHOICES, &[renamed], None);
    assert_eq!(
        text,
        OPEN_CHOICES.replace("Pick every prime", "Pick all primes")
    );

    let chosen = QuestionEdit {
        correct_choice_labels: Some(vec!["A".into(), "C".into()]),
        ..same(&document.questions[1])
    };
    let text = edit_ok(OPEN_CHOICES, &[chosen], None);
    let question = &parse(&text).questions[1];
    assert!(question.select_all);
    assert_eq!(question.correct_choice_labels, ["A", "C"]);

    // Taken away again, the key is as it was.
    let cleared = QuestionEdit {
        correct_choice_labels: Some(vec![]),
        ..same(question)
    };
    assert_eq!(edit_ok(&text, &[cleared], None), OPEN_CHOICES);

    // One and the other kind, on a question and on a part.
    let one = QuestionEdit {
        select_all: Some(false),
        ..same(&document.questions[1])
    };
    let all = QuestionEdit {
        select_all: Some(true),
        ..same_part(&document.questions[2].subquestions[0])
    };
    let text = edit_ok(OPEN_CHOICES, &[one, all], None);
    let after = parse(&text);
    assert!(!after.questions[1].select_all && after.questions[2].subquestions[0].select_all);
    assert_eq!(after.questions[1].choices, document.questions[1].choices);
}

#[test]
fn select_all_follows_changed_choices_and_goes_with_them() {
    let document = parse(OPEN_CHOICES);
    let more = QuestionEdit {
        choices: Some(vec![choice("A", "2"), choice("B", "9")]),
        ..same(&document.questions[1])
    };
    assert!(parse(&edit_ok(OPEN_CHOICES, &[more], None)).questions[1].select_all);
    let written = QuestionEdit {
        choices: Some(vec![]),
        answers: vec!["2 and 5".into()],
        ..same(&document.questions[1])
    };
    let question = parse(&edit_ok(OPEN_CHOICES, &[written], None)).questions[1].clone();
    assert!(!question.select_all && question.choices.is_empty());
    assert_eq!(question.answers, ["2 and 5"]);
    // New questions and parts take the mark too, but only with choices.
    let new = QuestionEdit {
        choices: Some(vec![choice("A", ""), choice("B", "")]),
        select_all: Some(true),
        ..new_question(-1, "New", 1.0)
    };
    let without = QuestionEdit {
        select_all: Some(true),
        ..new_question(-2, "Plain", 1.0)
    };
    let part = QuestionEdit {
        choices: new.choices.clone(),
        select_all: Some(true),
        ..new_part(
            -3,
            document.questions[2].source_line.0.unwrap() as i64,
            "Part",
        )
    };
    let after = parse(&edit_ok(OPEN_CHOICES, &[new, without, part], None));
    assert!(after.questions[3].select_all && !after.questions[4].select_all);
    assert!(after.questions[2].subquestions[2].select_all);
}

/// "**Correct** True" alone implies the choices. Once the answer is a letter,
/// or none, the choices have to be in the file, or the question would become
/// a written one whose answer is "B".
#[test]
fn a_true_false_question_keeps_its_choices_when_its_answer_changes() {
    for source in [
        "- (2 points) The sky is blue.\n  - **Correct**\n    - True\n",
        "- (2 points) The sky is blue.\n  - **Type**\n    - True/False\n  - **Correct**\n    - True\n",
    ] {
        let before = parse(source).questions[0].clone();
        let after =
            |edit: QuestionEdit| parse(&edit_ok(source, &[edit], None)).questions[0].clone();
        let labelled = |labels: &[&str]| QuestionEdit {
            correct_choice_labels: Some(labels.iter().map(|l| (*l).to_string()).collect()),
            ..same(&before)
        };
        let other = after(labelled(&["B"]));
        assert_eq!(other.choices, before.choices);
        assert_eq!(other.correct_choice_label.as_deref(), Some("B"));
        let open = after(labelled(&[]));
        assert_eq!(open.choices, before.choices);
        assert!(QaItem::Question(&open).awaits_choice());
        let marked = after(QuestionEdit {
            select_all: Some(true),
            ..same(&before)
        });
        assert!(marked.select_all);
        assert_eq!(marked.correct_choice_labels, ["A"]);
        let reworded = after(QuestionEdit {
            choices: Some(vec![choice("A", "Yes, always"), choice("B", "False")]),
            ..same(&before)
        });
        assert_eq!(reworded.correct_choice_label.as_deref(), Some("A"));
        // An edit of something else leaves the short form alone.
        let same_text = edit_ok(source, &[same(&before)], None);
        assert_eq!(same_text, source);
    }
}

#[test]
fn an_edit_sets_keeps_and_removes_the_name_position_and_cover_page() {
    let source = "---\ntitle: Quiz\n---\n\n- (1 point) a\n";
    let meta = |position, cover| DocumentEdit {
        title: "Quiz".into(),
        name_position: position,
        cover_page: cover,
        ..DocumentEdit::default()
    };
    let added = edit_ok(
        source,
        &[],
        Some(&meta(Some(NamePosition::Left), Some(true))),
    );
    let document = parse(&added);
    assert_eq!(document.name_position, NamePosition::Left);
    assert!(document.cover_page);
    // Left out, they stay; the usual choices remove them.
    assert_eq!(edit_ok(&added, &[], Some(&meta(None, None))), added);
    let removed = edit_ok(
        &added,
        &[],
        Some(&meta(Some(NamePosition::Center), Some(false))),
    );
    assert!(!removed.contains("name_position") && !removed.contains("cover_page"));
}
