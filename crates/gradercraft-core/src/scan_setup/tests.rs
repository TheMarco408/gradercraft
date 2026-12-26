use super::*;
use crate::assignments;
use crate::pdf::generate::{TemplateSpec, generate_template_pdf};
use crate::template;

const KEY: &str = "---\ntitle: Quiz 1\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n\n- (4 points) Explain.\n  - (2 points) First\n  - (2 points) Second\n";
const VERSIONED: &str = "---\ntitle: Quiz 1\n---\n\n## Version A\n\n- (2 points) One?\n  - **Answer**\n    - 2\n\n## Version B\n\n- (2 points) Two?\n  - **Answer**\n    - 4\n";

fn course_with(key: &str) -> (tempfile::TempDir, Course, String) {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("c"), Some("t")).unwrap();
    let id = assignments::create(&course, key).unwrap().id;
    (dir, course, id)
}

/// Take an assignment's outlines away, as if its PDF could not be made.
fn without_outlines(course: &Course) {
    course
        .write(|db| Ok(db.execute("DELETE FROM outlines", [])?))
        .unwrap();
}

fn blank_pdf(pages: usize) -> Vec<u8> {
    let one = generate_template_pdf(&[], &TemplateSpec::letter("Blank"))
        .unwrap()
        .pdf;
    if pages == 1 {
        return one;
    }
    crate::pdf::merge_pdfs(&vec![one.as_slice(); pages]).unwrap()
}

fn plan(items: &[(&str, Option<i64>)], enabled: bool) -> SplitPlan {
    let items: Vec<(String, Option<i64>)> =
        items.iter().map(|(v, n)| (v.to_string(), *n)).collect();
    plan_automatic_split(&items, enabled)
}

