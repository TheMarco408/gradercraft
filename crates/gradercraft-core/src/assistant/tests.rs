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

/// The program the tests make folders for, on a system where the assistant
/// is fenced: on Windows it is not, and every folder would first need the
/// teacher's confirmation. The test of that warning says unfenced itself.
fn program() -> Program {
    Program::at("/apps/Grader Craft/gradercraft").fenced(true)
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

/// `path` as the settings written on this system spell it: in the Unix
/// style on Windows (`C:\Users` becomes `/c/Users`), as it is elsewhere.
fn as_the_settings_spell(path: &Path) -> String {
    claude_path(&path.to_string_lossy(), cfg!(windows))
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
    // The program is quoted as the system's own terminal quotes it.
    let typed = if cfg!(windows) {
        "\"/apps/Grader Craft/gradercraft\""
    } else {
        "'/apps/Grader Craft/gradercraft'"
    };
    assert!(guide.contains(typed) && guide.contains("Quiz 1"), "{typed}");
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
fn the_folder_settings_keep_the_assistant_off_the_local_server() {
    let place = place();
    place.paper("Ann Leeson", "20451133", ["because", "so"]);
    let home = place.dir.path().join("server home");
    let serving = program().serving(&home);
    let made = copies::make(&place.course, &place.id, &MakeCopy::default(), &serving).unwrap();
    let key = key_folder::make(&place.course, &place.id, None, &serving).unwrap();
    for folder in [&made.path, &key.path] {
        let text =
            std::fs::read_to_string(Path::new(folder).join(".claude/settings.json")).unwrap();
        let settings: serde_json::Value = serde_json::from_str(&text).unwrap();
        let deny: Vec<&str> = settings["permissions"]["deny"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|rule| rule.as_str())
            .collect();
        let home = as_the_settings_spell(&home);
        let fenced = format!("//{}/**", home.trim_start_matches('/'));
        for rule in [
            "WebFetch(domain:127.0.0.1)".to_string(),
            "WebFetch(domain:localhost)".to_string(),
            format!("Read({fenced})"),
            format!("Edit({fenced})"),
        ] {
            assert!(deny.contains(&rule.as_str()), "{rule} in {deny:?}");
        }
        // The usual server folder is fenced too.
        let usual = crate::home::resolve_data_home();
        let usual = as_the_settings_spell(&usual);
        assert!(
            deny.iter()
                .any(|rule| rule.contains(usual.trim_start_matches('/')))
        );
        let sandbox = &settings["sandbox"];
        assert_eq!(sandbox["enabled"], true);
        assert_eq!(
            sandbox["network"]["deniedDomains"],
            serde_json::json!(["127.0.0.1", "localhost", "0.0.0.0", "[::1]", "127.1"])
        );
        assert_eq!(sandbox["network"]["allowLocalBinding"], false);
        // No command outside the sandbox, and no start without it; on
        // Windows, which has no sandbox, both are left out.
        if cfg!(windows) {
            assert_eq!(sandbox["failIfUnavailable"], serde_json::Value::Null);
            assert_eq!(sandbox["allowUnsandboxedCommands"], serde_json::Value::Null);
        } else {
            assert_eq!(sandbox["failIfUnavailable"], true);
            assert_eq!(sandbox["allowUnsandboxedCommands"], false);
        }
        // No host at all, without asking.
        assert!(deny.contains(&"WebFetch(domain:*)"));
        for host in ["0.0.0.0", "[::1]", "127.1"] {
            assert!(deny.contains(&format!("WebFetch(domain:{host})").as_str()));
        }
        let deny_read = sandbox["filesystem"]["denyRead"].as_array().unwrap();
        assert!(deny_read.contains(&serde_json::json!(home)));
        assert!(deny_read.contains(&serde_json::json!(usual)));
        // Its own settings are not its to change.
        assert!(deny.contains(&"Edit(/.claude/**)"));
        let deny_write = sandbox["filesystem"]["denyWrite"].as_array().unwrap();
        assert!(deny_write.contains(&serde_json::json!("./.claude")));
        assert!(deny_write.contains(&serde_json::json!(home)));
        // The desktop app's web data.
        let web_data = format!("Read({}/**)", desktop_web_data(std::env::consts::OS)[0]);
        assert!(deny.contains(&web_data.as_str()), "{web_data}");
    }
}

#[test]
fn the_server_secrets_are_denied_even_when_the_home_holds_the_folder() {
    let place = place();
    place.paper("Ann Leeson", "20451133", ["because", "so"]);
    // A server home that holds the course, and so the copies beside it.
    let home = place.dir.path().to_path_buf();
    let serving = program().serving(&home);
    let made = copies::make(&place.course, &place.id, &MakeCopy::default(), &serving).unwrap();
    assert!(lies_in(Path::new(&made.path), &home), "{}", made.path);
    let text =
        std::fs::read_to_string(Path::new(&made.path).join(".claude/settings.json")).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&text).unwrap();
    let deny: Vec<&str> = settings["permissions"]["deny"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|rule| rule.as_str())
        .collect();
    // The home as a whole is not fenced: the assistant works inside it.
    for spelling in [home.clone(), std::fs::canonicalize(&home).unwrap()] {
        let whole = format!(
            "Read(//{}/**)",
            as_the_settings_spell(&spelling).trim_start_matches('/')
        );
        assert!(!deny.contains(&whole.as_str()), "{whole}");
        // Its secrets are, by exact path, as written and as resolved.
        for name in ["secrets.json", "sign-in.json", "registry.sqlite3"] {
            let file = as_the_settings_spell(&spelling.join(name));
            let rule = format!("Read(//{})", file.trim_start_matches('/'));
            assert!(deny.contains(&rule.as_str()), "{rule} in {deny:?}");
            let deny_read = settings["sandbox"]["filesystem"]["denyRead"]
                .as_array()
                .unwrap();
            assert!(deny_read.contains(&serde_json::json!(file)), "{file}");
        }
    }
}

#[test]
fn a_folder_inside_a_home_is_told_apart_after_resolving() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("copy")).unwrap();
    assert!(lies_in(&home.join("copy"), &home));
    assert!(lies_in(&home.join("copy").join("..").join("copy"), &home));
    assert!(!lies_in(dir.path(), &home));
    #[cfg(unix)]
    {
        // Through a link to the home.
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&home, &link).unwrap();
        assert!(lies_in(&link.join("copy"), &home));
        assert!(lies_in(&home.join("copy"), &link));
    }
}

