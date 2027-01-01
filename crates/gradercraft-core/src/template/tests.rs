use super::*;
use crate::pdf::generate::{TemplateSpec, generate_template_pdf};
use crate::styles::{self, AnswerBoxes, NewStyle};

const KEY: &str = "---\ntitle: Quiz 1\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n\n- (4 points) Explain.\n  - (2 points) First\n  - (2 points) Second\n";

fn course_with(key: &str) -> (tempfile::TempDir, Course, String) {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("c"), Some("t")).unwrap();
    let id = assignments::create(&course, key).unwrap().id;
    (dir, course, id)
}

fn blank_pdf(pages: usize) -> Vec<u8> {
    let one = generate_template_pdf(&[], &TemplateSpec::letter("Blank"))
        .unwrap()
        .pdf;
    if pages == 1 {
        return one;
    }
    let copies = vec![one.as_slice(); pages];
    pdf::merge_pdfs(&copies).unwrap()
}

fn invalid(error: TemplateError) -> String {
    match error {
        TemplateError::Invalid(message) => message,
        other => panic!("unexpected {other:?}"),
    }
}

fn conflict(error: TemplateError) -> String {
    match error {
        TemplateError::Conflict(message) => message,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn an_asset_is_kept_once_under_its_hash() {
    let (_dir, course, _) = course_with(KEY);
    let first = add_asset(&course, b"hello", "PDF").unwrap();
    assert_eq!(first, format!("assets/{}.pdf", sha256_hex(b"hello")));
    assert_eq!(add_asset(&course, b"hello", "pdf").unwrap(), first);
    let path = course.root().join(".gradercraft").join(&first);
    assert_eq!(std::fs::read(path).unwrap(), b"hello");
}

#[test]
fn only_a_pdfs_own_file_name_is_kept() {
    assert_eq!(pdf_filename("C:\\files\\Quiz.PDF").unwrap(), "Quiz.PDF");
    assert_eq!(pdf_filename("a/b/q.pdf").unwrap(), "q.pdf");
    assert_eq!(
        invalid(pdf_filename("q.png").unwrap_err()),
        "Choose a PDF file."
    );
    assert_eq!(
        invalid(pdf_filename("folder.pdf/").unwrap_err()),
        "Choose a PDF file."
    );
}

#[test]
fn a_template_is_read_for_its_pages_and_size() {
    let identity = template_identity(&blank_pdf(2), "t.pdf").unwrap();
    assert_eq!(identity.pages, 2);
    assert_eq!(identity.page_size, (612.0, 792.0));
    assert_eq!(identity.filename, "t.pdf");
    assert_eq!(identity.sha256.len(), 64);
    assert_eq!(
        invalid(template_identity(b"not a pdf", "t.pdf").unwrap_err()),
        "Choose a PDF file."
    );
    assert_eq!(
        invalid(template_identity(&blank_pdf(101), "t.pdf").unwrap_err()),
        "Templates can have at most 100 pages."
    );
}

#[test]
fn a_new_assignment_is_made_from_a_template() {
    let (_dir, course, _) = course_with(KEY);
    assert_eq!(
        invalid(checked_new_template("   ", "a.pdf").unwrap_err()),
        "Enter an assignment name."
    );
    assert_eq!(
        invalid(checked_new_template("Quiz", "a.txt").unwrap_err()),
        "Choose a PDF file."
    );
    let (title, name) = checked_new_template("  Midterm   one ", "scan/a.pdf").unwrap();
    assert_eq!((title.as_str(), name.as_str()), ("Midterm one", "a.pdf"));

    let made = create_from_template(&course, &title, &name, &blank_pdf(2)).unwrap();
    assert_eq!(made.title, "Midterm one");
    let outline = outline::assignment_outline(&course, &made.id, None).unwrap();
    assert_eq!(outline.versions, [String::new()]);
    assert_eq!(outline.versions_with_template, [String::new()]);
    assert!(outline.versions_with_regions.is_empty());
    let info = outline.template.unwrap();
    assert_eq!((info.filename.as_str(), info.page_count), ("a.pdf", 2));
    assert!(outline.can_find_areas);
    let source = assignments::source(&course, &made.id).unwrap();
    assert!(source.contains("title: Midterm one"), "{source}");
}

#[test]
fn the_template_is_made_from_the_answer_key_with_its_boxes() {
    let (_dir, course, id) = course_with(KEY);
    let outline = generate_template(&course, &id, None, None).unwrap();
    assert_eq!(outline.versions_with_template, [String::new()]);
    assert_eq!(outline.versions_with_regions, [String::new()]);
    let info = outline.template.unwrap();
    assert_eq!(info.filename, "template.pdf");
    assert_eq!(info.page_count, 1);
    // q1, and the two parts of q2.
    let ids: Vec<_> = outline
        .outline
        .questions
        .iter()
        .flat_map(|q| {
            q.boxes.iter().map(|_| q.id.clone()).chain(
                q.parts
                    .iter()
                    .flat_map(|p| p.boxes.iter().map(|_| p.id.clone())),
            )
        })
        .collect();
    assert_eq!(
        ids,
        [Some("q1".into()), Some("q2a".into()), Some("q2b".into())]
    );
    assert!(outline.outline.name_box.is_some() && outline.outline.id_box.is_some());
    assert_eq!(outline.style_id, None);

    // The stored map is a region map.
    let (template, regions) = stored_outline(&course, &id, "").unwrap().unwrap();
    assert_eq!(regions["format"], "gradercraft-region-map");
    assert_eq!(regions["questions"][0]["type"], "free_response");
    assert_eq!(regions["questions"][2]["number"], 3);
    assert!(template.starts_with("assets/") && template.ends_with(".pdf"));
    let (bytes, name) = template_file(&course, &id, None).unwrap();
    assert_eq!(name, "template.pdf");
    assert!(bytes.starts_with(b"%PDF"));
}

#[test]
fn an_uploaded_pdf_is_told_from_a_generated_one() {
    let (_dir, course, id) = course_with(KEY);
    let own = |outline: &outline::AssignmentOutline| outline.versions_with_own_pdf.clone();
    let none = outline::assignment_outline(&course, &id, None).unwrap();
    assert!(own(&none).is_empty());
    let made = generate_template(&course, &id, None, None).unwrap();
    assert!(own(&made).is_empty());
    // The name an upload has does not matter, only that it was uploaded.
    let uploaded = replace_template(&course, &id, None, "template.pdf", &blank_pdf(1)).unwrap();
    assert_eq!(own(&uploaded), [String::new()]);
    // Saving the outline keeps the answer.
    let update = crate::outline_edit::OutlineUpdate {
        version: String::new(),
        revision: uploaded.revision.clone(),
        outline: serde_json::from_value(serde_json::to_value(&uploaded.outline).unwrap()).unwrap(),
    };
    crate::outline_edit::save_outline(&course, &id, &update).unwrap();
    let saved = outline::assignment_outline(&course, &id, None).unwrap();
    assert_eq!(own(&saved), [String::new()]);

    // A template saved before this was recorded is judged by its name.
    for (name, expected) in [("template.pdf", vec![]), ("mine.pdf", vec![String::new()])] {
        course
            .write(|db| {
                db.execute(
                    "UPDATE outlines SET regions=json_set(json_remove(regions,
                     '$.source.generated'), '$.source.filename', ?1)",
                    [name],
                )?;
                Ok(())
            })
            .unwrap();
        let old = outline::assignment_outline(&course, &id, None).unwrap();
        assert_eq!(own(&old), expected, "{name}");
    }
}

