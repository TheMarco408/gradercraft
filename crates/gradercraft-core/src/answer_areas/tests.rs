use super::*;
use crate::outline::RegionBox;
use crate::outline_edit::{AreaDecision, AreaDecisionKind, decide_area_check};
use crate::template;

fn sample() -> Vec<u8> {
    std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/Assignment Template/Course Default Assignment.pdf"
    ))
    .unwrap()
}

fn key(text: &str) -> QaDocument {
    parse_qa_markdown(&format!("---\ntitle: Quiz\n---\n{text}")).unwrap()
}

fn area(number: i64, part: &str, label: &str, question_label: &str) -> FoundQuestion {
    FoundQuestion {
        number,
        part: part.into(),
        boxes: vec![RegionBox {
            page: 1,
            bbox: [0.1, 0.1 * number as f64, 0.8, 0.08],
        }],
        label: label.into(),
        question_label: question_label.into(),
    }
}

fn areas(count: i64) -> FoundAreas {
    FoundAreas {
        questions: (1..=count).map(|n| area(n, "", "", "")).collect(),
        ..FoundAreas::default()
    }
}

#[test]
fn a_label_gives_points_and_wording() {
    let label = |points, title: &str| {
        Some(Label {
            points,
            title: title.into(),
        })
    };
    for (text, expected) in [
        (
            "3.  (10 pts) Name the  vertex.",
            label(10.0, "Name the vertex."),
        ),
        ("a) (2.5 pts) Why?", label(2.5, "Why?")),
        ("Question 4  (1 point)", label(1.0, "")),
        ("Problem 2  [6 points] Prove it.", label(6.0, "Prove it.")),
        ("Answer in mol", None),
    ] {
        assert_eq!(read_label(text), expected, "{text}");
    }
}

#[test]
fn the_sample_assignment_gives_its_questions_parts_points_and_boxes() {
    let found = find_in_pdf(sample(), true).unwrap();
    let ids: Vec<String> = found
        .questions
        .iter()
        .map(|q| format!("{}{}", q.number, q.part))
        .collect();
    assert_eq!(
        ids,
        [
            "1a", "1b", "2", "3", "4", "5", "6", "7a", "7b", "7c", "8a", "8b", "8c", "9a", "9b",
            "10", "11"
        ]
    );
    let (name, id) = (
        found.name.clone().unwrap(),
        found.student_id.clone().unwrap(),
    );
    assert!(name.page == 1 && id.page == 1 && name.bbox[1] < id.bbox[1]);
    for question in &found.questions {
        // Below the page's header and above its number.
        let [_, y, _, height] = question.boxes[0].bbox;
        assert!(y > 0.05 && y + height < 742.0 / 792.0, "{question:?}");
    }
    let (third, fourth) = (&found.questions[3].boxes[0], &found.questions[4].boxes[0]);
    assert_eq!((third.page, fourth.page), (4, 4));
    // Question 4's label starts 233 points down the page.
    assert!(third.bbox[1] + third.bbox[3] < 233.0 / 792.0);
    assert!(fourth.bbox[1] + 0.01 >= 233.0 / 792.0);

    let (outline, reasons) = outline_from(&key(""), "", &found, true);
    assert_eq!(reasons, Vec::<String>::new());
    assert_eq!(outline.questions.len(), 11);
    assert_eq!(
        outline.questions.iter().map(|q| q.points).sum::<f64>(),
        50.0
    );
    assert_eq!(
        outline.questions[0].title,
        "The graph below shows y = f(x), a parabola."
    );
    assert_eq!(
        outline.questions[9].title,
        "Programming: what does this program print?"
    );
}

#[test]
fn a_page_that_is_only_a_picture_is_read_too() {
    let document = PdfDocument::open(sample()).unwrap();
    let drawn = document.render_page(3, DPI).unwrap();
    let image = Rgb {
        width: drawn.width as usize,
        height: drawn.height as usize,
        data: drawn.rgb,
    };
    let page = |words| PageText {
        width: image.width as i64,
        height: image.height as i64,
        words,
        shapes: shapes(&image.to_gray()),
    };
    let numbers =
        |found: FoundAreas| -> Vec<i64> { found.questions.iter().map(|q| q.number).collect() };
    let built_in = find(&[page(built_in_words(&image).unwrap())], false);
    assert_eq!(numbers(built_in), [3, 4, 5]);
    // Only where Tesseract is installed.
    if let Some(words) = tesseract::words(&image) {
        assert_eq!(numbers(find(&[page(words)], false)), [3, 4, 5]);
    }
}

#[test]
fn an_empty_version_gets_one_question_per_area() {
    let mut found = areas(0);
    found.reasons.push("Check page 2.".into());
    found.questions = vec![
        area(1, "", "1. (4 pts) Define x", ""),
        area(2, "", "2. (2.6 pts)", ""),
        area(3, "", "3.", ""),
    ];
    let (outline, reasons) = outline_from(&key(""), "", &found, true);
    assert_eq!(reasons, ["Check page 2."]);
    let made: Vec<(&str, f64)> = outline
        .questions
        .iter()
        .map(|q| (q.title.as_str(), q.points))
        .collect();
    assert_eq!(
        made,
        [("Define x", 4.0), ("Question 2", 2.5), ("Question 3", 1.0)]
    );
}