#[test]
fn windows_paths_are_written_in_unix_style() {
    assert_eq!(
        claude_path(r"C:\Users\Ann Lee\.gradercraft", true),
        "/c/Users/Ann Lee/.gradercraft"
    );
    assert_eq!(claude_path(r"\\?\D:\Courses\cs1", true), "/d/Courses/cs1");
    assert_eq!(claude_path("e:/x", true), "/e/x");
    assert_eq!(claude_path(r"C:\", true), "/c/");
    // Elsewhere a path is left as it is.
    assert_eq!(claude_path("/Users/ann/cs1", false), "/Users/ann/cs1");
    assert_eq!(claude_path(r"C:\Users", false), r"C:\Users");
}

#[test]
fn the_settings_on_windows_use_its_paths_and_leave_the_sandbox_switches_out() {
    let fence = Fence {
        folders: vec![r"C:\Users\ann\GraderCraft\cs1".into()],
        files: vec![r"C:\Users\ann\.gradercraft\secrets.json".into()],
        from_home: desktop_web_data("windows"),
        windows: true,
    };
    let settings = settings_json("gradercraft", &fence);
    let deny: Vec<&str> = settings["permissions"]["deny"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|rule| rule.as_str())
        .collect();
    for rule in [
        "Read(//c/Users/ann/GraderCraft/cs1/**)",
        "Edit(//c/Users/ann/GraderCraft/cs1/**)",
        "Read(//c/Users/ann/.gradercraft/secrets.json)",
        "Read(~/AppData/Local/org.gradercraft.desktop/**)",
        "WebFetch(domain:*)",
    ] {
        assert!(deny.contains(&rule), "{rule} in {deny:?}");
    }
    assert!(
        !deny
            .iter()
            .any(|rule| rule.contains('\\') || rule.contains("C:"))
    );
    // No sandbox on Windows: these would stop the assistant altogether.
    let sandbox = &settings["sandbox"];
    assert_eq!(sandbox["failIfUnavailable"], serde_json::Value::Null);
    assert_eq!(sandbox["allowUnsandboxedCommands"], serde_json::Value::Null);
    // Elsewhere they are on.
    let elsewhere = settings_json(
        "gradercraft",
        &Fence {
            windows: false,
            ..fence
        },
    );
    assert_eq!(elsewhere["sandbox"]["failIfUnavailable"], true);
    assert_eq!(elsewhere["sandbox"]["allowUnsandboxedCommands"], false);
}

#[test]
fn the_desktop_web_data_is_named_for_each_system() {
    let mac = desktop_web_data("macos");
    assert!(mac.contains(&"~/Library/WebKit/org.gradercraft.desktop".to_string()));
    assert!(mac.contains(&"~/Library/HTTPStorages/org.gradercraft.desktop".to_string()));
    let windows = desktop_web_data("windows");
    assert!(windows.contains(&"~/AppData/Local/org.gradercraft.desktop".to_string()));
    let linux = desktop_web_data("linux");
    assert!(linux.contains(&"~/.local/share/org.gradercraft.desktop".to_string()));
}

#[test]
fn the_assistant_is_fenced_everywhere_but_windows() {
    assert!(is_fenced_on("macos") && is_fenced_on("linux"));
    assert!(!is_fenced_on("windows"));
    assert!(check_fence(true, false).is_ok());
    assert!(check_fence(false, true).is_ok());
    let refused = check_fence(false, false).unwrap_err().to_string();
    assert!(
        refused.contains("Windows") && refused.contains("Confirm"),
        "{refused}"
    );
}

#[test]
fn no_folder_is_made_where_the_assistant_is_not_fenced_unless_confirmed() {
    let place = place();
    place.paper("Ann Leeson", "20451133", ["because", "so"]);
    let unfenced = program().fenced(false);
    let shown = copies::overview(&place.course, &place.id, &unfenced).unwrap();
    assert!(!shown.assistant_fenced);
    let refused = copies::make(&place.course, &place.id, &MakeCopy::default(), &unfenced);
    assert!(refused.unwrap_err().to_string().contains("Windows"));
    assert!(key_folder::make(&place.course, &place.id, None, &unfenced).is_err());
    let shown = copies::overview(&place.course, &place.id, &unfenced).unwrap();
    assert!(shown.copies.is_empty() && shown.key_folders.is_empty());
    // Confirmed: made.
    let confirmed = unfenced.unfenced_confirmed(true);
    copies::make(&place.course, &place.id, &MakeCopy::default(), &confirmed).unwrap();
    key_folder::make(&place.course, &place.id, None, &confirmed).unwrap();
    assert!(
        copies::overview(&place.course, &place.id, &program())
            .unwrap()
            .assistant_fenced
    );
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

/// A copy with one fixable suggestion waiting, and a file outside the copy
/// that a link could point to.
#[cfg(unix)]
fn copy_with_a_suggestion() -> (Place, copies::CopyInfo, Folder, PathBuf) {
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
    let outside = place.dir.path().join("outside.txt");
    std::fs::write(&outside, "precious").unwrap();
    (place, made, folder, outside)
}

#[cfg(unix)]
#[test]
fn accepting_replaces_a_link_in_place_of_qa_md_instead_of_following_it() {
    let (place, made, folder, outside) = copy_with_a_suggestion();
    let qa = folder.root().join(KEY_FILE);
    std::fs::remove_file(&qa).unwrap();
    std::os::unix::fs::symlink(&outside, &qa).unwrap();
    copies::accept(&place.course, &place.id, &made.name, "s1").unwrap();
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "precious");
    // The link is gone and a plain file holds the new key.
    assert!(!std::fs::symlink_metadata(&qa).unwrap().is_symlink());
    assert!(std::fs::read_to_string(&qa).unwrap().contains("thus"));
}

#[cfg(unix)]
#[test]
fn deciding_replaces_a_link_in_place_of_decisions_json_instead_of_following_it() {
    let (place, made, folder, outside) = copy_with_a_suggestion();
    let decisions = folder.hidden("decisions.json");
    let _ = std::fs::remove_file(&decisions);
    std::os::unix::fs::symlink(&outside, &decisions).unwrap();
    copies::dismiss(&place.course, &place.id, &made.name, "s1").unwrap();
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "precious");
    assert!(!std::fs::symlink_metadata(&decisions).unwrap().is_symlink());
    assert_eq!(folder.suggestions()[0].decision, "dismissed");
}

/// Moves the copy's hidden folder somewhere else and leaves a link in its
/// place, as an assistant could. The suggestions stay readable through the
/// link, so a refusal can only come from the link check. Returns where the
/// folder now really is.
#[cfg(unix)]
fn link_the_hidden_folder(place: &Place, folder: &Folder) -> PathBuf {
    let elsewhere = place.dir.path().join("elsewhere");
    let hidden = folder.root().join(HIDDEN);
    std::fs::rename(&hidden, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &hidden).unwrap();
    elsewhere
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_hidden_folder_is_refused_and_nothing_is_written_outside() {
    let (place, made, folder, outside) = copy_with_a_suggestion();
    let elsewhere = link_the_hidden_folder(&place, &folder);
    let before: Vec<_> = std::fs::read_dir(&elsewhere)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    let refused = copies::dismiss(&place.course, &place.id, &made.name, "s1").unwrap_err();
    assert!(refused.to_string().contains("is a link"), "{refused}");
    let after: Vec<_> = std::fs::read_dir(&elsewhere)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(before, after);
    assert!(!elsewhere.join("decisions.json").exists());
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "precious");
}

#[cfg(unix)]
#[test]
fn accepting_with_a_link_in_place_of_the_hidden_folder_leaves_the_key_alone() {
    let (place, made, folder, _outside) = copy_with_a_suggestion();
    let key = assignments::source(&place.course, &place.id).unwrap();
    let elsewhere = link_the_hidden_folder(&place, &folder);
    let refused = copies::accept(&place.course, &place.id, &made.name, "s1").unwrap_err();
    assert!(refused.to_string().contains("is a link"), "{refused}");
    // Refused before anything changed: the course's key and the decisions.
    assert_eq!(assignments::source(&place.course, &place.id).unwrap(), key);
    assert!(!elsewhere.join("decisions.json").exists());
}

#[test]
fn a_choice_question_without_a_correct_choice_waits_for_the_teacher() {
    let mut place = place();
    let key = KEY.replace(
        "- (4 points) Why?\n  - **Correct**\n    - because\n",
        "- (4 points) Why?\n  - **Choices**\n    - A) x\n    - B) y\n",
    );
    place.id = assignments::create(&place.course, &key).unwrap().id;
    let paper = place.paper("Ann Leeson", "20451133", ["A", ""]);
    assert_eq!(
        copies::overview(&place.course, &place.id, &program())
            .unwrap()
            .unanswered,
        1
    );
    let (_, folder) = place.copy(&MakeCopy::default());
    let task = folder.task(&task_of(&folder, "q1", "A")).unwrap();
    assert_eq!(task.status, TaskStatus::Waiting);
    let shown = task.to_json();
    assert_eq!(shown["correct_answers"], serde_json::json!([]));
    assert!(
        shown["notes"]
            .to_string()
            .contains("has not chosen the correct choice")
    );
    // Not counted as work left, and refused when graded all the same.
    assert_eq!(folder.progress().unwrap().open, 1);
    let refused = folder
        .grade(&task.id, &["Incorrect".into()], 0.9, "", "")
        .unwrap_err();
    assert!(
        refused.to_string().contains("no correct choice"),
        "{refused}"
    );
    // A grade that reaches the course another way is refused there too.
    let work = submissions::AgentGrades {
        actor: "agent:copy".into(),
        grades: vec![submissions::AgentGrade {
            submission_id: paper,
            question_id: "q1".into(),
            rubric_labels: vec!["Incorrect".into()],
            score_mode: ScoreMode::Rubric,
            points_awarded: None,
            analysis: String::new(),
        }],
        readings: vec![],
    };
    let done = submissions::merge_agent_work(&place.course, &place.id, &work).unwrap();
    assert_eq!(done.outcomes[0].outcome, submissions::GradeOutcome::Refused);
    assert_eq!(place.answer(paper, "q1").points_awarded, None);
}
