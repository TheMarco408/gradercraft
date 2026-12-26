//! Checks that every way of saving an answer key leaves an outline that fits
//! it, and that the teacher's own work is left alone.

use super::super::{create_from_template, generate_template, replace_template, stored_outline};
use super::*;
use crate::answer_key::{RubricChange, create_version, delete_version, edit_rubric, replace_key};
use crate::assignments::{self, AssignmentError};
use crate::outline::{AssignmentOutline, assignment_outline};
use crate::outline_edit::{OutlineUpdate, save_outline};
use crate::pdf::generate::{TemplateSpec, generate_template_pdf};
use crate::qa::{QaRubricItem, edit_qa_markdown};
use crate::question_images::add_question_image;
use crate::question_moves::OUTLINE_MOVED;
use crate::scan_setup::scan_setup;
use crate::styles::{self, AnswerBoxes, NewStyle};

const KEY: &str = "---\ntitle: Quiz 1\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n- (4 points) Explain.\n  - (2 points) First\n  - (2 points) Second\n";
const VERSIONED: &str = "---\ntitle: Quiz 1\n---\n\n## Version A\n\n- (2 points) One?\n\n## Version B\n\n- (2 points) Two?\n  - **New page**\n- (2 points) Three?\n  - **New page**\n";

fn new_course() -> (tempfile::TempDir, Course) {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("c"), Some("t")).unwrap();
    (dir, course)
}

fn course_with(key: &str) -> (tempfile::TempDir, Course, String) {
    let (dir, course) = new_course();
    let id = assignments::create(&course, key).unwrap().id;
    (dir, course, id)
}

fn outline(course: &Course, id: &str, version: &str) -> AssignmentOutline {
    assignment_outline(course, id, Some(version)).unwrap()
}

/// The ids of the questions and parts that have a box, in order.
fn boxed(outline: &AssignmentOutline) -> Vec<String> {
    let mut ids = Vec::new();
    for question in &outline.outline.questions {
        ids.extend(question.boxes.iter().filter_map(|_| question.id.clone()));
        for part in &question.parts {
            ids.extend(part.boxes.iter().filter_map(|_| part.id.clone()));
        }
    }
    ids
}

/// Each version's pages per student, as the Scans page shows them.
fn pages(course: &Course, id: &str) -> Vec<Option<i64>> {
    let setup = scan_setup(course, id).unwrap();
    setup.versions.iter().map(|version| version.pages).collect()
}

fn sha(outline: &AssignmentOutline) -> String {
    outline.template.as_ref().unwrap().sha256.clone()
}

fn teacher_pdf() -> Vec<u8> {
    let spec = TemplateSpec::letter("Blank");
    generate_template_pdf(&[], &spec).unwrap().pdf
}

/// Move the first box as the Outline page does, and return where it is now.
fn move_first_box(course: &Course, id: &str, version: &str) -> [f64; 4] {
    let before = outline(course, id, version);
    let mut moved = serde_json::to_value(&before.outline).unwrap();
    moved["questions"][0]["boxes"][0]["bbox"] = serde_json::json!([0.2, 0.3, 0.4, 0.1]);
    let update = OutlineUpdate {
        version: version.into(),
        revision: before.revision.clone(),
        outline: serde_json::from_value(moved).unwrap(),
    };
    save_outline(course, id, &update).unwrap();
    let place = first_box(course, id, version);
    assert_ne!(place, before.outline.questions[0].boxes[0].bbox);
    place
}

fn first_box(course: &Course, id: &str, version: &str) -> [f64; 4] {
    outline(course, id, version).outline.questions[0].boxes[0].bbox
}

fn picture(course: &Course) -> String {
    let png = crate::pdf::rgba_png(40, 40, &[120; 40 * 40 * 4]).unwrap();
    add_question_image(course, &png, "p.png").unwrap().src
}

#[test]
fn the_same_key_prints_the_same_bytes() {
    // The whole rule of keeping moved boxes rests on this.
    let (_dir, course) = new_course();
    let key = format!("{KEY}  - **Image**\n    - ![p]({})\n", picture(&course));
    let document = parse_qa_markdown(&key).unwrap();
    let print = || {
        let made = crate::assignment_pdf::render(&course, &document, None, None);
        made.unwrap().pdf
    };
    assert!(print() == print());
}

