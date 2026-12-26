//! The new-assignment folder from both sides: what the teacher gets, and
//! what an assistant can and cannot do in it.

use super::*;
use crate::pdf::generate::{TemplateSpec, generate_template_pdf};

struct Place {
    dir: tempfile::TempDir,
    course: Course,
}

fn place() -> Place {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("cs1"), Some("drexler")).unwrap();
    Place { dir, course }
}

/// Fenced, as on macOS and Linux; the test of the warning says otherwise.
fn program() -> Program {
    Program::at("/apps/gradercraft").fenced(true)
}

/// A blank assignment of one page, with its title at the top.
fn blank_pdf() -> Vec<u8> {
    let spec = TemplateSpec::letter("Quiz 3");
    generate_template_pdf(&[], &spec).unwrap().pdf
}

impl Place {
    fn make(&self) -> (NewAssignmentFolder, PathBuf, Transcription) {
        let made = make(&self.course, "Quiz 3.pdf", &blank_pdf(), &program()).unwrap();
        let path = PathBuf::from(&made.path);
        let work = Transcription::around(&path).unwrap();
        (made, path, work)
    }

    /// How many pictures the course keeps.
    fn assets(&self) -> usize {
        let assets = self.course.root().join(crate::course_service::ASSETS);
        std::fs::read_dir(assets).map_or(0, Iterator::count)
    }
}

const TOP: Cut = Cut {
    x: 0.0,
    y: 0.0,
    width: 1.0,
    height: 0.25,
};

/// A key with one question that shows the pictures `srcs`.
fn key(srcs: &[&str]) -> String {
    let mut key = "---\ntitle: Quiz 3\n---\n\n- (4 points) What is shown?\n".to_string();
    if !srcs.is_empty() {
        key.push_str("  - **Image**\n");
    }
    for src in srcs {
        key.push_str(&format!("    - ![A graph]({src}){{width=60%}}\n"));
    }
    key + "\n- (2.5 points) Why?\n"
}

#[test]
fn the_folder_holds_the_pdf_and_what_the_assistant_needs() {
    let place = place();
    let (made, path, _) = place.make();
    assert_eq!(made.name, "cs1-quiz-3-ai-new-assignment");
    assert_eq!((made.title.as_str(), made.has_key), ("Quiz 3", false));
    // Beside the course, not in it.
    assert_eq!(path.parent(), place.course.root().parent());
    assert_eq!(std::fs::read(path.join(ASSIGNMENT)).unwrap(), blank_pdf());
    assert!(path.join(PICTURES).is_dir() && path.join("qa-format.md").is_file());
    let guide = std::fs::read_to_string(path.join("AGENTS.md")).unwrap();
    assert!(guide.contains("/apps/gradercraft") && !guide.contains("{og}"));
    let claude = std::fs::read_to_string(path.join("CLAUDE.md")).unwrap();
    assert_eq!(claude, "@AGENTS.md\n");
    // Fenced off from the course, like the other folders.
    let settings = std::fs::read_to_string(path.join(".claude/settings.json")).unwrap();
    assert!(settings.contains("/cs1/**"), "{settings}");

    let marker = Marker::read(&path).unwrap();
    assert_eq!(marker.kind, Kind::NewAssignment);
    let origin = marker.new_assignment.unwrap();
    assert_eq!(origin.course, place.course.root());
    assert_eq!(origin.title, "Quiz 3");
}

#[test]
fn only_a_pdf_that_can_be_read_is_taken() {
    let place = place();
    let refused = |name: &str, bytes: &[u8]| {
        make(&place.course, name, bytes, &program())
            .unwrap_err()
            .to_string()
    };
    assert!(refused("quiz.pdf", b"hello").contains("PDF"));
    assert!(refused("quiz.pdf", b"").contains("PDF"));
    assert!(refused("quiz.docx", &blank_pdf()).contains("PDF"));
    let huge = vec![0; MAX_TEMPLATE_BYTES + 1];
    assert_eq!(refused("quiz.pdf", &huge), TOO_LARGE);
    // Nothing half made is left beside the course.
    let left = std::fs::read_dir(place.dir.path()).unwrap().count();
    assert_eq!(left, 1);
}