fn invalid(error: ScanSetupError) -> String {
    match error {
        ScanSetupError::Invalid(message) => message,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn a_plan_splits_when_every_version_agrees() {
    assert_eq!(plan(&[("", Some(2))], true).pages, Some(2));
    assert_eq!(plan(&[("A", Some(3)), ("B", Some(3))], true).pages, Some(3));
}

#[test]
fn a_plan_says_why_it_waits() {
    assert_eq!(
        plan(&[("", Some(2))], false).reason,
        "Splitting on its own is turned off for this assignment."
    );
    assert_eq!(
        plan(&[("", None)], true).reason,
        "Add a template so GraderCraft knows the pages per student."
    );
    assert_eq!(
        plan(&[], true).reason,
        "Add a template so GraderCraft knows the pages per student."
    );
    assert_eq!(
        plan(&[("A", Some(2)), ("B", None)], true).reason,
        "Add a template for version B so GraderCraft knows its pages per student."
    );
    assert_eq!(
        plan(&[("A", Some(1)), ("B", Some(2))], true).reason,
        "The versions print on different numbers of pages (version A: 1 page, version B: 2 pages)."
    );
}

#[test]
fn a_scan_that_is_not_a_whole_number_of_papers_is_named() {
    assert_eq!(not_whole_number(6, 3), None);
    assert_eq!(
        not_whole_number(7, 2).as_deref(),
        Some("This scan has 7 pages, which is not a whole number of 2-page submissions.")
    );
    assert_eq!(
        not_whole_number(1, 2).as_deref(),
        Some("This scan has 1 page, which is not a whole number of 2-page submissions.")
    );
}

#[test]
fn invalid_stored_settings_fall_back_to_the_defaults() {
    assert_eq!(ScanSettings::from_json("{}"), ScanSettings::default());
    assert_eq!(ScanSettings::from_json("nope"), ScanSettings::default());
    assert_eq!(
        ScanSettings::from_json(r#"{"pages_per_student": {"A": 0}}"#),
        ScanSettings::default()
    );
    let kept = ScanSettings::from_json(
        r#"{"split_automatically": false, "check_splits": "always", "pages_per_student": {"A": 4}}"#,
    );
    assert!(!kept.split_automatically);
    assert_eq!(kept.pages_per_student["A"], 4);
}

#[test]
fn an_assignment_without_a_template_waits() {
    let (_dir, course, id) = course_with(KEY);
    without_outlines(&course);
    let setup = scan_setup(&course, &id).unwrap();
    assert_eq!(
        setup,
        ScanSetup {
            versions: vec![VersionPages {
                version: String::new(),
                template_pages: None,
                generated: false,
                pages_per_student: None,
                pages: None,
            }],
            split_automatically: true,
            check_splits: None,
            course_check_splits: "always".into(),
            pages: None,
            reason: "Add a template so GraderCraft knows the pages per student.".into(),
        }
    );
    assert!(matches!(
        scan_setup(&course, "nope"),
        Err(ScanSetupError::NotFound)
    ));
}

#[test]
fn a_generated_template_is_exact_and_refuses_a_number() {
    let (_dir, course, id) = course_with(KEY);
    template::generate_template(&course, &id, None, None).unwrap();
    let setup = scan_setup(&course, &id).unwrap();
    let version = &setup.versions[0];
    assert!(version.generated, "{version:?}");
    assert_eq!(version.template_pages, Some(1));
    assert_eq!((setup.pages, setup.reason.as_str()), (Some(1), ""));
    let update = ScanSetupUpdate {
        pages_per_student: Some(Some(BTreeMap::from([(String::new(), Some(3))]))),
        ..Default::default()
    };
    assert_eq!(
        invalid(set_scan_setup(&course, &id, &update).unwrap_err()),
        "GraderCraft made this template, so it already knows its pages per student."
    );
}

#[test]
fn an_uploaded_template_takes_the_teachers_number() {
    let (_dir, course, id) = course_with(KEY);
    template::replace_template(&course, &id, None, "m.pdf", &blank_pdf(2)).unwrap();
    let setup = scan_setup(&course, &id).unwrap();
    assert!(!setup.versions[0].generated);
    assert_eq!(
        (setup.versions[0].template_pages, setup.pages),
        (Some(2), Some(2))
    );

    let set = |count| ScanSetupUpdate {
        pages_per_student: Some(Some(BTreeMap::from([(String::new(), count)]))),
        ..Default::default()
    };
    let setup = set_scan_setup(&course, &id, &set(Some(3))).unwrap();
    assert_eq!(setup.versions[0].pages_per_student, Some(3));
    assert_eq!((setup.versions[0].pages, setup.pages), (Some(3), Some(3)));
    // The number survives a reload.
    assert_eq!(scan_setup(&course, &id).unwrap().pages, Some(3));
    let setup = set_scan_setup(&course, &id, &set(None)).unwrap();
    assert_eq!(
        (setup.versions[0].pages_per_student, setup.pages),
        (None, Some(2))
    );
}

#[test]
fn bad_changes_are_refused_with_the_reason() {
    let (_dir, course, id) = course_with(VERSIONED);
    // GraderCraft's own template would refuse every number.
    without_outlines(&course);
    let pages = |version: &str, count| ScanSetupUpdate {
        pages_per_student: Some(Some(BTreeMap::from([(version.to_string(), count)]))),
        ..Default::default()
    };
    assert_eq!(
        invalid(set_scan_setup(&course, &id, &pages("C", Some(2))).unwrap_err()),
        "This assignment has no version 'C'."
    );
    assert_eq!(
        invalid(set_scan_setup(&course, &id, &pages("A", Some(101))).unwrap_err()),
        "Enter 1 to 100 pages per student."
    );
    assert_eq!(
        invalid(set_scan_setup(&course, &id, &pages("A", Some(0))).unwrap_err()),
        "Enter 1 to 100 pages per student."
    );
    let null_pages = ScanSetupUpdate {
        pages_per_student: Some(None),
        ..Default::default()
    };
    assert_eq!(
        invalid(set_scan_setup(&course, &id, &null_pages).unwrap_err()),
        "Give the pages per student for each version."
    );
    let null_split = ScanSetupUpdate {
        split_automatically: Some(None),
        ..Default::default()
    };
    assert_eq!(
        invalid(set_scan_setup(&course, &id, &null_split).unwrap_err()),
        "Choose whether new scans split on their own."
    );
    assert!(matches!(
        set_scan_setup(&course, "nope", &null_split),
        Err(ScanSetupError::NotFound)
    ));
}

#[test]
fn the_other_choices_are_kept_and_cleared() {
    let (_dir, course, id) = course_with(KEY);
    let update = ScanSetupUpdate {
        split_automatically: Some(Some(false)),
        check_splits: Some(Some("skip_when_clean".into())),
        ..Default::default()
    };
    let setup = set_scan_setup(&course, &id, &update).unwrap();
    assert!(!setup.split_automatically);
    assert_eq!(setup.check_splits.as_deref(), Some("skip_when_clean"));
    assert_eq!(
        setup.reason,
        "Splitting on its own is turned off for this assignment."
    );
    let follow = ScanSetupUpdate {
        check_splits: Some(None),
        ..Default::default()
    };
    let setup = set_scan_setup(&course, &id, &follow).unwrap();
    assert_eq!(setup.check_splits, None);
    assert!(!setup.split_automatically);
}

#[test]
fn only_a_page_of_labels_is_a_generated_template() {
    assert!(!made_by_gradercraft(&blank_pdf(1)));
    // The sample's text was once not read, so it passed for a teacher's PDF.
    let sample = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/Assignment Template/Course Default Assignment.pdf"
    );
    assert!(made_by_gradercraft(&std::fs::read(sample).unwrap()));
    assert!(!made_by_gradercraft(b"not a pdf"));
}
