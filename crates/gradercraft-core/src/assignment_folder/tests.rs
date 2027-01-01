//! Tests of the downloaded assignment folder: what it holds, that it never
//! overwrites, and that another course can rebuild the assignment from it.

use super::*;
use crate::folder_intake::{Kind, create_from_key, review_folder_key, scan_folder};
use crate::formula_sheets::add_formula_sheet;
use crate::pdf::generate::{TemplateSpec, generate_template_pdf};
use crate::question_images::add_question_image;
use crate::roster::{StudentDetails, add_student};
use crate::template::{generate_template, replace_template};
use image::{ImageFormat, Rgb, RgbImage};

/// A picture that is kept as a PNG, or as a JPEG when `photo`.
fn picture(course: &Course, shade: u8, photo: bool) -> String {
    let image = RgbImage::from_fn(120, 60, |x, y| {
        if photo {
            Rgb([(x * 7 % 256) as u8, (y * 13 % 256) as u8, shade])
        } else {
            Rgb([shade, 0, 0])
        }
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png).unwrap();
    add_question_image(course, &bytes.into_inner(), "p.png")
        .unwrap()
        .src
}

/// An answer key with everything a folder has to carry: two versions, rubric
/// groups, question, heading and instructions pictures, a formula sheet and
/// extra pages.
fn full_key(course: &Course) -> String {
    let question = picture(course, 40, false);
    let photo = picture(course, 90, true);
    let heading = picture(course, 200, false);
    let beside = picture(course, 120, false);
    let spec = TemplateSpec {
        extra_pages: 1,
        ..TemplateSpec::letter("Formulas")
    };
    let sheet = generate_template_pdf(&[], &spec).unwrap().pdf;
    let sheet = add_formula_sheet(course, &sheet, "f.pdf").unwrap().src;
    format!(
        "---\ntitle: Quiz 3: Loops?\nheading_image: ![Crest]({heading})\ninstructions_image: ![]({beside}){{place=left}}\nformula_sheet: {sheet}\nblank_pages: 2\n---\n\n## Version A\n\n- (10 points) Sort a list.\n  - **Image**\n    - ![List]({question}){{width=40%}}\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct\n      - **Group** Syntax\n        - Missing semicolon (-1)\n      - **Group** Logic (pick one)\n        - Barely started (-3)\n    - Incorrect (-10)\n\n## Version B\n\n- (10 points) Sort it again.\n  - **Image**\n    - ![Photo]({photo})\n  - **Answer**\n    - 2\n"
    )
}

fn course(folder: &Path) -> Course {
    Course::create(folder, Some("t")).unwrap()
}

/// An assignment made from `key`, with a template for each of its versions.
fn made(course: &Course, key: &str) -> String {
    let made = assignments::create(course, key).unwrap();
    for version in outline_versions(&parse_qa_markdown(key).unwrap()) {
        generate_template(course, &made.id, Some(&version), None).unwrap();
    }
    made.id
}

#[test]
fn a_folder_rebuilds_the_assignment_in_another_course() {
    let home = tempfile::tempdir().unwrap();
    let first = course(&home.path().join("first"));
    let key = full_key(&first);
    let id = made(&first, &key);
    add_student(
        &first,
        &StudentDetails {
            sid: "998877".into(),
            first_name: "Ada".into(),
            last_name: "Lovelace".into(),
            email: None,
        },
    )
    .unwrap();

    let collected = collect(&first, &id, true).unwrap();
    assert_eq!(collected.problems, Vec::<String>::new());
    let out = home.path().join("Documents");
    std::fs::create_dir(&out).unwrap();
    let folder = write_into(&out, &collected).unwrap();
    assert_eq!(folder, out.join("Quiz 3 Loops"));
    let names: Vec<&str> = collected.files.keys().map(String::as_str).collect();
    let assets = names.iter().filter(|n| n.starts_with("assets/")).count();
    assert_eq!(assets, 5, "{names:?}");
    for name in [
        "README.txt",
        "answer-key.md",
        "assignment version A.pdf",
        "assignment version B.pdf",
    ] {
        assert!(folder.join(name).is_file(), "{name}");
    }
    // Nothing about students, and no path of this computer.
    for (name, bytes) in &collected.files {
        let text = String::from_utf8_lossy(bytes);
        assert!(
            !text.contains("Lovelace") && !text.contains("998877"),
            "{name}"
        );
        assert!(!text.contains(home.path().to_str().unwrap()), "{name}");
    }

    let found = scan_folder(&folder).unwrap().files;
    let kinds: Vec<_> = found
        .iter()
        .map(|f| (f.name.as_str(), f.kind, f.version.as_deref()))
        .collect();
    assert!(
        kinds.contains(&("assignment version A.pdf", Kind::Blank, Some("A"))),
        "{kinds:?}"
    );
    assert!(
        kinds.contains(&("assignment version B.pdf", Kind::Blank, Some("B"))),
        "{kinds:?}"
    );
    assert!(
        kinds.contains(&("answer-key.md", Kind::AnswerKey, None)),
        "{kinds:?}"
    );
    assert!(kinds.contains(&("README.txt", Kind::Other, None)));
    // The formula sheet comes with the key: it is not offered on its own.
    assert!(
        found.iter().all(|f| !f.name.starts_with("assets/")),
        "{kinds:?}"
    );

    let second = course(&home.path().join("second"));
    let again = create_from_key(&second, &folder, "answer-key.md").unwrap();
    assert_eq!(again.picture_problems, Vec::<String>::new());
    for version in ["A", "B"] {
        let pdf = std::fs::read(folder.join(template_name(version))).unwrap();
        replace_template(&second, &again.id, Some(version), "assignment.pdf", &pdf).unwrap();
    }
    assert_eq!(assignments::source(&second, &again.id).unwrap(), key);
    let rebuilt = collect(&second, &again.id, true).unwrap();
    assert_eq!(rebuilt.files, collected.files);
}

#[test]
fn the_blank_pdf_is_optional_and_made_when_there_is_no_template() {
    let home = tempfile::tempdir().unwrap();
    let course = course(&home.path().join("course"));
    let key = "---\ntitle: Quiz\n---\n\n- (1 point) Q\n  - **Answer**\n    - 2\n";
    let id = assignments::create(&course, key).unwrap().id;

    // Without a template the PDF is made, and the assignment is not changed.
    course
        .write(|db| Ok(db.execute("DELETE FROM outlines", [])?))
        .unwrap();
    let with = collect(&course, &id, true).unwrap();
    assert_eq!(with.problems, Vec::<String>::new());
    assert!(with.files["assignment.pdf"].starts_with(b"%PDF"));
    let outline = crate::outline::assignment_outline(&course, &id, None).unwrap();
    assert!(outline.versions_with_template.is_empty());

    let without = collect(&course, &id, false).unwrap();
    assert!(!without.files.contains_key("assignment.pdf"));
    assert_eq!(without.problems, Vec::<String>::new());
    let readme = String::from_utf8(without.files[README_FILE].clone()).unwrap();
    assert!(!readme.contains("PDF"), "{readme}");

    // The teacher's own PDF goes in as it is.
    let own = generate_template_pdf(&[], &TemplateSpec::letter("Mine"))
        .unwrap()
        .pdf;
    replace_template(&course, &id, None, "mine.pdf", &own).unwrap();
    let files = collect(&course, &id, true).unwrap().files;
    assert_eq!(files["assignment.pdf"], own);
}

#[test]
fn a_template_missing_on_disk_is_reported_not_replaced() {
    let home = tempfile::tempdir().unwrap();
    let course = course(&home.path().join("course"));
    let key = "---\ntitle: Quiz\n---\n\n- (1 point) Q\n";
    let id = made(&course, key);
    let (template, _) = crate::template::stored_outline(&course, &id, "")
        .unwrap()
        .unwrap();
    std::fs::remove_file(asset_path(&course, &template).unwrap()).unwrap();
    let files = collect(&course, &id, true).unwrap();
    assert!(!files.files.contains_key("assignment.pdf"));
    assert_eq!(files.problems.len(), 1, "{:?}", files.problems);
}

#[test]
fn import_answers_takes_the_folder_with_its_pictures() {
    let home = tempfile::tempdir().unwrap();
    let first = course(&home.path().join("first"));
    let key = full_key(&first);
    let id = assignments::create(&first, &key).unwrap().id;
    let folder = write_into(home.path(), &collect(&first, &id, true).unwrap()).unwrap();

    let second = course(&home.path().join("second"));
    let empty = assignments::create(&second, "---\ntitle: New\n---\n").unwrap();
    let review = review_folder_key(&second, &empty.id, &folder).unwrap();
    assert_eq!(review.problems, Vec::<String>::new());
    assert_eq!(review.create.unwrap().markdown, key);
    // Every file the key names; the first course also has its printed PDFs.
    let named: Vec<&str> = crate::next_term::ASSET
        .find_iter(&key)
        .map(|found| found.as_str())
        .collect();
    assert!(named.len() >= 4, "{named:?}");
    for src in named {
        assert!(asset_path(&second, src).is_ok(), "{src}");
    }

    // With questions of its own only answers change, so nothing is copied.
    let third = course(&home.path().join("third"));
    let other = assignments::create(
        &third,
        "---\ntitle: New\n---\n\n## Version A\n\n- (10 points) Q\n\n## Version B\n\n- (10 points) Q\n",
    )
    .unwrap();
    let assets = || {
        let folder = std::fs::read_dir(third.root().join(".gradercraft/assets")).unwrap();
        let mut names: Vec<_> = folder.map(|file| file.unwrap().file_name()).collect();
        names.sort();
        names
    };
    // Only the PDFs printed for its two versions.
    let before = assets();
    assert_eq!(before.len(), 2);
    let review = review_folder_key(&third, &other.id, &folder).unwrap();
    assert!(review.create.is_none() && review.rows.len() == 2);
    assert_eq!(assets(), before);
}

#[test]
fn an_existing_folder_is_never_touched() {
    let home = tempfile::tempdir().unwrap();
    let course = course(&home.path().join("course"));
    let id = assignments::create(&course, "---\ntitle: Quiz\n---\n\n- (1 point) Q\n")
        .unwrap()
        .id;
    let files = collect(&course, &id, true).unwrap();
    let out = home.path().join("out");
    // An empty folder, and a file, both keep their names.
    std::fs::create_dir_all(out.join("Quiz")).unwrap();
    std::fs::write(out.join("Quiz 2"), "mine").unwrap();
    assert_eq!(write_into(&out, &files).unwrap(), out.join("Quiz 3"));
    assert_eq!(write_into(&out, &files).unwrap(), out.join("Quiz 4"));
    assert_eq!(std::fs::read(out.join("Quiz 2")).unwrap(), b"mine");
    assert_eq!(std::fs::read_dir(out.join("Quiz")).unwrap().count(), 0);
    // No half-written folder is left, and a missing place writes nothing.
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 4);
    assert!(write_into(&home.path().join("nowhere"), &files).is_err());
    assert!(!home.path().join("nowhere").exists());
}