#[test]
fn an_unfenced_assistant_needs_the_teachers_confirmation() {
    let place = place();
    let unfenced = program().fenced(false);
    let refused = make(&place.course, "a.pdf", &blank_pdf(), &unfenced).unwrap_err();
    assert!(refused.to_string().contains("Windows"));
    assert!(!list(&place.course, &unfenced).assistant_fenced);
    let confirmed = unfenced.unfenced_confirmed(true);
    assert!(make(&place.course, "a.pdf", &blank_pdf(), &confirmed).is_ok());
}

#[test]
fn a_file_name_never_leads_out_of_the_courses_parent() {
    let place = place();
    let made = make(
        &place.course,
        "../../Final: a/b\\..\\Test.PDF",
        &blank_pdf(),
        &program(),
    )
    .unwrap();
    assert_eq!(made.title, "Test");
    assert_eq!(Path::new(&made.path).parent(), place.course.root().parent());
}

#[test]
fn folders_are_listed_newest_first_and_only_this_courses_are_deleted() {
    let place = place();
    let (first, first_path, _) = place.make();
    let (second, ..) = place.make();
    assert_eq!(second.name, "cs1-quiz-3-ai-new-assignment-2");
    // Working in the first does not move it up.
    std::fs::write(first_path.join(KEY_FILE), key(&[])).unwrap();
    let listed = list(&place.course, &program());
    assert_eq!(listed.prompt, NEW_ASSIGNMENT_PROMPT);
    let names: Vec<_> = listed
        .folders
        .iter()
        .map(|one| (one.name.as_str(), one.has_key))
        .collect();
    assert_eq!(names, [(&*second.name, false), (&*first.name, true)]);

    let other = Course::create(&place.dir.path().join("cs2"), None).unwrap();
    assert!(list(&other, &program()).folders.is_empty());
    let gone = |course: &Course, name: &str| delete(course, name);
    for (course, name) in [
        (&other, first.name.as_str()),
        (&place.course, "cs1"),
        (&place.course, "../cs1"),
        (&place.course, ""),
    ] {
        assert!(matches!(
            gone(course, name).unwrap_err(),
            AssistantError::NotFound(_)
        ));
    }
    gone(&place.course, &first.name).unwrap();
    assert!(!first_path.exists() && Path::new(&second.path).exists());
    // One without its marker is no longer known to be ours.
    std::fs::remove_file(Path::new(&second.path).join(".gradercraft/assistant.json")).unwrap();
    assert!(gone(&place.course, &second.name).is_err());
    assert!(Path::new(&second.path).exists());
}

#[test]
fn a_page_is_drawn_for_the_assistant_to_look_at() {
    let place = place();
    let (_, path, _) = place.make();
    // Also from a folder inside.
    let work = Transcription::around(&path.join(PICTURES)).unwrap();
    let shown = work.show_page(1).unwrap();
    assert_eq!(shown, path.join("pages/page-1.png"));
    let picture = image::open(&shown).unwrap();
    assert!((1500..=1660).contains(&picture.height()), "{picture:?}");
    for bad in [0, 2, usize::MAX] {
        let refused = work.show_page(bad).unwrap_err().to_string();
        assert!(refused.contains("has 1 page"), "{refused}");
    }
}

#[test]
fn a_picture_is_cut_out_of_a_page() {
    let place = place();
    let (_, path, work) = place.make();
    let markdown = work.cut_picture(1, TOP, "q1-graph").unwrap();
    assert_eq!(
        markdown,
        "![Describe the picture](images/q1-graph.png){width=100%}"
    );
    let picture = image::open(path.join("images/q1-graph.png"))
        .unwrap()
        .to_rgb8();
    assert_eq!(picture.dimensions(), (2550, 825));
    // The title is in it.
    assert!(picture.pixels().any(|pixel| pixel.0[0] < 100));
    // The same name again replaces it.
    let half = Cut { width: 0.38, ..TOP };
    let markdown = work.cut_picture(1, half, "q1-graph").unwrap();
    assert!(markdown.ends_with("{width=50%}"), "{markdown}");
    let picture = image::open(path.join("images/q1-graph.png")).unwrap();
    assert_eq!(picture.width(), 969);
}

