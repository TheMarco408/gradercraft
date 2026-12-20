use super::copies::{self, MakeCopy};
use super::folder::{Folder, TaskStatus};
use super::suggestions::{Fix, PartialCredit, SuggestionKind};
use super::*;
use crate::assignments;
use crate::course::Course;
use crate::pdf::RenderedPage;
use crate::submissions::{
    self, Answer, GradeEdit, ScoreMode, SubmissionDocument, SubmissionQuestion, change_requests,
    publish, save_grade,
};
use crate::template::add_asset;
use std::collections::HashMap;

const KEY: &str = "---\ntitle: Quiz 1\n---\n\n- (4 points) Why?\n  - **Correct**\n    - because\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct (-2)\n    - Incorrect (-4)\n\n- (6 points) How?\n  - **Correct**\n    - so\n";

struct Place {
    dir: tempfile::TempDir,
    course: Course,
    id: String,
}

fn program() -> Program {
    Program::at("/apps/Grader Craft/gradercraft")
}

fn place() -> Place {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("cs1"), Some("drexler")).unwrap();
    let id = assignments::create(&course, KEY).unwrap().id;
    Place { dir, course, id }
}

impl Place {
    /// A paper with these answers to q1, q2; a picture where there is no text.
    fn paper(&self, name: &str, sid: &str, answers: [&str; 2]) -> i64 {
        let blank = RenderedPage {
            width: 120,
            height: 60,
            rgb: vec![255; 120 * 60 * 3],
        };
        let picture = add_asset(&self.course, &blank.to_png().unwrap(), "png").unwrap();
        let questions = ["q1", "q2"].iter().zip(answers);
        let paper = SubmissionDocument {
            student_name: name.into(),
            student_id: sid.into(),
            questions: questions
                .map(|(question, text)| SubmissionQuestion {
                    question_id: (*question).into(),
                    response_text: text.into(),
                    response_image_path: text.is_empty().then(|| picture.clone()),
                    ..SubmissionQuestion::default()
                })
                .collect(),
            ..SubmissionDocument::default()
        };
        publish(&self.course, &self.id, paper, &HashMap::new(), name).unwrap();
        self.course
            .submissions(&self.id)
            .unwrap()
            .iter()
            .map(|paper| paper.id)
            .max()
            .unwrap()
    }

    fn answer(&self, paper: i64, question: &str) -> Answer {
        submissions::answer(&self.course, &self.id, paper, question).unwrap()
    }

    fn grade(&self, paper: i64, question: &str, label: &str) {
        let now = self.answer(paper, question);
        let edit = GradeEdit {
            request_id: uuid::Uuid::new_v4(),
            expected_context_revision: now.context_revision,
            expected_revision: now.revision,
            rubric_labels: vec![label.into()],
            analysis: String::new(),
            score_mode: ScoreMode::Rubric,
            points_awarded: None,
            confirm_assigned: false,
        };
        save_grade(&self.course, &self.id, paper, question, &edit, None).unwrap();
    }

    fn copy(&self, asked: &MakeCopy) -> (copies::CopyInfo, Folder) {
        let made = copies::make(&self.course, &self.id, asked, &program()).unwrap();
        let folder = Folder::open(Path::new(&made.path)).unwrap();
        (made, folder)
    }
}

/// Every file of a folder as text, and its name.
fn everything(folder: &Path) -> String {
    let mut all = String::new();
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        all.push_str(&path.to_string_lossy());
        if path.is_dir() {
            all.push_str(&everything(&path));
        } else {
            all.push_str(&String::from_utf8_lossy(&std::fs::read(&path).unwrap()));
        }
    }
    all
}

fn task_of(folder: &Folder, question: &str, text: &str) -> String {
    let tasks = folder.tasks().unwrap();
    let found = tasks
        .iter()
        .find(|task| task.question.id == question && task.text == text);
    found.unwrap().id.clone()
}