#[test]
fn a_new_assignment_has_its_outline_and_pages() {
    let (_dir, course, id) = course_with(KEY);
    let made = outline(&course, &id, "");
    assert_eq!(boxed(&made), ["q1", "q2a", "q2b"]);
    assert!(made.outline.name_box.is_some() && made.outline.id_box.is_some());
    assert!(made.versions_with_own_pdf.is_empty());
    let setup = scan_setup(&course, &id).unwrap();
    assert!(setup.versions[0].generated);
    assert_eq!((setup.pages, setup.reason.as_str()), (Some(1), ""));

    let (_dir, course, id) = course_with(VERSIONED);
    assert_eq!(outline(&course, &id, "A").versions_with_regions, ["A", "B"]);
    assert_eq!(pages(&course, &id)[0], Some(1));
    assert!(pages(&course, &id)[1] > Some(1));
}

#[test]
fn questions_are_added_moved_and_removed_from_any_editor() {
    let (_dir, course, id) = course_with(KEY);
    // Without the question editor's edits, as from the Markdown view.
    let added = format!("{KEY}- (1 point) Last\n  - **New page**\n");
    assignments::update(&course, &id, &added, KEY, None).unwrap();
    let after = outline(&course, &id, "");
    assert_eq!(boxed(&after), ["q1", "q2a", "q2b", "q3"]);
    assert_eq!(pages(&course, &id), [Some(2)]);
    assert_eq!(after.outline.questions[2].boxes[0].page, 2);

    let swapped = "---\ntitle: Quiz 1\n---\n\n- (4 points) Explain.\n  - (2 points) First\n  - (2 points) Second\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n";
    assignments::update(&course, &id, swapped, &added, None).unwrap();
    assert_eq!(boxed(&outline(&course, &id, "")), ["q1a", "q1b", "q2"]);
    assert_eq!(pages(&course, &id), [Some(1)]);

    // Saving a whole key, as Import answers and an assistant do.
    replace_key(&course, &id, KEY, swapped, None).unwrap();
    assert_eq!(boxed(&outline(&course, &id, "")), ["q1", "q2a", "q2b"]);

    // Edits that do not describe the save do not matter for GraderCraft's PDF.
    let edits = crate::qa::editing::QuestionEdits::default();
    assignments::update(&course, &id, &added, KEY, Some(&edits)).unwrap();
    assert_eq!(boxed(&outline(&course, &id, "")).len(), 4);
}

#[test]
fn versions_come_and_go_with_their_outlines() {
    let (_dir, course, id) = course_with(KEY);
    let b = create_version(&course, &id, "B", Some("A")).unwrap();
    assert_eq!(b.versions_with_template, ["A", "B"]);
    assert_eq!(boxed(&b), ["q1", "q2a", "q2b"]);
    assert_eq!(b.template.unwrap().filename, "template-B.pdf");
    // An empty version has nothing to print yet.
    let c = create_version(&course, &id, "C", None).unwrap();
    assert_eq!(c.versions_with_template, ["A", "B"]);
    let left = delete_version(&course, &id, "A").unwrap();
    assert_eq!(left.versions_with_template, ["B"]);

    // Versions written into the key itself replace the ones there were.
    let source = assignments::source(&course, &id).unwrap();
    assignments::update(&course, &id, VERSIONED, &source, None).unwrap();
    assert_eq!(
        outline(&course, &id, "A").versions_with_template,
        ["A", "B"]
    );
    assignments::update(&course, &id, KEY, VERSIONED, None).unwrap();
    assert_eq!(outline(&course, &id, "").versions_with_template, [""]);
}

