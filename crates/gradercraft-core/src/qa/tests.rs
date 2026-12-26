//! Tests for reading an answer key. Rendering and editing are in `edit_tests`.

use super::error::QaErrorLocation;
use super::question_types::QuestionType;
use super::scoring::{RubricOptionKind, RubricSelectionMode};
use super::*;

fn parse(content: &str) -> QaDocument {
    parse_qa_markdown(content).unwrap_or_else(|e| panic!("should parse: {e}\n{content}"))
}

fn fail(content: &str) -> QaParseError {
    parse_qa_markdown(content).expect_err("should not parse")
}

fn fails_with(content: &str, fragment: &str) -> QaParseError {
    let error = fail(content);
    assert!(
        error.message.contains(fragment),
        "expected {fragment:?} in {:?}",
        error.message
    );
    error
}

pub(super) fn flat(
    label: &str,
    delta: f64,
    kind: RubricOptionKind,
    mode: RubricSelectionMode,
) -> QaRubricFlatOption {
    QaRubricFlatOption {
        label: label.to_string(),
        points_delta: delta,
        kind,
        selection_mode: mode,
        default_comment: None,
        group: None,
        pick_one: false,
    }
}

fn labels_and_deltas(rubric: &[QaRubricItem]) -> Vec<(&str, Option<f64>)> {
    rubric
        .iter()
        .map(|i| (i.label.as_str(), i.points_delta))
        .collect()
}

// ---- reading a key ---------------------------------------------------------

#[test]
fn parse_indentation_single_version_with_subquestions_and_correct_answers() {
    let document = parse(
        "---
title: Quiz 1
instructions: Keep answers concise.
continued_page_header: Quiz 1 (continued)
questions_start_page: 2
---

- (5 points) What does OS stand for?
  - **Correct**
    - Operating System
    - operating system
  - **Expected**
    - Not used for template generation

- (10 points) Answer all parts.
  - (4 points) What is 2 in binary?
    - **Correct**
      - 10
      - 0b10
  - (6 points) What is 15 in hexadecimal?
    - **Correct**
      - 0xF
    - **Wrong**
      - 15
",
    );

    assert_eq!(document.title.as_deref(), Some("Quiz 1"));
    assert_eq!(
        document.instructions.as_deref(),
        Some("Keep answers concise.")
    );
    assert_eq!(
        document.continued_page_header.as_deref(),
        Some("Quiz 1 (continued)")
    );
    assert_eq!(document.questions_start_page, 2);
    assert!(document.versions.is_empty());
    assert!(document.version_questions.is_empty());
    assert_eq!(document.questions.len(), 2);

    let q1 = &document.questions[0];
    assert_eq!(q1.id, "q1");
    assert_eq!(q1.points.value(), 5.0);
    assert_eq!(q1.prompt, "What does OS stand for?");
    assert_eq!(q1.answers, ["Operating System", "operating system"]);
    assert!(q1.rubric.is_empty() && q1.subquestions.is_empty());

    let q2 = &document.questions[1];
    assert_eq!(
        (q2.id.as_str(), q2.points.value(), q2.prompt.as_str()),
        ("q2", 10.0, "Answer all parts.")
    );
    assert!(q2.answers.is_empty());
    let [q2a, q2b] = &q2.subquestions[..] else {
        panic!("two parts")
    };
    assert_eq!(q2a.id, "q2a");
    assert_eq!(q2a.label.as_deref(), Some("a"));
    assert_eq!(q2a.points.value(), 4.0);
    assert_eq!(q2a.prompt, "What is 2 in binary?");
    assert_eq!(q2a.answers, ["10", "0b10"]);
    assert_eq!(
        (q2b.id.as_str(), q2b.label.as_deref(), q2b.points.value()),
        ("q2b", Some("b"), 6.0)
    );
    assert_eq!(q2b.answers, ["0xF"]);
}

#[test]
fn parse_rubric_items_with_positive_negative_and_partial_credit_notes() {
    let document = parse(
        "
- (10 points) Solve for x.
  - **Correct**
    - x = 4
  - **Rubric**
    - Correct (+0)
    - Partially Correct (-4)
      - Correct setup but arithmetic mistake
      - Close to final answer
    - Incorrect: -10

- (8 points) Multi-part scoring
  - (8 points) Show your work
    - **Rubric**
      - Correct (+8)
      - Partially Correct (+5)
      - Incorrect (+0)
",
    );
    let q1 = &document.questions[0];
    assert_eq!(
        labels_and_deltas(&q1.rubric),
        [
            ("Correct", Some(0.0)),
            ("Partially Correct", Some(-4.0)),
            ("Incorrect", Some(-10.0))
        ]
    );
    assert_eq!(
        q1.rubric[1].notes,
        [
            "Correct setup but arithmetic mistake",
            "Close to final answer"
        ]
    );
    let q2a = &document.questions[1].subquestions[0];
    assert_eq!(
        labels_and_deltas(&q2a.rubric),
        [
            ("Correct", Some(8.0)),
            ("Partially Correct", Some(5.0)),
            ("Incorrect", Some(0.0))
        ]
    );
}

#[test]
fn flatten_rubric_options_uses_sidebar_labels() {
    use RubricOptionKind::*;
    use RubricSelectionMode::*;
    let document = parse(
        "
- (10 points) Convert.
  - **Rubric**
    - Correct (+0)
    - Partially Correct
      - Binary form attempted but value incorrect (-3)
      - Conversion process mostly incorrect (-7)
    - Incorrect (-10)
",
    );
    assert_eq!(
        flatten_rubric_options(&document.questions[0].rubric),
        [
            flat("Correct", 0.0, Correct, Exclusive),
            flat(
                "Partially Correct - Binary form attempted but value incorrect",
                -3.0,
                Partial,
                Checklist
            ),
            flat(
                "Partially Correct - Conversion process mostly incorrect",
                -7.0,
                Partial,
                Checklist
            ),
            flat("Incorrect", -10.0, Incorrect, Exclusive),
        ]
    );
}

#[test]
fn parse_indentation_multiple_versions() {
    let document = parse(
        "---
title: Midterm
questions_start_page: 1
---

## Version A

- (2 points) A question
  - **Correct**
    - A

## B

- (3 points) B question
  - **Correct**
    - B
",
    );
    assert_eq!(document.versions, ["A", "B"]);
    let keys: Vec<&String> = document.version_questions.keys().collect();
    assert_eq!(keys, ["A", "B"]);
    assert_eq!(
        document
            .questions
            .iter()
            .map(|q| q.prompt.as_str())
            .collect::<Vec<_>>(),
        ["A question"]
    );
    let a = questions_for_version(&document, Some("A")).unwrap();
    let b = questions_for_version(&document, Some("B")).unwrap();
    assert_eq!(
        (a[0].id.as_str(), a[0].points.value(), a[0].prompt.as_str()),
        ("q1", 2.0, "A question")
    );
    assert_eq!(
        (b[0].id.as_str(), b[0].points.value(), b[0].prompt.as_str()),
        ("q1", 3.0, "B question")
    );
    assert_eq!(
        questions_for_version(&document, Some("C")).unwrap_err().0,
        "version 'C' not found in QA file. Available versions: A, B"
    );
}

#[test]
fn parse_single_version_without_header_is_allowed() {
    let document = parse("\n- (1 points) Lone version question\n  - **Correct**\n    - yes\n");
    assert!(document.versions.is_empty() && document.version_questions.is_empty());
    assert_eq!(document.questions.len(), 1);
    assert_eq!(document.questions[0].prompt, "Lone version question");
}