#[test]
fn a_copy_holds_the_open_answers_and_nothing_about_the_students() {
    let place = place();
    let ann = place.paper(
        "Ann Leeson",
        "20451133",
        ["because, Ann Leeson 20451133", ""],
    );
    place.paper("Bob Murray", "20459999", ["dunno", "thus"]);
    place.grade(ann, "q1", "Correct");

    let (made, folder) = place.copy(&MakeCopy::default());
    assert_eq!((made.students, made.ungraded), (2, 3));
    assert!(!made.finished && made.size_bytes > 0);
    // Beside the course, not in it.
    assert!(Path::new(&made.path).starts_with(copies::output_dir(&place.course)));

    let all = everything(folder.root());
    for private in ["Leeson", "Murray", "20451133", "20459999", "drexler"] {
        assert!(!all.contains(private), "{private}");
    }
    let guide = std::fs::read_to_string(folder.root().join("AGENTS.md")).unwrap();
    assert!(guide.contains("'/apps/Grader Craft/gradercraft'") && guide.contains("Quiz 1"));
    assert!(!guide.contains("{og}") && !guide.contains("{students}"));
    let settings = std::fs::read_to_string(folder.root().join(".claude/settings.json")).unwrap();
    assert!(settings.contains("/cs1/**"));
    let setup = &made.mcp_setup;
    assert!(setup.contains("\"mcpServers\"") && setup.contains(&made.path));

    // With the graded ones as examples, names are taken out of them too.
    let all = MakeCopy {
        with_graded: true,
        ..MakeCopy::default()
    };
    let (second, folder) = place.copy(&all);
    assert_ne!(second.name, made.name);
    assert!(!everything(folder.root()).contains("Leeson"));
    let tasks = folder.tasks().unwrap();
    let graded = tasks.iter().find(|task| task.status == TaskStatus::Graded);
    assert!(graded.unwrap().text.contains("[name removed]"));
    let refused = folder.grade(&graded.unwrap().id, &["Incorrect".into()], 1.0, "", "");
    assert!(refused.unwrap_err().to_string().contains("already graded"));
}

#[test]
fn a_grade_is_checked_against_the_rubric() {
    let place = place();
    place.paper("Ann Leeson", "20451133", ["because", "so"]);
    let (_, folder) = place.copy(&MakeCopy::default());
    let task = task_of(&folder, "q1", "because");
    let grade = |labels: &[&str], confidence| {
        let labels: Vec<String> = labels.iter().map(|l| l.to_string()).collect();
        folder
            .grade(&task, &labels, confidence, "half  right", "opus")
            .map_err(|e| e.to_string())
    };
    assert!(grade(&["Great"], 0.9).unwrap_err().contains("\"Correct\""));
    assert!(grade(&[], 0.9).is_err() && grade(&["Correct"], 1.5).is_err());
    let both = grade(&["Correct", "Incorrect"], 0.9).unwrap_err();
    assert!(both.contains("Pick one"), "{both}");
    let given = grade(&["partially correct"], 0.85).unwrap();
    assert_eq!(given.points, 2.0);
    assert_eq!(given.analysis(), "[AI · 85% · opus (agent)] half right");
    assert!(
        folder
            .grade("og-0/q1", &["Correct".into()], 1.0, "", "")
            .is_err()
    );

    let other = task_of(&folder, "q2", "so");
    let results = format!(
        "{{\"task\": \"{other}\", \"transcription\": \"sooo\", \"rubric\": \"Correct\"}}\nnot json\n"
    );
    let done = folder.record(&results, "chat");
    assert_eq!(done[0].done, Ok("transcription, 6 points".into()));
    assert_eq!((done[1].line, done[1].done.is_err()), (2, true));
    assert_eq!(folder.task(&other).unwrap().text, "sooo");
    assert_eq!(folder.progress().unwrap().suggested, 2);
}

#[test]
fn merging_fills_in_what_nobody_graded_and_asks_about_the_rest() {
    let place = place();
    let ann = place.paper("Ann Leeson", "20451133", ["because", ""]);
    let bob = place.paper("Bob Murray", "20459999", ["dunno", "thus"]);
    let (made, folder) = place.copy(&MakeCopy::default());
    let one = |task: &str, label: &str| {
        folder
            .grade(task, &[label.into()], 0.9, "seen", "opus")
            .unwrap();
    };
    let preview = || copies::merge_preview(&place.course, &place.id, &made.name).unwrap();
    let merge = || copies::merge(&place.course, &place.id, &made.name).unwrap();
    assert!(preview().lines[0].starts_with("Nothing to merge"));

    let unread = task_of(&folder, "q2", "");
    folder.transcribe(&unread, "so it is").unwrap();
    one(&unread, "Correct");
    one(&task_of(&folder, "q1", "because"), "Correct");
    one(&task_of(&folder, "q1", "dunno"), "Incorrect");
    // Meanwhile the teacher graded one of them and typed nothing.
    place.grade(bob, "q1", "Partially Correct");

    let planned = preview();
    assert_eq!(
        (planned.grades, planned.requests, planned.readings),
        (3, 1, 1)
    );
    assert!(
        planned
            .lines
            .iter()
            .any(|line| line.contains("Ann Leeson · q1: Correct"))
    );
    let merged = merge();
    assert_eq!((merged.grades, merged.requests, merged.readings), (2, 1, 1));
    assert!(!merged.copy_deleted);

    let read = place.answer(ann, "q2");
    assert_eq!(read.response_text, "so it is");
    assert_eq!(read.response_source.as_deref(), Some("vision-model"));
    assert_eq!(read.points_awarded, Some(6.0));
    assert_eq!(read.analysis, "[AI · 90% · opus (agent)] seen");
    assert_eq!(place.answer(bob, "q1").points_awarded, Some(2.0));
    let waiting = change_requests(&place.course, &place.id).unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].requested_by, format!("agent:{}", made.name));
    assert_eq!(waiting[0].graded_by, "drexler");

    // Nothing twice; its own grade it may still change.
    assert!(preview().lines[0].starts_with("Nothing to merge"));
    one(&unread, "Incorrect");
    assert_eq!((preview().grades, preview().requests), (1, 0));
    merge();
    assert_eq!(place.answer(ann, "q2").points_awarded, Some(0.0));

    // The last one done, the copy goes.
    one(&task_of(&folder, "q2", "thus"), "Correct");
    let merged = merge();
    assert!(merged.copy_deleted && merged.freed_bytes > 0);
    assert!(!Path::new(&made.path).exists());
    let gone = copies::merge(&place.course, &place.id, &made.name).unwrap_err();
    assert!(matches!(gone, AssistantError::NotFound(_)));
    let left = copies::leftovers(&place.course, &place.id).unwrap();
    assert!(left.all_graded && left.copies == 0);
}