#[test]
fn a_moved_box_stays_until_the_printed_page_changes() {
    let (_dir, course, id) = course_with(KEY);
    let place = move_first_box(&course, &id, "");
    let printed = sha(&outline(&course, &id, ""));

    // The Outline page may write the key again in its own way.
    let key = assignments::source(&course, &id).unwrap();
    // Still a number: a numeric question has "Numeric answer" printed under it,
    // so an answer in words would change the page.
    let answer = key.replace("    - 2\n", "    - 3\n");
    assert_ne!(answer, key);
    assignments::update(&course, &id, &answer, &key, None).unwrap();
    assert_eq!(first_box(&course, &id, ""), place);
    replace_key(&course, &id, &key, &answer, None).unwrap();
    assert_eq!(first_box(&course, &id, ""), place);
    let item = |label: &str, delta| QaRubricItem {
        label: label.into(),
        points_delta: Some(delta),
        ..QaRubricItem::default()
    };
    let change = RubricChange {
        version: None,
        rubric: vec![
            item("Correct", 0.0),
            item("Partially Correct", -1.0),
            item("Incorrect", -2.0),
        ],
        expected_rubric: Vec::new(),
        expected_answers: None,
    };
    let saved = edit_rubric(&course, &id, "q1", &change, None).unwrap();
    assert!(saved.changed);
    assert_eq!(first_box(&course, &id, ""), place);
    assert_eq!(sha(&outline(&course, &id, "")), printed);

    let source = assignments::source(&course, &id).unwrap();
    let reworded = source.replace("What is 1 + 1?", "What is one plus one?");
    assignments::update(&course, &id, &reworded, &source, None).unwrap();
    assert_ne!(first_box(&course, &id, ""), place);
    assert_ne!(sha(&outline(&course, &id, "")), printed);
}

#[test]
fn an_uploaded_pdf_and_its_boxes_are_the_teachers() {
    let (_dir, course, id) = course_with(VERSIONED);
    let uploaded = replace_template(&course, &id, Some("A"), "mine.pdf", &teacher_pdf()).unwrap();
    // The boxes GraderCraft made fit its own PDF, not this one.
    assert!(boxed(&uploaded).is_empty());
    assert!(uploaded.outline.name_box.is_none());
    let (template, regions) = stored_outline(&course, &id, "A").unwrap().unwrap();

    // Version A keeps its PDF, version B follows its questions.
    let b_only = VERSIONED.replace("Three?\n  - **New page**\n", "Three?\n- (1 point) Four?\n");
    assignments::update(&course, &id, &b_only, VERSIONED, None).unwrap();
    assert_eq!(boxed(&outline(&course, &id, "B")), ["q1", "q2", "q3"]);
    let kept = stored_outline(&course, &id, "A").unwrap().unwrap();
    assert_eq!(kept, (template, regions));

    // Its questions still cannot move without their boxes.
    let more = b_only.replace("One?\n", "One?\n- (1 point) New\n");
    for refused in [
        assignments::update(&course, &id, &more, &b_only, None).map(|_| ()),
        replace_key(&course, &id, &more, &b_only, None).map(|_| ()),
    ] {
        assert!(matches!(refused, Err(AssignmentError::Conflict(m)) if m == OUTLINE_MOVED));
    }
    assert_eq!(assignments::source(&course, &id).unwrap(), b_only);
}

#[test]
fn a_whole_key_imported_into_an_uploaded_pdf_keeps_the_pdf() {
    let (_dir, course) = new_course();
    let made = create_from_template(&course, "Quiz 1", "mine.pdf", &teacher_pdf()).unwrap();
    let before = assignments::source(&course, &made.id).unwrap();
    assignments::update(&course, &made.id, KEY, &before, None).unwrap();
    let after = outline(&course, &made.id, "");
    assert_eq!(after.versions_with_own_pdf, [""]);
    assert_eq!(after.template.unwrap().filename, "mine.pdf");
}

#[test]
fn nothing_is_made_again_once_there_are_papers() {
    let (_dir, course, id) = course_with(KEY);
    let before = stored_outline(&course, &id, "").unwrap();
    course
        .write(|db| {
            db.execute(
                "INSERT INTO submissions (assignment_id, id, original, version, source_key) \
                 VALUES (?1, 1, '{}', NULL, 'scan-1')",
                [&id],
            )?;
            Ok(())
        })
        .unwrap();
    let reworded = KEY.replace("What is", "What's");
    replace_key(&course, &id, &reworded, KEY, None).unwrap();
    refresh_generated(&course, &id).unwrap();
    assert_eq!(stored_outline(&course, &id, "").unwrap(), before);
}