#[test]
fn parse_rejects_content_before_first_version_header() {
    let error = fails_with(
        "\n- (1 points) Should fail\n\n## Version A\n- (1 points) question\n",
        "content found before the first version header",
    );
    assert_eq!(error.location, QaErrorLocation::default());
}

#[test]
fn parse_rejects_mixing_question_answers_and_subquestions() {
    let error = fails_with(
        "
- (5 points) Mixed structure
  - **Correct**
    - root answer
  - (2 points) part a
    - **Correct**
      - sub answer
",
        "mixes direct answers and subquestions",
    );
    assert_eq!(error.location.line, Some(2));
    assert_eq!(error.location.question_path, [0]);
}

#[test]
fn parse_rejects_nested_subquestions() {
    let error = fails_with(
        "
- (5 points) Parent
  - (2 points) Child
    - (1 points) Grandchild
",
        "nested subquestions are not supported",
    );
    assert_eq!(
        error.message,
        "nested subquestions are not supported (line 4)"
    );
    assert_eq!(error.location.line, Some(3));
    assert_eq!(error.location.question_path, [0, 0]);
}

#[test]
fn parse_weighted_partial_credit_items_can_accumulate_to_full_deduction() {
    let document = parse(
        "
- (4 points) Explain the process.
  - **Rubric**
    - Correct (+0)
    - Partially Correct
      - Major conceptual error (-3)
      - Minor notation issue (-1)
    - Incorrect (-4)
",
    );
    let rubric = &document.questions[0].rubric;
    assert_eq!(
        labels_and_deltas(rubric),
        [
            ("Correct", Some(0.0)),
            ("Partially Correct", None),
            ("Incorrect", Some(-4.0))
        ]
    );
    assert_eq!(
        labels_and_deltas(&rubric[1].subitems),
        [
            ("Major conceptual error", Some(-3.0)),
            ("Minor notation issue", Some(-1.0))
        ]
    );
}

#[test]
fn parse_accepts_checklist_criteria_that_do_not_add_up_to_points() {
    // Criteria may total less or more than the question is worth.
    for criteria in ["(-3)", "(-4)"] {
        let content = format!(
            "
- (5 points) Parent
  - **Rubric**
    - Correct (+0)
    - Partially Correct
      - Major conceptual error {criteria}
      - Minor notation issue (-1)
    - Incorrect (-5)
"
        );
        let rubric = parse(&content).questions.remove(0).rubric;
        let expected: f64 = criteria[1..criteria.len() - 1].parse().unwrap();
        let got: Vec<Option<f64>> = rubric[1].subitems.iter().map(|s| s.points_delta).collect();
        assert_eq!(got, [Some(expected), Some(-1.0)]);
    }
}

#[test]
fn parse_rejects_invalid_rubric_top_level_structure() {
    let error = fails_with(
        "
- (5 points) Parent
  - **Rubric**
    - Correct (+0)
    - Partial Credit (-2)
    - Incorrect (-5)
",
        "Top-level rubric categories",
    );
    assert_eq!(
        error.message,
        "invalid rubric category at line 5: 'Partial Credit (-2)'. \
         Top-level rubric categories must be Correct, Partially Correct, or Incorrect."
    );
}

#[test]
fn parse_multiple_choice_question() {
    let document = parse(
        "
- (5 points) Which data structure is FIFO?
  - **Choices**
    - A) Stack
    - B. Queue
    - C: Tree
    - D) Graph
  - **Correct**
    - b
  - **Rubric**
    - Correct (+0)
    - Partially Correct (-2)
    - Incorrect (-5)
",
    );
    let question = &document.questions[0];
    assert!(question.answers.is_empty());
    let choices: Vec<(&str, &str)> = question
        .choices
        .iter()
        .map(|c| (c.label.as_str(), c.text.as_str()))
        .collect();
    assert_eq!(
        choices,
        [
            ("A", "Stack"),
            ("B", "Queue"),
            ("C", "Tree"),
            ("D", "Graph")
        ]
    );
    assert_eq!(question.correct_choice_label.as_deref(), Some("B"));
}

#[test]
fn parse_multiple_choice_subquestion() {
    let document = parse(
        "
- (6 points) Answer all parts.
  - (3 points) Pick the even number.
    - **Choices**
      - A) 3
      - B) 4
      - C) 5
    - **Correct**
      - B
  - (3 points) Explain your choice.
    - **Correct**
      - 4 is divisible by 2
",
    );
    let sub = &document.questions[0].subquestions[0];
    let choices: Vec<(&str, &str)> = sub
        .choices
        .iter()
        .map(|c| (c.label.as_str(), c.text.as_str()))
        .collect();
    assert_eq!(choices, [("A", "3"), ("B", "4"), ("C", "5")]);
    assert_eq!(sub.correct_choice_label.as_deref(), Some("B"));
    assert_eq!(
        document.questions[0].subquestions[1].answers,
        ["4 is divisible by 2"]
    );
}

#[test]
fn parse_rejects_bad_multiple_choice() {
    let one_choice = "\n- (1 points) Bad multiple choice\n  - **Choices**\n    - A) only option\n  - **Correct**\n    - A\n";
    fails_with(one_choice, "at least two choices");
    let dup = "\n- (1 points) Bad multiple choice\n  - **Choices**\n    - A) one\n    - A) two\n  - **Correct**\n    - A\n";
    fails_with(dup, "unique labels");
    let gap = "\n- (1 points) Bad multiple choice\n  - **Choices**\n    - A) one\n    - C) two\n  - **Correct**\n    - A\n";
    fails_with(gap, "contiguous labels starting at A");
    let wrong = "\n- (1 points) Bad multiple choice\n  - **Choices**\n    - A) one\n    - B) two\n  - **Correct**\n    - C\n";
    let error = fails_with(wrong, "is not one of the defined choices");
    assert_eq!(
        error.message,
        "question 'q1' correct answer 'C' is not one of the defined choices"
    );
    let text = "\n- (1 points) Bad multiple choice\n  - **Choices**\n    - A) one\n    - B) two\n  - **Correct**\n    - B) two\n";
    fails_with(text, "must use only the option label");
}

#[test]
fn parse_multiple_correct_labels_is_select_all_that_apply() {
    let document = parse(
        "
- (2 points) Pick every prime
  - **Choices**
    - A) 2
    - B) 4
    - C) 5
  - **Correct**
    - C
    - A
",
    );
    let question = &document.questions[0];
    assert_eq!(question.correct_choice_label, None);
    assert_eq!(question.correct_choice_labels, ["A", "C"]);
    assert_eq!(
        qa_question_type(QaItem::Question(question)),
        QuestionType::MultipleAnswer
    );
}

#[test]
fn parse_rejects_mixing_multiple_choice_and_subquestions() {
    fails_with(
        "
- (5 points) Mixed structure
  - **Choices**
    - A) one
    - B) two
  - **Correct**
    - A
  - (2 points) part a
    - **Correct**
      - sub answer
",
        "mixes multiple-choice options and subquestions",
    );
}