#[test]
fn a_cut_outside_the_page_or_with_a_bad_name_is_refused() {
    let place = place();
    let (_, path, work) = place.make();
    for cut in [
        Cut { x: -0.1, ..TOP },
        Cut { x: 0.5, ..TOP },
        Cut { y: 0.8, ..TOP },
        Cut { width: 0.0, ..TOP },
        Cut {
            height: -1.0,
            ..TOP
        },
        Cut { x: f64::NAN, ..TOP },
        Cut {
            width: f64::INFINITY,
            ..TOP
        },
    ] {
        let refused = work.cut_picture(1, cut, "a").unwrap_err().to_string();
        assert!(refused.contains("on the page"), "{cut:?}: {refused}");
    }
    let speck = Cut {
        width: 0.001,
        ..TOP
    };
    assert!(work.cut_picture(1, speck, "a").is_err());
    assert!(work.cut_picture(2, TOP, "a").is_err());
    let long = "a".repeat(LONGEST_NAME + 1);
    for name in [
        "../x", "a/b", "a\\b", "", ".", "a.png", "/x", "a b", "é", &long,
    ] {
        let refused = work.cut_picture(1, TOP, name).unwrap_err().to_string();
        assert!(refused.contains("Name the picture"), "{name}: {refused}");
    }
    assert_eq!(std::fs::read_dir(path.join(PICTURES)).unwrap().count(), 0);
}

#[test]
fn the_key_comes_back_with_its_pictures_in_the_course() {
    let place = place();
    let (made, path, work) = place.make();
    let missing = review(&place.course, &made.name).unwrap_err();
    assert!(missing.to_string().contains("not written"), "{missing}");

    work.cut_picture(1, TOP, "graph").unwrap();
    let text = key(&["images/graph.png", "./images/graph.png"]);
    // A mark some editors put at the start of a file is dropped.
    std::fs::write(path.join(KEY_FILE), format!("\u{feff}{text}")).unwrap();
    assert!(work.check_key(&text).ok());
    let reviewed = review(&place.course, &made.name).unwrap();
    assert_eq!(reviewed.errors, Vec::<String>::new());
    assert_eq!(reviewed.title, "Quiz 3");
    assert_eq!((reviewed.questions, reviewed.total_points), (2, 6.5));
    // Blank answers are only warned about.
    assert_eq!(reviewed.warnings.len(), 2, "{:?}", reviewed.warnings);
    let markdown = reviewed.qa_markdown.unwrap();
    assert!(markdown.starts_with("---\n") && !markdown.contains("images/"));
    let document = parse_qa_markdown(&markdown).unwrap();
    let pictures = assignments::pictures(&document);
    assert_eq!(pictures.len(), 2);
    for picture in pictures {
        assert!(crate::submissions::asset_path(&place.course, &picture.src).is_some());
    }
    // No assignment was made.
    let made: i64 = place
        .course
        .read(|db| Ok(db.query_row("SELECT count(*) FROM assignments", [], |row| row.get(0))?))
        .unwrap();
    assert_eq!(made, 0);
}

#[test]
fn a_key_with_errors_imports_nothing() {
    let place = place();
    let (made, path, work) = place.make();
    work.cut_picture(1, TOP, "graph").unwrap();
    let before = place.assets();
    std::fs::write(path.join("notes.png"), "x").unwrap();
    std::fs::write(path.join("images/fake.png"), "not a picture").unwrap();
    let sheet = key(&["images/graph.png"]).replace(
        "title: Quiz 3\n",
        "title: Quiz 3\nformula_sheet: assignment.pdf\n",
    );
    for (text, named) in [
        (
            key(&["images/graph.png", "images/gone.png"]),
            "images/gone.png",
        ),
        (
            key(&["images/graph.png", "images/fake.png"]),
            "images/fake.png",
        ),
        (key(&["images/graph.png", "notes.png"]), "notes.png"),
        (
            key(&["images/graph.png", "pages/page-1.png"]),
            "pages/page-1.png",
        ),
        (key(&["images/graph.png", "../cs1/a.png"]), "../cs1/a.png"),
        (
            key(&["images/graph.png", "images/../../a.png"]),
            "images/../../a.png",
        ),
        (key(&["images/graph.png", "/etc/a.png"]), "/etc/a.png"),
        (
            key(&["images/graph.png", "https://a.b/c.png"]),
            "https://a.b/c.png",
        ),
        (sheet, "assignment.pdf"),
        ("no key".to_string(), ""),
    ] {
        std::fs::write(path.join(KEY_FILE), &text).unwrap();
        let reviewed = review(&place.course, &made.name).unwrap();
        assert_eq!(reviewed.qa_markdown, None, "{text}");
        assert_eq!(reviewed.errors.len(), 1, "{:?}", reviewed.errors);
        assert!(reviewed.errors[0].contains(named), "{:?}", reviewed.errors);
        // The assistant is told the same by check-key.
        assert_eq!(work.check_key(&text).errors, reviewed.errors);
    }
    assert_eq!(place.assets(), before);
    std::fs::write(path.join(KEY_FILE), [0xff, 0xfe, 0x00]).unwrap();
    assert!(review(&place.course, &made.name).is_err());
    std::fs::write(path.join(KEY_FILE), vec![b'a'; MAX_KEY_BYTES + 1]).unwrap();
    let large = review(&place.course, &made.name).unwrap_err().to_string();
    assert!(large.contains("too large"), "{large}");
}