#[test]
fn nothing_is_made_again_once_there_is_a_scan() {
    let (_dir, course, id) = course_with(KEY);
    let before = stored_outline(&course, &id, "").unwrap();
    let mut upload = crate::scans::ScanUpload::new(&course).unwrap();
    upload.write(&teacher_pdf()).unwrap();
    crate::scans::accept(&course, &id, upload, "scan.pdf").unwrap();
    let reworded = KEY.replace("What is", "What's");
    replace_key(&course, &id, &reworded, KEY, None).unwrap();
    refresh_generated(&course, &id).unwrap();
    assert_eq!(stored_outline(&course, &id, "").unwrap(), before);
}

#[test]
fn a_pdf_that_cannot_be_made_leaves_no_outline_and_stops_no_save() {
    let (_dir, course, id) = course_with(KEY);
    let gone = format!("assets/{}.png", "a".repeat(64));
    let broken = format!("{KEY}  - **Image**\n    - ![p]({gone})\n");
    assignments::update(&course, &id, &broken, KEY, None).unwrap();
    assert_eq!(assignments::source(&course, &id).unwrap(), broken);
    assert!(outline(&course, &id, "").template.is_none());
    assert_eq!(pages(&course, &id), [None]);
    // The next save that prints brings it back.
    let fixed = broken.replace(&gone, &picture(&course));
    replace_key(&course, &id, &fixed, &broken, None).unwrap();
    assert_eq!(boxed(&outline(&course, &id, "")).len(), 3);

    let made = assignments::create(&course, &broken).unwrap();
    assert!(outline(&course, &made.id, "").template.is_none());
}

#[test]
fn the_assignments_style_is_kept() {
    let (_dir, course, id) = course_with(KEY);
    let style = NewStyle {
        name: "Boxed".into(),
        boxes: AnswerBoxes {
            border: true,
            ..AnswerBoxes::default()
        },
        font: styles::DEFAULT_FONT_FAMILY.into(),
        ..NewStyle::default()
    };
    let style = styles::create(&course, style).unwrap().id;
    generate_template(&course, &id, None, Some(&style)).unwrap();
    let reworded = KEY.replace("What is", "What's");
    assignments::update(&course, &id, &reworded, KEY, None).unwrap();
    let saved = sha(&outline(&course, &id, ""));
    let styled = generate_template(&course, &id, None, Some(&style)).unwrap();
    assert_eq!((sha(&styled), styled.style_id), (saved, Some(style)));
}

#[test]
fn an_assignment_without_an_outline_gets_one_with_its_next_save() {
    let (_dir, course, id) = course_with(KEY);
    let forget = || {
        course
            .write(|db| Ok(db.execute("DELETE FROM outlines", [])?))
            .unwrap()
    };
    forget();
    assignments::update(&course, &id, KEY, KEY, None).unwrap();
    assert_eq!(boxed(&outline(&course, &id, "")).len(), 3);
    forget();
    let copy = assignments::duplicate(&course, &id, "Quiz 2").unwrap();
    assert_eq!(boxed(&outline(&course, &copy.id, "")).len(), 3);
}

#[test]
fn a_copy_prints_its_own_title() {
    let (_dir, course, id) = course_with(KEY);
    let copy = assignments::duplicate(&course, &id, "Quiz 2").unwrap();
    let copied = sha(&outline(&course, &copy.id, ""));
    assert_ne!(copied, sha(&outline(&course, &id, "")));
    let fresh = generate_template(&course, &copy.id, None, None).unwrap();
    assert_eq!(sha(&fresh), copied);

    // Next term's copy has the same title, so it prints the same page and
    // keeps the boxes moved by hand.
    let place = move_first_box(&course, &id, "");
    let (_other, next) = new_course();
    let only = [id.clone()];
    let term = crate::next_term::start_next_term(&course, &next, Some(&only)).unwrap();
    assert_eq!(first_box(&next, &term.assignments[0].id, ""), place);
}

#[test]
fn the_question_editors_edits_still_save() {
    let (_dir, course, id) = course_with(KEY);
    let edits = crate::qa::editing::QuestionEdits {
        edits: vec![crate::qa::QuestionEdit {
            source_line: -1,
            prompt: "New one".into(),
            ..crate::qa::QuestionEdit::default()
        }],
        metadata: None,
    };
    let source = edit_qa_markdown(KEY, &edits.edits, None).unwrap();
    assignments::update(&course, &id, &source, KEY, Some(&edits)).unwrap();
    // The new question has its box at once.
    assert_eq!(boxed(&outline(&course, &id, "")).len(), 4);
}