#[test]
fn a_reading_by_a_person_is_kept() {
    let place = place();
    let ann = place.paper("Ann Leeson", "20451133", ["typed by hand", "so"]);
    let (made, folder) = place.copy(&MakeCopy::default());
    let task = task_of(&folder, "q1", "typed by hand");
    folder.transcribe(&task, "something else").unwrap();
    let merged = copies::merge(&place.course, &place.id, &made.name).unwrap();
    assert_eq!(merged.readings, 0);
    assert!(merged.lines[1].contains("not needed"), "{:?}", merged.lines);
    assert_eq!(place.answer(ann, "q1").response_text, "typed by hand");
}

#[test]
fn a_rubric_copy_drafts_partial_credit_for_the_teacher_to_accept() {
    let place = place();
    let ann = place.paper("Ann Leeson", "20451133", ["because", "so"]);
    place.grade(ann, "q2", "Correct");
    let asked = MakeCopy {
        purpose: Purpose::Rubrics,
        ..MakeCopy::default()
    };
    let (made, folder) = place.copy(&asked);
    // The grades people gave are not in it.
    let tasks = folder.tasks().unwrap();
    assert!(tasks.iter().all(|task| task.status == TaskStatus::Open));
    let refused = folder.grade(&tasks[0].id, &["Correct".into()], 1.0, "", "");
    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("drafting rubrics")
    );

    let partial = |points: f64| Fix {
        kind: SuggestionKind::Rubric,
        question: "q2".into(),
        message: "Two mistakes keep coming back".into(),
        partial: vec![
            "Off by one=-2".parse::<PartialCredit>().unwrap(),
            PartialCredit {
                label: "No base case".into(),
                points,
            },
        ],
        ..Fix::default()
    };
    let wrong = folder.suggest(partial(3.0)).unwrap_err().to_string();
    assert!(wrong.contains("would not be valid"), "{wrong}");
    let made_one = folder.suggest(partial(-4.0)).unwrap();
    assert_eq!(
        made_one.fix,
        "partial credit: Off by one (-2); No base case (-4)"
    );
    assert!(made_one.fixable && !made_one.decided());
    let unknown = Fix {
        question: "q9".into(),
        message: "?".into(),
        ..Fix::default()
    };
    assert!(folder.suggest(unknown).is_err());

    assert!(!folder.suggestions()[0].decided());
    copies::dismiss(&place.course, &place.id, &made.name, "s1").unwrap();
    assert_eq!(folder.suggestions()[0].decision, "dismissed");
    assert!(copies::dismiss(&place.course, &place.id, &made.name, "s1").is_err());
}

#[test]
fn an_accepted_fix_changes_only_its_question_in_the_key() {
    let place = place();
    place.paper("Ann Leeson", "20451133", ["because", "so"]);
    let (made, folder) = place.copy(&MakeCopy::default());
    let fix = Fix {
        kind: SuggestionKind::Answer,
        question: "q2".into(),
        message: "thus is as right".into(),
        correct: vec!["so".into(), "thus".into()],
        ..Fix::default()
    };
    folder.suggest(fix).unwrap();
    let done = copies::accept(&place.course, &place.id, &made.name, "s1").unwrap();
    assert_eq!(done.lines, ["q2 now accepts so; thus."]);
    let key = assignments::source(&place.course, &place.id).unwrap();
    let (before, _) = KEY.split_once("- (6 points)").unwrap();
    assert!(
        key.starts_with(before) && key.ends_with("    - so\n    - thus\n"),
        "{key}"
    );
    assert_eq!(folder.key_text().unwrap(), key);
    assert!(copies::accept(&place.course, &place.id, &made.name, "s1").is_err());
}