#[test]
fn flatten_rubric_options_lists_bonus_after_incorrect() {
    let content = [
        "- (10 points) Question?",
        "  - **Correct**",
        "    - Yes",
        "  - **Rubric**",
        "    - Correct (+0)",
        "    - Partially Correct (-5)",
        "    - Bonus",
        "      - Elegant solution (+2)",
        "    - Incorrect (-10)",
    ]
    .join("\n");
    let document = parse(&content);
    let options = flatten_rubric_options(&document.questions[0].rubric);
    let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Correct",
            "Partially Correct",
            "Incorrect",
            "Bonus - Elegant solution"
        ]
    );
    assert_eq!(options[3].kind, RubricOptionKind::Bonus);
    assert_eq!(options[3].selection_mode, RubricSelectionMode::Checklist);
}

pub(super) fn rubric_with_comments() -> String {
    [
        "- (10 points) Explain recursion.",
        "  - **Rubric**",
        "    - Correct (+0)",
        "      - **Comment** Clear explanation of the base case.",
        "    - Partially Correct",
        "      - Missing base case (-4)",
        "        - **Comment** You did not mention the base case.",
        "      - Vague wording (-6)",
        "    - Bonus",
        "      - Elegant (+2)",
        "        - **Comment** Beautifully concise.",
        "    - Incorrect (-10)",
        "      - **Comment** This does not describe recursion.",
        "      - grader note: be lenient on wording",
    ]
    .join("\n")
}

#[test]
fn parse_rubric_default_comments_on_leaf_options() {
    let document = parse(&rubric_with_comments());
    let options = flatten_rubric_options(&document.questions[0].rubric);
    let comment = |label: &str| {
        options
            .iter()
            .find(|o| o.label == label)
            .unwrap_or_else(|| panic!("{label}"))
            .default_comment
            .clone()
    };
    assert_eq!(
        comment("Correct").as_deref(),
        Some("Clear explanation of the base case.")
    );
    assert_eq!(
        comment("Partially Correct - Missing base case").as_deref(),
        Some("You did not mention the base case.")
    );
    assert_eq!(comment("Partially Correct - Vague wording"), None);
    assert_eq!(
        comment("Bonus - Elegant").as_deref(),
        Some("Beautifully concise.")
    );
    assert_eq!(
        comment("Incorrect").as_deref(),
        Some("This does not describe recursion.")
    );
}

#[test]
fn rubric_comment_is_kept_apart_from_notes() {
    let document = parse(&rubric_with_comments());
    let incorrect = document.questions[0]
        .rubric
        .iter()
        .find(|i| i.label == "Incorrect")
        .unwrap();
    assert_eq!(
        incorrect.default_comment.as_deref(),
        Some("This does not describe recursion.")
    );
    assert_eq!(incorrect.notes, ["grader note: be lenient on wording"]);
}

#[test]
fn rubric_without_comments_is_unaffected() {
    let document = parse(
        "- (10 points) Question?\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct (-5)\n    - Incorrect (-10)",
    );
    let options = flatten_rubric_options(&document.questions[0].rubric);
    assert!(options.iter().all(|o| o.default_comment.is_none()));
}

#[test]
fn source_lines_distinguish_duplicate_prompts_and_survive_crlf() {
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
    let first = &document.version_questions.get("A").unwrap()[0];
    let second = &document.version_questions.get("B").unwrap()[0];
    assert_eq!(first.source_line.0, Some(10));
    let parts: Vec<Option<usize>> = first.subquestions.iter().map(|p| p.source_line.0).collect();
    assert_eq!(parts, [Some(11), Some(14)]);
    assert_eq!(second.source_line.0, Some(20));
    assert_eq!(
        document.instructions.as_deref(),
        Some("This frontmatter contains a bullet.\n- (2 points) Repeated prompt.")
    );
}

#[test]
fn source_line_does_not_take_part_in_equality() {
    let a = parse("- (1 points) Q\n  - **Correct**\n    - x\n");
    let b = parse("\n\n- (1 points) Q\n  - **Correct**\n    - x\n");
    assert_ne!(a.questions[0].source_line.0, b.questions[0].source_line.0);
    assert_eq!(a, b);
}

// ---- answer space ----------------------------------------------------------

pub(super) const HEAD: &str = "---\ntitle: Q\n---\n\n";

#[test]
fn space_and_new_page_are_read() {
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
    let questions = parse(&key).questions;
    let [graph, parts, last] = &questions[..] else {
        panic!("three questions")
    };
    assert_eq!(
        (graph.space, graph.new_page),
        (Some(Space::Lines(12)), true)
    );
    let part_spaces: Vec<Option<Space>> = parts.subquestions.iter().map(|p| p.space).collect();
    assert_eq!(part_spaces, [Some(Space::Lines(1)), None]);
    assert_eq!((parts.space, parts.new_page), (None, false));
    assert_eq!(last.space, Some(Space::RestOfPage));
}

#[test]
fn bad_space_is_refused_with_its_line() {
    let cases = [
        (
            "  - **Space**\n    - lots\n",
            "'12 lines' or 'rest of page'",
        ),
        ("  - **Space**\n    - 0 lines\n", "1 to 60 lines"),
        ("  - **Space**\n    - 61 lines\n", "1 to 60 lines"),
        ("  - **Space**\n", "needs one value"),
        (
            "  - **Space**\n    - 2 lines\n  - **Space**\n    - 3 lines\n",
            "only one",
        ),
        ("  - **New page**\n    - yes\n", "takes no values"),
    ];
    for (section, message) in cases {
        fails_with(&format!("{HEAD}- (1 points) X\n{section}"), message);
    }
    assert_eq!(
        fail(&format!(
            "{HEAD}- (1 points) X\n  - **Space**\n    - lots\n"
        ))
        .message,
        "write the answer space as '12 lines' or 'rest of page', not 'lots' (line 6)"
    );
}

#[test]
fn space_belongs_on_parts_and_not_on_choices() {
    fails_with(
        &format!("{HEAD}- (2 points) X\n  - **Space**\n    - 3 lines\n  - (2 points) a\n"),
        "put **Space** under each part",
    );
    fails_with(
        &format!(
            "{HEAD}- (1 points) X\n  - **Choices**\n    - A. one\n    - B. two\n  - **Correct**\n    - A\n  - **Space**\n    - 3 lines\n"
        ),
        "multiple choice",
    );
}

#[test]
fn parts_take_lines_but_not_the_page() {
    fails_with(
        &format!("{HEAD}- (2 points) X\n  - (2 points) a\n    - **Space**\n      - rest of page\n"),
        "must be a number of lines",
    );
    fails_with(
        &format!("{HEAD}- (2 points) X\n  - (2 points) a\n    - **New page**\n"),
        "cannot start a new page",
    );
}

// ---- code and images -------------------------------------------------------

pub(super) const MEDIA_KEY: &str = "---
title: Media
---

- (4 points) What does this print?
  - **Code**
    ```python
    def show(n):
        ## a comment, not a version
        - 1  # not a bullet

        return n
    ```
  - **Answer**
    - 4

- (6 points) Use the graph.
  - **Image**
    - ![Graph of f](assets/graph.png){width=35%}
    - ![Table](assets/table.jpg)
  - (3 points) Where is f largest?
  - (3 points) Explain.
    - **Image**
      - ![Detail](assets/detail.png){width=100%}
";