#[test]
fn parts_go_under_their_question_and_its_points_are_checked() {
    let mut found = areas(0);
    let whole = "1. (4 pts) A parabola.";
    found.questions = vec![
        area(1, "a", "a) (2 pts) Vertex?", whole),
        area(1, "b", "b) (1 pt)", whole),
        area(2, "", "2. (3 pts) Sketch it.", ""),
    ];
    let (outline, reasons) = outline_from(&key(""), "", &found, true);
    assert_eq!(outline.questions.len(), 2);
    let first = &outline.questions[0];
    assert_eq!((first.title.as_str(), first.points), ("A parabola.", 3.0));
    assert_eq!(first.parts[1].title, "Part b");
    assert_eq!(
        reasons,
        ["Question 1 is printed as 4 points, but its parts add up to 3. Check its points."]
    );
}

#[test]
fn existing_questions_keep_their_wording_and_take_the_boxes_in_order() {
    let parts = key("- Setup\n  - (2 points) First?\n  - (3 points) Second?\n- (1 point) Last?\n");
    let (outline, reasons) = outline_from(&parts, "", &areas(3), false);
    assert!(reasons.is_empty());
    let [first, last] = &outline.questions[..] else {
        panic!("{outline:?}")
    };
    assert!(first.boxes.is_empty() && first.parts.iter().all(|part| part.boxes.len() == 1));
    assert_eq!((last.title.as_str(), last.boxes.len()), ("Last?", 1));

    let three = key("- (1 point) A?\n- (1 point) B?\n- (1 point) C?\n");
    let (outline, reasons) = outline_from(&three, "", &areas(2), false);
    assert!(outline.questions[2].boxes.is_empty());
    assert_eq!(
        reasons,
        [
            "Found 2 answer areas for 3 questions. Check that each box belongs to the right question."
        ]
    );
    let (_, reasons) = outline_from(&three, "", &areas(0), false);
    assert!(reasons.len() == 1 && reasons[0].contains("no answer areas"));
}

fn course() -> (tempfile::TempDir, Course) {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("CS 1"), Some("teacher")).unwrap();
    (dir, course)
}

fn work(course: &Course, job: &ScanJob) {
    let context = JobContext {
        course,
        changed: &|| {},
        stopped: &|| false,
    };
    crate::scans::jobs::run(&context, job).unwrap();
}

#[test]
fn a_gradercraft_pdf_is_read_when_it_is_uploaded_and_then_checked() {
    let (_dir, course) = course();
    let made = template::create_from_template(&course, "Midterm", "m.pdf", &sample()).unwrap();
    let (outline, job) = start_for_upload(&course, &made.id, "").unwrap().unwrap();
    assert_eq!(outline.area_check.unwrap().status, "finding");
    // Asking as well is no conflict and starts nothing more.
    assert!(start(&course, &made.id, None).unwrap().1.is_none());
    work(&course, &job);
    let outline = assignment_outline(&course, &made.id, None).unwrap();
    let check = outline.area_check.unwrap();
    assert_eq!((check.status.as_str(), check.error), ("unchecked", None));
    assert_eq!(outline.outline.questions.len(), 11);
    // It has boxes now, so another upload of it is left alone.
    assert!(start_for_upload(&course, &made.id, "").unwrap().is_none());
    let decision = AreaDecision {
        version: String::new(),
        decision: AreaDecisionKind::Confirm,
    };
    let checked = decide_area_check(&course, &made.id, &decision).unwrap();
    assert_eq!(checked.area_check.unwrap().status, "checked");
}

#[test]
fn a_changed_template_or_an_interruption_ends_the_search() {
    let (_dir, course) = course();
    let made = template::create_from_template(&course, "Midterm", "m.pdf", &sample()).unwrap();
    let (_, job) = start(&course, &made.id, None).unwrap();
    let job = job.unwrap();
    // A key changed under the search: the result no longer fits.
    let ScanJob::FindAreas { version, .. } = &job else {
        panic!("{job:?}")
    };
    let other = ScanJob::FindAreas {
        assignment_id: made.id.clone(),
        version: version.clone(),
        template: template::add_asset(&course, &sample()[..], "pdf").unwrap() + "x",
    };
    work(&course, &other);
    let error = |course: &Course| {
        let check = assignment_outline(course, &made.id, None)
            .unwrap()
            .area_check;
        check.and_then(|check| check.error).unwrap()
    };
    assert!(error(&course).contains("file is missing"));
    let (_, job) = start(&course, &made.id, None).unwrap();
    assert!(job.is_some());
    fail_interrupted(&course).unwrap();
    assert_eq!(error(&course), INTERRUPTED);
    // The job left over does nothing.
    work(&course, &job.unwrap());
    assert_eq!(error(&course), INTERRUPTED);
}