#[test]
fn only_copies_of_this_assignment_are_deleted() {
    let place = place();
    place.paper("Ann Leeson", "20451133", ["because", "so"]);
    let (one, _) = place.copy(&MakeCopy::default());
    let (two, _) = place.copy(&MakeCopy::default());
    let beside = Path::new(&one.path).with_file_name("notes.txt");
    std::fs::write(&beside, "mine").unwrap();
    // One that is no longer what it was is left alone.
    std::fs::write(
        Path::new(&two.path).join(".gradercraft/assistant.json"),
        "{}",
    )
    .unwrap();
    let overview = copies::overview(&place.course, &place.id, &program()).unwrap();
    assert_eq!((overview.copies.len(), overview.submission_count), (1, 1));
    assert_eq!(overview.rubric_gaps, 2);
    let done = copies::delete_all(&place.course, &place.id).unwrap();
    assert_eq!(done.deleted, 1);
    assert!(beside.exists() && Path::new(&two.path).exists());
    assert!(!Path::new(&one.path).exists());
}

#[test]
fn a_key_that_names_a_student_is_not_given_away() {
    let place = place();
    let named = KEY.replace("Why?", "Why, says Ann Leeson?");
    let id = assignments::create(&place.course, &named).unwrap().id;
    let place = Place { id, ..place };
    place.paper("Ann Leeson", "20451133", ["because", "so"]);
    let refused = copies::make(&place.course, &place.id, &MakeCopy::default(), &program());
    assert!(refused.unwrap_err().to_string().contains("student's name"));
    assert!(key_folder::make(&place.course, &place.id, None, &program()).is_err());
    // Nothing half made is left.
    let left: Vec<_> = std::fs::read_dir(place.dir.path())
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(left.len(), 1, "{left:?}");
}

#[test]
fn the_assistants_key_is_reviewed_or_stored() {
    let place = place();
    let empty = KEY.replace("  - **Correct**\n    - so\n", "");
    let id = assignments::create(&place.course, &empty).unwrap().id;
    let place = Place { id, ..place };
    let (course, id) = (&place.course, place.id.as_str());
    let not_pdf = key_folder::make(course, id, Some(b"hello"), &program());
    assert!(not_pdf.unwrap_err().to_string().contains("not a PDF"));
    let pdf = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/Assignment Template/Assignment Template.pdf"
    ));
    if let Ok(pdf) = pdf {
        let by_hand = key_folder::make(course, id, Some(&pdf), &program()).unwrap();
        let guide = std::fs::read_to_string(Path::new(&by_hand.path).join("AGENTS.md")).unwrap();
        assert!(guide.contains("filled-in-assignment.pdf") && !guide.contains("{task}"));
        assert!(
            Path::new(&by_hand.path)
                .join("filled-in-assignment.pdf")
                .exists()
        );
    }

    let made = key_folder::make(course, id, None, &program()).unwrap();
    let file = Path::new(&made.path).join(KEY_FILE);
    std::fs::write(&file, KEY).unwrap();
    let review = key_folder::review(course, id, &made.name).unwrap();
    let rows = serde_json::to_value(&review).unwrap()["rows"].clone();
    assert_eq!(rows[1]["status"], "new", "{rows}");
    assert_eq!(assignments::source(course, id).unwrap(), empty);

    // The teacher changed the key meanwhile: only on purpose.
    let changed = empty.replace("Why?", "Why not?");
    crate::answer_key::replace_key(course, id, &changed, &empty, None).unwrap();
    let refused = key_folder::adopt(course, id, &made.name, false).unwrap_err();
    assert!(refused.to_string().contains("changed since"));
    let done = key_folder::adopt(course, id, &made.name, true).unwrap();
    assert!(done.lines[0].starts_with("Stored"), "{:?}", done.lines);
    assert_eq!(assignments::source(course, id).unwrap(), KEY);
    let again = key_folder::adopt(course, id, &made.name, false).unwrap();
    assert!(again.lines[0].contains("already has"));

    std::fs::write(&file, "no key").unwrap();
    assert!(key_folder::adopt(course, id, &made.name, false).is_err());
    std::fs::remove_file(&file).unwrap();
    let missing = key_folder::review(course, id, &made.name).unwrap_err();
    assert!(missing.to_string().contains("not written"));
    assert!(matches!(
        key_folder::review(course, id, "other").unwrap_err(),
        AssistantError::NotFound(_)
    ));
}