#[test]
fn code_is_kept_exactly_and_images_have_sizes() {
    let document = parse(MEDIA_KEY);
    let [first, second] = &document.questions[..] else {
        panic!("two questions")
    };
    assert_eq!(
        first.code,
        Some(QaCode {
            text: "def show(n):\n    ## a comment, not a version\n    - 1  # not a bullet\n\n    return n".into(),
            language: "python".into(),
        })
    );
    assert_eq!(first.answers, ["4"]);
    assert!(document.versions.is_empty());
    assert_eq!(
        second.images,
        [
            QaImage {
                src: "assets/graph.png".into(),
                alt: "Graph of f".into(),
                width: 35,
                draw: false,
            },
            QaImage {
                src: "assets/table.jpg".into(),
                alt: "Table".into(),
                width: 60,
                draw: false,
            },
        ]
    );
    let prompts: Vec<&str> = second
        .subquestions
        .iter()
        .map(|p| p.prompt.as_str())
        .collect();
    assert_eq!(prompts, ["Where is f largest?", "Explain."]);
    assert_eq!(
        second.subquestions[1].images,
        [QaImage {
            src: "assets/detail.png".into(),
            alt: "Detail".into(),
            width: 100,
            draw: false,
        }]
    );
}

#[test]
fn versions_still_split_around_code() {
    let document = parse(
        "## Version A

- (2 points) Q
  - **Code**
    ```
    ## Version B
    ```

## Version B

- (2 points) R
",
    );
    assert_eq!(document.versions, ["A", "B"]);
    let code = document.version_questions.get("A").unwrap()[0]
        .code
        .as_ref()
        .unwrap();
    assert_eq!(code.text, "## Version B");
}

#[test]
fn refuses_bad_code_and_images() {
    let cases = [
        ("  - **Code**\n    ```python\n    x = 1\n", "never closed"),
        ("  - **Code**\n    x = 1\n", "fenced block"),
        (
            "  - **Image**\n    - ![x](https://example.com/a.png)\n",
            "relative",
        ),
        ("  - **Image**\n    - ![x](../a.png)\n", "leave"),
        ("  - **Image**\n    - ![x](a.gif)\n", "PNG, JPEG or PDF"),
        (
            "  - **Image**\n    - ![x](a.png){width=5%}\n",
            "10% to 100%",
        ),
        ("  - **Image**\n    - a.png\n", "![description]"),
    ];
    for (section, message) in cases {
        fails_with(&format!("- (2 points) Q\n{section}"), message);
    }
    let unclosed = fail("- (2 points) Q\n  - **Code**\n    ```python\n    x = 1\n");
    assert_eq!(
        unclosed.message,
        "the code block that starts at line 3 is never closed with ```"
    );
    assert_eq!(unclosed.location.line, Some(3));
    // Raised while reading the bullets, before any question: no question path.
    assert!(unclosed.location.question_path.is_empty());
    let image = fail("- (2 points) Q\n  - **Image**\n    - ![x](a.gif)\n");
    assert_eq!(
        image.message,
        "image 'a.gif': Images must be PNG, JPEG or PDF files. (line 3)"
    );
    assert_eq!(image.location.line, Some(3));
}

#[test]
fn answer_media_is_read() {
    let document = parse(
        "- (2 points) Q\n  - **Answer image**\n    - ![x](a.png)\n  - **Answer code**\n    ```c\n    int x;\n    ```\n",
    );
    let q = &document.questions[0];
    assert_eq!(q.answer_images.len(), 1);
    assert_eq!(q.answer_code.as_ref().unwrap().language, "c");
    assert!(q.images.is_empty() && q.code.is_none());
}

// ---- points ----------------------------------------------------------------

pub(super) fn points_key(points: &str) -> String {
    format!(
        "---
title: Quiz
---

- ({points} points) What is 1 + 1?
  - **Correct**
    - 2
- (4 points) Parts
  - (1.5 points) First part
    - **Correct**
      - a
  - (2.5 points) Second part
    - **Correct**
      - b
"
    )
}

#[test]
fn half_points_are_read_not_cut() {
    let document = parse(&points_key("2.5"));
    let [first, parts] = &document.questions[..] else {
        panic!("two questions")
    };
    assert_eq!(first.points.value(), 2.5);
    let parts: Vec<f64> = parts
        .subquestions
        .iter()
        .map(|p| p.points.value())
        .collect();
    assert_eq!(parts, [1.5, 2.5]);
}

#[test]
fn whole_points_stay_integers_in_json() {
    let document = parse(&points_key("10"));
    assert_eq!(document.questions[0].points.value(), 10.0);
    let json = serde_json::to_value(&document.questions[0]).unwrap();
    assert_eq!(json["points"].to_string(), "10");
    let half = serde_json::to_value(&parse(&points_key("2.5")).questions[0]).unwrap();
    assert_eq!(half["points"].to_string(), "2.5");
}

#[test]
fn finer_points_are_refused_with_their_line() {
    let error = fail(&points_key("2.25"));
    assert_eq!(
        error.message,
        "line 5: points must be whole or half points (like 2 or 2.5), got 2.25"
    );
    assert_eq!(error.location.line, Some(5));
    assert_eq!(error.location.question_path, [0]);
}

#[test]
fn rubric_with_half_points_validates() {
    let key = "---
title: Quiz
---

- (2.5 points) Explain.
  - **Rubric**
    - Correct (+0)
    - Partially Correct (-1.25)
    - Incorrect (-2.5)
";
    assert_eq!(parse(key).questions[0].points.value(), 2.5);
}

// ---- rubric validation messages and locations ------------------------------

#[test]
fn rubric_errors_point_at_the_item() {
    let error = fail(
        "- (5 points) Q\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct (-2)\n    - Incorrect (-3)\n",
    );
    assert_eq!(
        error.message,
        "question 'q1' Incorrect rubric item must deduct -5 points"
    );
    assert_eq!(error.location.line, Some(5));
    assert_eq!(error.location.rubric_path, Some(vec![2]));
    assert_eq!(error.location.question_path, [0]);

    let error = fail(
        "- (5 points) Q\n  - (5 points) a\n    - **Rubric**\n      - Correct (+0)\n      - Partially Correct\n        - Half (+2)\n        - Other (-1)\n      - Incorrect (-5)\n",
    );
    assert_eq!(
        error.message,
        "subquestion 'q1a' rubric item 'Partially Correct' mixes awards (+) and deductions (-); use one scoring method"
    );
    assert_eq!(error.location.line, Some(5));
    assert_eq!(error.location.rubric_path, Some(vec![1]));
    assert_eq!(error.location.question_path, [0, 0]);

    let error = fail(
        "- (5 points) Q\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct (-9)\n    - Incorrect (-5)\n",
    );
    assert_eq!(
        error.message,
        "question 'q1' rubric item 'Partially Correct' must stay within -5 to +5 points"
    );
    assert_eq!(error.location.rubric_path, Some(vec![1]));

    let error = fail(
        "- (5 points) Q\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct (-3)\n      - A (-1)\n      - B (-1)\n    - Incorrect (-5)\n",
    );
    assert_eq!(
        error.message,
        "question 'q1' rubric item 'Partially Correct' has points -3 but subitems sum to -2"
    );
    assert_eq!(error.location.rubric_path, Some(vec![1]));
}

#[test]
fn rubric_structure_errors() {
    fails_with(
        "- (5 points) Q\n  - **Rubric**\n    - Correct (+0)\n    - Incorrect (-5)\n",
        "missing: Partially Correct",
    );
    fails_with(
        "- (5 points) Q\n  - **Rubric**\n    - Correct (+0)\n    - Correct (+0)\n    - Partially Correct (-1)\n    - Incorrect (-5)\n",
        "duplicates: Correct",
    );
    fails_with(
        "- (5 points) Q\n  - **Rubric**\n",
        "must contain at least one rubric option",
    );
    fails_with(
        "- (5 points) Q\n  - **Rubric**\n    - Correct\n    - Partially Correct (-1)\n    - Incorrect (-5)\n",
        "must include points or weighted subitems",
    );
    let positive = fail(
        "- (5 points) Q\n  - **Rubric**\n    - Correct (+4)\n    - Partially Correct (+2)\n    - Incorrect (+0)\n",
    );
    assert_eq!(
        positive.message,
        "question 'q1' Correct rubric item must award +5 points"
    );
}