#[test]
fn a_style_is_remembered_until_another_is_chosen() {
    let (_dir, course, id) = course_with(KEY);
    let style = styles::create(
        &course,
        NewStyle {
            name: "Ruled".into(),
            boxes: AnswerBoxes {
                space: "lined".into(),
                ..AnswerBoxes::default()
            },
            font: styles::DEFAULT_FONT_FAMILY.into(),
            ..NewStyle::default()
        },
    )
    .unwrap();
    let styled = generate_template(&course, &id, None, Some(&style.id)).unwrap();
    assert_eq!(styled.style_id.as_deref(), Some(style.id.as_str()));
    // Left out, the style stays; empty, the standard look returns.
    let again = generate_template(&course, &id, None, None).unwrap();
    assert_eq!(again.style_id.as_deref(), Some(style.id.as_str()));
    let plain = generate_template(&course, &id, None, Some("")).unwrap();
    assert_eq!(plain.style_id, None);
    match generate_template(&course, &id, None, Some("nope")) {
        Err(TemplateError::NotFound(message)) => assert_eq!(message, "Assignment style not found."),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn a_version_gets_its_own_template() {
    let key = format!(
        "---\ntitle: T\n---\n\n## Version A\n\n{}\n## Version B\n\n{}",
        "- (1 point) a\n  - **Answer**\n    - x\n", "- (1 point) b\n  - **Answer**\n    - y\n"
    );
    let (_dir, course, id) = course_with(&key);
    course
        .write(|db| Ok(db.execute("DELETE FROM outlines", [])?))
        .unwrap();
    let b = generate_template(&course, &id, Some("B"), None).unwrap();
    assert_eq!(b.version, "B");
    assert_eq!(b.versions_with_template, ["B"]);
    assert_eq!(b.template.unwrap().filename, "template-B.pdf");
    assert_eq!(
        invalid(generate_template(&course, &id, Some("Z"), None).unwrap_err_assignment()),
        "Choose an available assignment version."
    );
    match template_file(&course, &id, Some("A")) {
        Err(TemplateError::NotFound(message)) => {
            assert_eq!(message, "This assignment has no template yet.")
        }
        other => panic!("unexpected {other:?}"),
    }
}

trait UnwrapErr {
    fn unwrap_err_assignment(self) -> TemplateError;
}

impl<T: std::fmt::Debug> UnwrapErr for Result<T, TemplateError> {
    /// The refusal, with an assignment error read as the 422 it is.
    fn unwrap_err_assignment(self) -> TemplateError {
        match self.unwrap_err() {
            TemplateError::Assignment(AssignmentError::Invalid(message)) => {
                TemplateError::Invalid(message)
            }
            other => other,
        }
    }
}

#[test]
fn a_replacement_keeps_the_boxes_that_still_fit_and_forgets_the_style() {
    let (_dir, course, id) = course_with(KEY);
    generate_template(&course, &id, None, None).unwrap();
    // Put the second question on page 2, then replace with a one-page PDF.
    let (template, mut regions) = stored_outline(&course, &id, "").unwrap().unwrap();
    regions["questions"][1]["page"] = json!(2);
    let source = assignments::source(&course, &id).unwrap();
    store_template(&course, &id, "", &template, &regions, &source, None).unwrap();

    let replaced = replace_template(&course, &id, None, "mine.pdf", &blank_pdf(1)).unwrap();
    let info = replaced.template.unwrap();
    assert_eq!((info.filename.as_str(), info.page_count), ("mine.pdf", 1));
    let boxes: usize = replaced
        .outline
        .questions
        .iter()
        .map(|q| q.boxes.len() + q.parts.iter().map(|p| p.boxes.len()).sum::<usize>())
        .sum();
    assert_eq!(boxes, 2, "the box on page 2 is dropped");
    assert_eq!(replaced.style_id, None);
    assert_eq!(
        invalid(replace_template(&course, &id, None, "mine.png", b"x").unwrap_err()),
        "Choose a PDF file."
    );
}

#[test]
fn an_assignment_with_papers_keeps_its_template() {
    let (_dir, course, id) = course_with(KEY);
    generate_template(&course, &id, None, None).unwrap();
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
    let reason = outline::BOXES_ONLY;
    assert_eq!(
        conflict(generate_template(&course, &id, None, None).unwrap_err()),
        reason
    );
    assert_eq!(
        conflict(replace_template(&course, &id, None, "m.pdf", &blank_pdf(1)).unwrap_err()),
        reason
    );
    assert_eq!(
        conflict(check_replaceable(&course, &id, None, "m.pdf").unwrap_err()),
        reason
    );
}

#[test]
fn a_template_saved_against_a_changed_key_is_refused() {
    let (_dir, course, id) = course_with(KEY);
    let regions = regions_json(
        &template_identity(&blank_pdf(1), "a.pdf").unwrap(),
        "T",
        None,
        &[],
    );
    assert_eq!(
        conflict(
            store_template(&course, &id, "", "assets/x.pdf", &regions, "other", None).unwrap_err()
        ),
        "This assignment changed. Reopen it before saving."
    );
    assert!(matches!(
        store_template(&course, "nope", "", "assets/x.pdf", &regions, "other", None),
        Err(TemplateError::Assignment(AssignmentError::NotFound))
    ));
}

#[test]
fn the_assignments_own_pdf_uses_its_saved_style() {
    let (_dir, course, id) = course_with(KEY);
    let plain = assignment_pdf(&course, &id, None).unwrap();
    assert!(plain.starts_with(b"%PDF"));
    let style = styles::create(
        &course,
        NewStyle {
            name: "Boxed".into(),
            boxes: AnswerBoxes {
                border: true,
                ..AnswerBoxes::default()
            },
            font: styles::DEFAULT_FONT_FAMILY.into(),
            ..NewStyle::default()
        },
    )
    .unwrap();
    generate_template(&course, &id, None, Some(&style.id)).unwrap();
    assert_ne!(assignment_pdf(&course, &id, None).unwrap(), plain);
    assert!(matches!(
        assignment_pdf(&course, "nope", None),
        Err(TemplateError::Assignment(AssignmentError::NotFound))
    ));
}