#[test]
fn a_failure_leaves_nothing_behind() {
    let out = tempfile::tempdir().unwrap();
    let files = AssignmentFiles {
        name: "Quiz".into(),
        // The second file needs the first one to be a folder.
        files: BTreeMap::from([("a".into(), vec![1]), ("a/b".into(), vec![2])]),
        problems: Vec::new(),
    };
    assert!(write_into(out.path(), &files).is_err());
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
}

#[test]
fn a_missing_picture_is_named_and_the_rest_is_kept() {
    let home = tempfile::tempdir().unwrap();
    let course = course(&home.path().join("course"));
    let kept = picture(&course, 10, false);
    let key = format!(
        "---\ntitle: Quiz\nformula_sheet: assets/gone.pdf\n---\n\n- (1 point) Q\n  - **Image**\n    - ![Graph](assets/gone.png)\n    - ![]({kept})\n"
    );
    let id = assignments::create(&course, &key).unwrap().id;
    let files = collect(&course, &id, true).unwrap();
    assert_eq!(
        files.problems,
        [
            "A picture of question 1 (Graph) is missing and was not included.",
            "The formula sheet is missing and was not included.",
            // The PDF is made from the same key, so it cannot be made either.
            "The blank assignment PDF is missing or could not be made, and was not included.",
        ]
    );
    assert!(files.files.contains_key(&kept));
    let readme = String::from_utf8(files.files[README_FILE].clone()).unwrap();
    assert!(readme.contains("Not included:\r\n- A picture of question 1"));
}