// ---- question types --------------------------------------------------------

const TYPES_HEADER: &str = "---\ntitle: Types Exam\nquestions_start_page: 1\n---\n\n";

fn type_doc(body: &str) -> QaDocument {
    parse(&format!("{TYPES_HEADER}{body}"))
}

#[test]
fn numeric_answer_infers_numeric_type() {
    let doc = type_doc(
        "- (5 points) How many mL in a liter?\n  - **Correct**\n    - 1000 ±10 units:mL\n",
    );
    let question = &doc.questions[0];
    assert_eq!(
        qa_question_type(QaItem::Question(question)),
        QuestionType::Numeric
    );
    assert_eq!(question.answers, ["1000 ±10 units:mL"]);
    assert!(question.choices.is_empty());
    let plain = type_doc("- (5 points) 2+2?\n  - **Correct**\n    - 4\n");
    assert_eq!(
        qa_question_type(QaItem::Question(&plain.questions[0])),
        QuestionType::Numeric
    );
    let prose = type_doc(
        "- (5 points) Define recursion.\n  - **Correct**\n    - a function that calls itself\n",
    );
    assert_eq!(
        qa_question_type(QaItem::Question(&prose.questions[0])),
        QuestionType::FreeResponse
    );
}

#[test]
fn true_false_is_inferred_from_a_boolean_answer() {
    let doc = type_doc("- (2 points) The Earth is flat.\n  - **Correct**\n    - False\n");
    let question = &doc.questions[0];
    assert_eq!(
        qa_question_type(QaItem::Question(question)),
        QuestionType::MultipleChoice
    );
    let choices: Vec<(&str, &str)> = question
        .choices
        .iter()
        .map(|c| (c.label.as_str(), c.text.as_str()))
        .collect();
    assert_eq!(choices, [("A", "True"), ("B", "False")]);
    assert_eq!(question.correct_choice_label.as_deref(), Some("B"));
}

#[test]
fn true_false_explicit_type_marker() {
    let doc = type_doc(
        "- (2 points) Water boils at 100C at sea level.\n  - **Type**\n    - True/False\n  - **Correct**\n    - True\n",
    );
    let question = &doc.questions[0];
    assert_eq!(question.correct_choice_label.as_deref(), Some("A"));
    let texts: Vec<&str> = question.choices.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["True", "False"]);
    fails_with(
        &format!("{TYPES_HEADER}- (2 points) Q\n  - **Type**\n    - True/False\n"),
        "True/False questions need exactly one correct answer of True or False",
    );
}

#[test]
fn explicit_choices_are_not_treated_as_shortcut() {
    let doc = type_doc(
        "- (2 points) Pick one.\n  - **Choices**\n    - A) True\n    - B) False\n    - C) Maybe\n  - **Correct**\n    - C\n",
    );
    assert_eq!(doc.questions[0].choices.len(), 3);
}

#[test]
fn unknown_type_marker_rejected() {
    let error = fails_with(
        &format!(
            "{TYPES_HEADER}- (2 points) Q.\n  - **Type**\n    - essay\n  - **Correct**\n    - x\n"
        ),
        "unknown question type",
    );
    assert_eq!(
        error.message,
        "unknown question type 'essay'; use True/False, Numeric, Multiple Choice, Select All, or Free Response"
    );
}

#[test]
fn free_response_marker_opts_out_of_true_false() {
    let doc = type_doc(
        "- (2 points) Type the word true.\n  - **Type**\n    - Free Response\n  - **Correct**\n    - True\n",
    );
    let question = &doc.questions[0];
    assert_eq!(
        qa_question_type(QaItem::Question(question)),
        QuestionType::FreeResponse
    );
    assert!(question.choices.is_empty());
    assert_eq!(question.answers, ["True"]);
}

// ---- outcomes --------------------------------------------------------------

pub(super) fn outcomes_doc(body: &str) -> QaDocument {
    parse(&format!("---\ntitle: Quiz\n---\n\n{body}"))
}

#[test]
fn outcomes_forms() {
    let doc =
        outcomes_doc("- (4 points) Explain.\n  - **Correct**\n    - x\n  - **Outcome** CLO3\n");
    assert_eq!(doc.questions[0].outcomes, ["CLO3"]);
    let doc = outcomes_doc(
        "- (4 points) E.\n  - **Correct**\n    - x\n  - **Outcome** CLO3\n  - **Outcome** CLO1\n",
    );
    assert_eq!(doc.questions[0].outcomes, ["CLO3", "CLO1"]);
    let doc = outcomes_doc(
        "- (4 points) E.\n  - **Correct**\n    - x\n  - **Outcomes**\n    - CLO1\n    - CLO2\n",
    );
    assert_eq!(doc.questions[0].outcomes, ["CLO1", "CLO2"]);
    let doc = outcomes_doc(
        "- (4 points) E.\n  - **Correct**\n    - x\n  - **Outcome** CLO1, CLO2 , CLO3\n",
    );
    assert_eq!(doc.questions[0].outcomes, ["CLO1", "CLO2", "CLO3"]);
    let doc = outcomes_doc(
        "- (4 points) E.\n  - **Correct**\n    - x\n  - **Outcome** Applies Bayes' rule\n  - **Outcome** ABET-2\n",
    );
    assert_eq!(doc.questions[0].outcomes, ["Applies Bayes' rule", "ABET-2"]);
    let doc = outcomes_doc(
        "- (4 points) E.\n  - **Correct**\n    - x\n  - **Outcome** CLO1\n  - **Outcome** CLO1\n",
    );
    assert_eq!(doc.questions[0].outcomes, ["CLO1"]);
    let doc = outcomes_doc("- (4 points) Explain.\n  - **Correct**\n    - x\n");
    assert!(doc.questions[0].outcomes.is_empty());
}

pub(super) const SUBQ: &str = "- (6 points) Multi-part.
  - **Outcome** CLO2
  - (3 points) A.
    - **Correct**
      - a
  - (3 points) B.
    - **Correct**
      - b
    - **Outcome** CLO4
";

#[test]
fn subquestion_outcomes() {
    let doc = outcomes_doc(SUBQ);
    let question = &doc.questions[0];
    assert_eq!(question.subquestions[1].outcomes, ["CLO4"]);
    assert_eq!(question.outcomes_for("q1a"), ["CLO2"]);
    assert_eq!(question.outcomes_for("q1b"), ["CLO4"]);
    assert_eq!(question.outcomes_for("q9"), Vec::<String>::new());
    assert_eq!(question.graded_outcomes(), ["CLO2", "CLO4"]);
}

#[test]
fn outcomes_by_question_maps_graded_ids_only() {
    let doc = outcomes_doc(&format!(
        "{SUBQ}- (4 points) Plain.\n  - **Correct**\n    - z\n  - **Outcome** CLO1\n"
    ));
    let map = outcomes_by_question(&doc);
    assert_eq!(map.len(), 3);
    assert_eq!(map.get("q1a").unwrap(), &["CLO2"]);
    assert_eq!(map.get("q1b").unwrap(), &["CLO4"]);
    assert_eq!(map.get("q2").unwrap(), &["CLO1"]);
    let plain = outcomes_doc("- (4 points) Plain.\n  - **Correct**\n    - z\n");
    assert!(outcomes_by_question(&plain).is_empty());
}