#[cfg(unix)]
#[test]
fn links_in_the_folder_are_never_followed() {
    use std::os::unix::fs::symlink;
    let place = place();
    let (made, path, work) = place.make();
    let outside = place.dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    work.cut_picture(1, TOP, "graph").unwrap();
    std::fs::copy(path.join("images/graph.png"), outside.join("secret.png")).unwrap();
    std::fs::write(outside.join("key.md"), key(&[])).unwrap();

    // A picture that is a link.
    symlink(outside.join("secret.png"), path.join("images/link.png")).unwrap();
    std::fs::write(path.join(KEY_FILE), key(&["images/link.png"])).unwrap();
    let reviewed = review(&place.course, &made.name).unwrap();
    assert!(reviewed.qa_markdown.is_none());
    assert!(reviewed.errors[0].contains("images/link.png is a link"));
    // Cutting a picture of that name replaces the link, not its target.
    let before = std::fs::read(outside.join("secret.png")).unwrap();
    let small = Cut { width: 0.1, ..TOP };
    work.cut_picture(1, small, "link").unwrap();
    assert_eq!(std::fs::read(outside.join("secret.png")).unwrap(), before);

    // The key itself.
    std::fs::remove_file(path.join(KEY_FILE)).unwrap();
    symlink(outside.join("key.md"), path.join(KEY_FILE)).unwrap();
    assert!(!list(&place.course, &program()).folders[0].has_key);
    let refused = review(&place.course, &made.name).unwrap_err().to_string();
    assert!(refused.contains("is a link"), "{refused}");
    std::fs::remove_file(path.join(KEY_FILE)).unwrap();

    // The whole pictures folder, and the PDF.
    std::fs::remove_dir_all(path.join(PICTURES)).unwrap();
    symlink(&outside, path.join(PICTURES)).unwrap();
    std::fs::write(path.join(KEY_FILE), key(&["images/secret.png"])).unwrap();
    let reviewed = review(&place.course, &made.name).unwrap();
    assert!(reviewed.errors[0].contains("is a link"));
    assert!(work.cut_picture(1, TOP, "new").is_err());
    assert!(!outside.join("new.png").exists());
    std::fs::remove_file(path.join(ASSIGNMENT)).unwrap();
    std::fs::write(outside.join("other.pdf"), blank_pdf()).unwrap();
    symlink(outside.join("other.pdf"), path.join(ASSIGNMENT)).unwrap();
    assert!(work.show_page(1).unwrap_err().to_string().contains("link"));

    // A link to a folder of ours is not listed, and so not deleted.
    let link = place.dir.path().join("cs1-x-ai-new-assignment");
    symlink(&path, &link).unwrap();
    assert_eq!(list(&place.course, &program()).folders.len(), 1);
    assert!(delete(&place.course, "cs1-x-ai-new-assignment").is_err());
    // Deleting the folder leaves what its links point to.
    delete(&place.course, &made.name).unwrap();
    assert!(!path.exists() && outside.join("secret.png").exists());
}

#[test]
fn the_page_commands_work_in_no_other_folder() {
    let place = place();
    let id = assignments::create(&place.course, &key(&[])).unwrap().id;
    let made = super::super::key_folder::make(&place.course, &id, None, &program()).unwrap();
    for folder in [Path::new(&made.path), place.dir.path()] {
        let refused = Transcription::around(folder).unwrap_err().to_string();
        assert!(refused.contains("only works in a folder"), "{refused}");
        assert!(Transcription::find(folder).is_none());
    }
    // Nor is there anything to grade in this one.
    let (_, path, _) = place.make();
    assert!(super::super::folder::Folder::open(&path).is_err());
}