#[test]
fn titles_become_names_every_system_accepts() {
    for (title, name) in [
        ("Quiz 3: \"Loops\"?", "Quiz 3 Loops"),
        ("../../etc/passwd", "etc passwd"),
        ("a\\b|c<d>e*f", "a b c d e f"),
        ("  Midterm. . ", "Midterm"),
        (".hidden", "hidden"),
        ("CON", "CON_"),
        ("lpt1.final", "lpt1_.final"),
        ("Console", "Console"),
        ("...", "Assignment"),
        ("\u{7}\n", "Assignment"),
    ] {
        assert_eq!(safe_name(title), name, "{title}");
    }
    assert_eq!(safe_name(&"a".repeat(500)).len(), MAX_NAME_CHARS);
    let long = safe_name(&"é漢".repeat(300));
    assert!(long.len() <= MAX_NAME_BYTES && long.starts_with("é漢"));
}

#[test]
fn a_key_that_leads_out_of_the_folder_brings_nothing() {
    let home = tempfile::tempdir().unwrap();
    let course = course(&home.path().join("course"));
    let folder = home.path().join("Quiz");
    std::fs::create_dir(&folder).unwrap();
    RgbImage::new(5, 5)
        .save(home.path().join("outside.png"))
        .unwrap();
    std::fs::write(
        folder.join(KEY_FILE),
        "- (1 point) Q\n  - **Image**\n    - ![](link.png)\n  - **Answer**\n    - 2\n",
    )
    .unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(home.path().join("outside.png"), folder.join("link.png")).unwrap();
    let empty = assignments::create(&course, "---\ntitle: New\n---\n").unwrap();
    let review = review_folder_key(&course, &empty.id, &folder).unwrap();
    assert_eq!(
        review.problems,
        ["Picture link.png: That file is not in the folder."]
    );
    // A `..` path is refused by the key's own rules.
    std::fs::write(
        folder.join(KEY_FILE),
        "- (1 point) Q\n  - **Image**\n    - ![](../outside.png)\n  - **Answer**\n    - 2\n",
    )
    .unwrap();
    assert!(review_folder_key(&course, &empty.id, &folder).is_err());
    // And a key that is itself a link out is not read.
    #[cfg(unix)]
    {
        let secret = home.path().join("secret.md");
        std::fs::write(&secret, "- (1 point) Secret\n").unwrap();
        std::fs::remove_file(folder.join(KEY_FILE)).unwrap();
        std::os::unix::fs::symlink(secret, folder.join(KEY_FILE)).unwrap();
        let refused = review_folder_key(&course, &empty.id, &folder).unwrap_err();
        assert!(refused.to_string().contains("no answer key"), "{refused}");
    }
}

#[test]
fn a_whole_key_can_be_applied_to_a_blank_pdf_without_questions() {
    let home = tempfile::tempdir().unwrap();
    let course = course(&home.path().join("course"));
    let spec = TemplateSpec::letter("Blank");
    let pdf = generate_template_pdf(&[], &spec).unwrap().pdf;
    let made = crate::template::create_from_template(&course, "Quiz 4", "b.pdf", &pdf).unwrap();
    let before = assignments::source(&course, &made.id).unwrap();
    let key = "---\ntitle: Quiz 4\n---\n\n- (1 point) Q\n  - **Answer**\n    - 2\n";
    assignments::update(&course, &made.id, key, &before, None).unwrap();
    // Once it has a question, adding one still needs the question editor.
    let more = format!("{key}\n- (1 point) R\n");
    assert!(assignments::update(&course, &made.id, &more, key, None).is_err());
}