#[test]
fn possible_points_by_question_covers_parts_and_wholes() {
    let doc = outcomes_doc(&format!(
        "{SUBQ}- (4 points) Plain.\n  - **Correct**\n    - z\n"
    ));
    let points = possible_points_by_question(&doc);
    let pairs: Vec<(&str, f64)> = points.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(pairs, [("q1a", 3.0), ("q1b", 3.0), ("q2", 4.0)]);
}

#[test]
fn versions_are_merged_for_outcomes() {
    let doc = outcomes_doc(
        "## Version A\n\n- (4 points) A-side.\n  - **Correct**\n    - a\n  - **Outcome** CLO1\n\n\
         ## Version B\n\n- (4 points) B-side.\n  - **Correct**\n    - b\n  - **Outcome** CLO2\n",
    );
    assert_eq!(
        outcomes_by_question(&doc).get("q1").unwrap(),
        &["CLO1", "CLO2"]
    );
}

// ---- other parser behaviour ------------------------------------------------

#[test]
fn version_errors_carry_the_version() {
    let error = fail(
        "## Version A\n\n- (1 points) ok\n\n## Version B\n\n- (1 points) bad\n  - **Choices**\n    - A) x\n  - **Correct**\n    - A\n",
    );
    assert_eq!(error.location.version, "B");
    assert_eq!(error.location.question_path, [0]);
    assert_eq!(error.location.line, Some(7));

    // A plain bullet error is not given a version.
    let error = fail("## Version A\n\nnot a bullet\n");
    assert_eq!(error.location.version, "");
    assert!(
        error
            .message
            .starts_with("expected list item ('- ...') at line 3")
    );

    fails_with(
        "## Version A\n- (1 points) a\n## Version A\n- (1 points) b\n",
        "duplicate version section: 'A'",
    );
}

#[test]
fn questions_start_page_must_be_one_or_two() {
    let error = fail("---\ntitle: Q\nquestions_start_page: 3\n---\n- (1 points) a\n");
    assert_eq!(
        error.message,
        "questions_start_page must be 1 or 2, got '3'"
    );
    assert_eq!(error.location.line, Some(3));
    assert_eq!(
        parse("---\nquestions_start_page: 2.0\n---\n- (1 points) a\n").questions_start_page,
        2
    );
    assert_eq!(parse("- (1 points) a\n").questions_start_page, 1);
}

#[test]
fn frontmatter_values() {
    let document = parse(
        "---\ntitle: Quiz\ninstructions: |\n  Line one\n    indented\n\n  Line three\ndate:\n  December   8,\n  2026\ntime_limit: 50 minutes\n---\n- (1 points) a\n",
    );
    assert_eq!(
        document.instructions.as_deref(),
        Some("Line one\n  indented\n\nLine three")
    );
    assert_eq!(document.date.as_deref(), Some("December 8, 2026"));
    assert_eq!(document.time_limit.as_deref(), Some("50 minutes"));
    assert_eq!(parse("- (1 points) a\n").title, None);
}

#[test]
fn bullet_structure_errors() {
    let error = fail("- (1 points) a\nstray\n");
    assert_eq!(
        error.message,
        "expected list item ('- ...') at line 2, got: 'stray'"
    );
    let error = fail("- (1 points) a\n  - (1 points) b\n    -   \n");
    assert_eq!(
        error.message,
        "nested subquestions are not supported (line 3)"
    );
    assert_eq!(parse("- (1 points)\n").questions[0].prompt, "");
    fails_with("- \n", "question at line 1 is missing prompt text");
    fails_with(
        "- (1 points) a\n  - **Choices**\n    - nope\n",
        "invalid choice at line 3: 'nope'",
    );
}

#[test]
fn continuation_lines_join_and_are_noted() {
    let content = "---\ntitle: Q\nbogus: 1\n---\n- (2 points) First line\n  second line\n  - **Expected**\n    - x\n  - **Correct**\n    - a\n      continued\n";
    let document = parse(content);
    assert_eq!(document.questions[0].prompt, "First line\nsecond line");
    assert_eq!(document.questions[0].answers, ["a\ncontinued"]);
    let notes = qa_line_notes(content).unwrap();
    let got: Vec<(usize, QaLineNoteKind, &str)> = notes
        .iter()
        .map(|n| (n.line, n.kind, n.message.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (
                3,
                QaLineNoteKind::Ignored,
                "Ignored: 'bogus' is not a supported setting."
            ),
            (
                6,
                QaLineNoteKind::Continuation,
                "Joined to line 5. Start it with '- ' to make a new item."
            ),
            (
                7,
                QaLineNoteKind::Ignored,
                "Ignored: 'Expected' sections are not used for grading."
            ),
            (
                11,
                QaLineNoteKind::Continuation,
                "Joined to line 10. Start it with '- ' to make a new item."
            ),
        ]
    );
}

#[test]
fn tabs_count_as_four_columns() {
    let document = parse("- (1 points) a\n\t- **Correct**\n\t\t- x\n");
    assert_eq!(document.questions[0].answers, ["x"]);
}

#[test]
fn find_and_rubric_queries() {
    let document = parse(
        "- (6 points) Q\n  - (3 points) A\n    - **Rubric**\n      - Correct (+0)\n      - Partially Correct (-1)\n      - Incorrect (-3)\n  - (3 points) B\n",
    );
    assert!(matches!(
        find_qa_question(&document, "q1", None),
        Ok(QaItem::Question(_))
    ));
    assert!(matches!(
        find_qa_question(&document, "q1b", None),
        Ok(QaItem::Subquestion(_))
    ));
    assert_eq!(
        find_qa_question(&document, "q7", None).unwrap_err().0,
        "question not found in QA file: q7"
    );
    assert_eq!(
        qa_rubric_options_for_question(&document, "q1a", None)
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        qa_question_type(find_qa_question(&document, "q1", None).unwrap()),
        QuestionType::FreeResponse
    );
}

#[test]
fn document_round_trips_through_json() {
    let document = parse(MEDIA_KEY);
    let json = serde_json::to_string(&document).unwrap();
    let back: QaDocument = serde_json::from_str(&json).unwrap();
    assert_eq!(back, document);
    let value = serde_json::to_value(&document).unwrap();
    assert_eq!(value["questions"][0]["id"], "q1");
    assert_eq!(value["questions"][0]["source_line"], 5);
    assert_eq!(value["questions"][0]["code"]["language"], "python");
    let spaced = parse("- (1 points) a\n  - **Space**\n    - rest of page\n");
    assert_eq!(
        serde_json::to_value(&spaced.questions[0]).unwrap()["space"],
        "rest"
    );
}

// ---- the sample answer keys ------------------------------------------------

pub(super) fn markdown_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            markdown_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "md")
            && !path.to_string_lossy().ends_with(".submission.md")
        {
            out.push(path);
        }
    }
}

#[test]
fn every_sample_answer_key_parses() {
    let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
    let mut files = Vec::new();
    markdown_files(&samples, &mut files);
    assert!(
        !files.is_empty(),
        "no sample answer keys found under {samples:?}"
    );
    for file in files {
        let content = std::fs::read_to_string(&file).unwrap();
        let document = parse_qa_markdown(&content)
            .unwrap_or_else(|e| panic!("{}: {e} ({:?})", file.display(), e.location));
        assert!(!document.questions.is_empty(), "{}", file.display());
        qa_line_notes(&content).unwrap();
    }
}

// Groups of criteria

/// A 10-point question whose Partially Correct holds `criteria`, the lines
/// written at its level.
fn grouped(criteria: &str) -> String {
    let lines: String = criteria
        .lines()
        .map(|line| format!("      {line}\n"))
        .collect();
    format!(
        "---\ntitle: T\n---\n\n- (10 points) Sort a list.\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct\n{lines}    - Incorrect (-10)\n"
    )
}

pub(super) const GROUPS: &str = "\
- **Group** Syntax
  - Missing semicolon (-1)
    - **Comment** End each statement.
  - Minor (-1)
- **Group** Logic (pick one)
  - Minor (-1)
  - Barely started (-3)
- No comments (-1)";

pub(super) fn grouped_key() -> String {
    grouped(GROUPS)
}

#[test]
fn groups_of_criteria_are_read_and_name_their_criteria() {
    let document = parse(&grouped_key());
    let partial = &document.questions[0].rubric[1];
    let groups: Vec<_> = partial
        .subitems
        .iter()
        .map(|item| (item.label.as_str(), item.group, item.pick_one))
        .collect();
    assert_eq!(
        groups,
        [
            ("Syntax", true, false),
            ("Logic", true, true),
            ("No comments", false, false)
        ]
    );
    assert_eq!(partial.criteria().count(), 5);

    let options = flatten_rubric_options(&document.questions[0].rubric);
    let options: Vec<_> = options
        .iter()
        .filter(|option| option.kind == RubricOptionKind::Partial)
        .map(|option| {
            let label = option.label.strip_prefix("Partially Correct - ").unwrap();
            let group = option.group.as_deref().unwrap_or("");
            (label, option.points_delta, group, option.pick_one)
        })
        .collect();
    assert_eq!(
        options,
        [
            ("Syntax - Missing semicolon", -1.0, "Syntax", false),
            ("Syntax - Minor", -1.0, "Syntax", false),
            ("Logic - Minor", -1.0, "Logic", true),
            ("Logic - Barely started", -3.0, "Logic", true),
            ("No comments", -1.0, "", false),
        ]
    );
}

#[test]
fn groups_that_could_not_be_graded_by_are_refused() {
    let one = "\n  - Minor (-1)";
    for (criteria, fragment) in [
        (format!("- **Group**{one}"), "without a name"),
        (
            format!("- **Group** Syntax (-2){one}"),
            "can't have points of its own",
        ),
        (
            format!("- **Group** Syntax - C{one}"),
            "dash between spaces",
        ),
        (
            format!("- **Group** Syntax{one}\n- **Group** syntax{one}"),
            "two rubric groups called",
        ),
        ("- **Group** Syntax".to_string(), "has no criteria"),
        (
            "- **Group** Syntax\n  - **Group** Inner\n    - Minor (-1)".to_string(),
            "inside another group",
        ),
        (
            "- **Group** Syntax\n  - Minor (-1)\n  - Minor (-2)".to_string(),
            "twice",
        ),
    ] {
        let error = fails_with(&grouped(&criteria), fragment);
        assert!(error.location.line.is_some(), "{criteria}");
    }
}

// What prints besides the questions

#[test]
fn a_key_without_the_new_fields_says_nothing_of_them() {
    let value = serde_json::to_value(parse(&points_key("5"))).unwrap();
    for name in [
        "show_date",
        "show_time_limit",
        "heading",
        "heading_image",
        "instructions_image",
        "blank_pages",
        "formula_sheet",
    ] {
        assert!(value.get(name).is_none(), "{name}");
    }
    let rubric = parse(&rubric_with_comments()).questions[0].rubric.clone();
    let text = serde_json::to_string(&flatten_rubric_options(&rubric)).unwrap()
        + &serde_json::to_string(&rubric).unwrap();
    assert!(!text.contains("group") && !text.contains("pick_one"));
}

#[test]
fn heading_pictures_and_extra_pages_are_read() {
    let document = parse(
        "---\ntitle: T\nheading: |\n  Lincoln High School\n  **Science**\nheading_image: ![Logo](assets/logo.png){width=30%}\ninstructions_image: \"![Setup](assets/setup.png){width=40% place=right}\"\ndate: March 3\nshow_date: no\ntime_limit: 1 hour\nblank_pages: 2\nformula_sheet: assets/formulas.pdf\n---\n\n- (1 point) One?\n",
    );
    assert_eq!(
        document.heading.as_deref().map(str::trim),
        Some("Lincoln High School\n**Science**")
    );
    let logo = document.heading_image.as_ref().unwrap();
    assert_eq!((logo.src.as_str(), logo.width), ("assets/logo.png", 30));
    let setup = document.instructions_image.as_ref().unwrap();
    assert_eq!((setup.image.width, setup.place), (40, Place::Right));
    assert_eq!(document.printed_date(), None);
    assert_eq!(document.printed_time_limit(), Some("1 hour"));
    assert_eq!(document.blank_pages, 2);
    assert_eq!(
        document.formula_sheet.as_deref(),
        Some("assets/formulas.pdf")
    );
}

#[test]
fn a_wrong_heading_line_is_refused_with_its_place() {
    for (line, fragment) in [
        ("show_date: maybe", "write yes or no"),
        ("blank_pages: 21", "from 0 to 20"),
        ("blank_pages: -1", "from 0 to 20"),
        ("formula_sheet: assets/f.docx", "formula_sheet"),
        ("formula_sheet: ../f.pdf", "formula_sheet"),
        ("heading_image: logo.png", "heading_image"),
        (
            "instructions_image: ![a](a.png){place=middle}",
            "instructions_image",
        ),
    ] {
        let error = fails_with(
            &format!("---\ntitle: T\n{line}\n---\n\n- (1 point) One?\n"),
            fragment,
        );
        assert_eq!(error.location.line, Some(3), "{line}");
    }
}

/// The guide shows keys that GraderCraft itself accepts.
#[test]
fn the_format_guides_examples_can_be_read() {
    let guide = include_str!("../../../../guides/qa-format.md");
    let examples: Vec<&str> = guide
        .split("```md\n")
        .skip(1)
        .map(|rest| rest.split("```").next().unwrap())
        .filter(|text| text.starts_with("- (") || text.starts_with("---"))
        .collect();
    assert!(examples.len() > 6);
    for example in examples {
        let text = if example.starts_with("---") {
            // One example is only the front matter.
            let question = if example.contains("- (") {
                ""
            } else {
                "\n- (1 point) One?\n"
            };
            format!("{example}{question}")
        } else {
            format!("---\ntitle: T\n---\n\n{example}")
        };
        parse(&text);
    }
}

#[test]
fn subtitle_page_numbers_and_footer_are_read() {
    let document = parse(
        "---\ntitle: Quiz\nsubtitle: |\n  Unit 3\n  Show your work\npage_numbers: page_of\nfooter:  Chem   101, Room 4 \n---\n- (1 points) a\n",
    );
    assert_eq!(document.subtitle.as_deref(), Some("Unit 3\nShow your work"));
    assert_eq!(document.page_numbers, PageNumbers::PageOf);
    assert_eq!(document.footer.as_deref(), Some("Chem 101, Room 4"));
    // What is written back reads the same.
    let written = render_qa_markdown(&document);
    assert!(written.contains("page_numbers: page_of\n"), "{written}");
    assert_eq!(parse(&written).subtitle, document.subtitle);
    assert_eq!(parse(&written).footer, document.footer);
}

#[test]
fn a_key_without_the_new_fields_reads_and_writes_as_before() {
    let source = "---\ntitle: Quiz\n---\n\n- (1 point) a\n";
    let document = parse(source);
    assert_eq!(document.page_numbers, PageNumbers::Number);
    assert_eq!((&document.subtitle, &document.footer), (&None, &None));
    let written = render_qa_markdown(&document);
    let json = serde_json::to_value(&document).unwrap();
    for name in ["subtitle", "page_numbers", "footer"] {
        assert!(!written.contains(name), "{written}");
        assert!(json.get(name).is_none(), "{name}");
    }
    // Writing the default out means the same as leaving it out.
    let stated = parse("---\ntitle: Quiz\npage_numbers: number\n---\n\n- (1 point) a\n");
    assert_eq!(stated, document);
}

#[test]
fn bad_page_numbers_and_footers_are_refused_with_their_line() {
    let long = "x".repeat(MAX_KEY_FOOTER + 1);
    for (line, fragment) in [
        (
            "page_numbers: roman".to_string(),
            "number, page, page_of or none",
        ),
        (format!("footer: {long}"), "at most 120 characters"),
        (
            "footer: See page 2".to_string(),
            "leave out \"page\" followed by a number",
        ),
    ] {
        let source = format!("---\ntitle: Quiz\n{line}\n---\n- (1 points) a\n");
        let error = fails_with(&source, fragment);
        assert_eq!(error.location.line, Some(3), "{line}");
    }
    // Other numbers, and the word "page" alone, are fine.
    let ok = "x".repeat(MAX_KEY_FOOTER);
    for footer in [ok.as_str(), "Turn the page", "CHEM 101"] {
        let source = format!("---\ntitle: Quiz\nfooter: {footer}\n---\n- (1 points) a\n");
        assert_eq!(parse(&source).footer.as_deref(), Some(footer));
    }
}

// ---- choices without an answer, and select all -----------------------------

/// A choice question without a correct choice, one marked select all, and a
/// part of each kind.
pub(super) const OPEN_CHOICES: &str = "---
title: Quiz
---

- (2 points) Pick one
  - **Choices**
    - A) Red
    - B) Blue

- (2 points) Pick every prime
  - **Type**
    - select all
  - **Choices**
    - A) 2
    - B) 4
    - C) 5

- (4 points) Parts
  - (2 points) One of them
    - **Choices**
      - A) x
      - B) y
  - (2 points) All of them
    - **Type**
      - select all
    - **Choices**
      - A) x
      - B) y
";

#[test]
fn a_choice_question_may_have_no_correct_choice_yet() {
    let document = parse(OPEN_CHOICES);
    let (one, all) = (&document.questions[0], &document.questions[1]);
    let parts = &document.questions[2].subquestions;
    for (item, kind, select_all) in [
        (QaItem::Question(one), QuestionType::MultipleChoice, false),
        (QaItem::Question(all), QuestionType::MultipleAnswer, true),
        (
            QaItem::Subquestion(&parts[0]),
            QuestionType::MultipleChoice,
            false,
        ),
        (
            QaItem::Subquestion(&parts[1]),
            QuestionType::MultipleAnswer,
            true,
        ),
    ] {
        assert!(item.awaits_choice(), "{}", item.id());
        assert_eq!(item.correct_choice_label(), None);
        assert!(item.correct_choice_labels().is_empty() && item.answers().is_empty());
        assert_eq!(
            (qa_question_type(item), item.select_all()),
            (kind, select_all)
        );
    }
    // A question that is not a choice question awaits none.
    let written = parse("- (1 points) Why?\n");
    assert!(!QaItem::Question(&written.questions[0]).awaits_choice());
    // An empty section says as little as none.
    let empty = parse("- (1 points) Q\n  - **Choices**\n    - A) 1\n    - B) 2\n  - **Correct**\n");
    assert!(QaItem::Question(&empty.questions[0]).awaits_choice());
}

#[test]
fn select_all_is_kept_with_one_several_or_no_correct_choices() {
    let key = |mark: &str, correct: &str| {
        format!("- (1 points) Q\n{mark}  - **Choices**\n    - A) 1\n    - B) 2\n{correct}")
    };
    let nested = "  - **Type**\n    - Select all that apply\n";
    for mark in [
        nested,
        "  - **Type** select all\n",
        "  - **Type:** Select All\n",
    ] {
        for (correct, labels) in [
            ("", &[][..]),
            ("  - **Correct**\n    - B\n", &["B"][..]),
            ("  - **Correct**\n    - B\n    - A\n", &["A", "B"][..]),
        ] {
            let question = &parse(&key(mark, correct)).questions[0];
            assert!(question.select_all, "{mark}");
            // Never the single label: that would make it a pick-one question.
            assert_eq!(question.correct_choice_label, None);
            assert_eq!(question.correct_choice_labels, labels);
            assert_eq!(
                qa_question_type(QaItem::Question(question)),
                QuestionType::MultipleAnswer
            );
        }
    }
    fails_with(
        "- (1 points) Q\n  - **Type**\n    - select all\n",
        "is marked select all, so it needs **Choices**",
    );
}

#[test]
fn a_key_without_select_all_says_nothing_of_it() {
    let text = "- (2 points) Q\n  - **Choices**\n    - A) 1\n    - B) 2\n  - **Correct**\n    - A\n    - B\n";
    let document = parse(text);
    let json = serde_json::to_string(&document).unwrap();
    assert!(!json.contains("select_all"), "{json}");
    assert!(render_qa_markdown(&document).ends_with(text));
    let marked = serde_json::to_value(parse(OPEN_CHOICES)).unwrap();
    assert_eq!(marked["questions"][1]["select_all"], true);
    assert_eq!(marked["questions"][0].get("select_all"), None);
}

#[test]
fn name_position_and_cover_page_are_read_and_written() {
    let document = parse_qa_markdown(
        "---\ntitle: Quiz\nname_position: Right\ncover_page: yes\n---\n- (1 points) a\n",
    )
    .unwrap();
    assert_eq!(document.name_position, NamePosition::Right);
    assert!(document.cover_page);
    let written = render_qa_markdown(&document);
    assert!(
        written.contains("name_position: right\ncover_page: yes\n"),
        "{written}"
    );
    assert_eq!(parse_qa_markdown(&written).unwrap(), document);

    // The usual choices are not written, even when a key states them.
    let stated = parse_qa_markdown(
        "---\ntitle: Quiz\nname_position: center\ncover_page: no\n---\n- (1 point) a\n",
    )
    .unwrap();
    let written = render_qa_markdown(&stated);
    assert!(!written.contains("name_position"), "{written}");
    assert!(!written.contains("cover_page"), "{written}");
}

#[test]
fn unknown_name_positions_and_cover_pages_are_refused_with_their_line() {
    for (line, message) in [
        (
            "name_position: middle",
            "name_position: write center, left or right, not 'middle'",
        ),
        (
            "cover_page: maybe",
            "cover_page: write yes or no, not 'maybe'",
        ),
    ] {
        let error = parse_qa_markdown(&format!("---\ntitle: Quiz\n{line}\n---\n- (1 point) a\n"))
            .unwrap_err();
        let text = format!("{error:?}");
        assert!(text.contains(message), "{text}");
        assert!(text.contains("line: Some(3)"), "{text}");
    }
}
