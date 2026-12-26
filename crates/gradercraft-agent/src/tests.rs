use super::*;
use clap::Parser;
use gradercraft_core::assignments;
use gradercraft_core::assistant::copies::{self, MakeCopy};
use gradercraft_core::assistant::{Program, new_assignment};
use gradercraft_core::course::Course;
use gradercraft_core::pdf::RenderedPage;
use gradercraft_core::pdf::generate::{TemplateSpec, generate_template_pdf};
use gradercraft_core::submissions::{SubmissionDocument, SubmissionQuestion, publish};
use gradercraft_core::template::add_asset;

const KEY: &str = "---\ntitle: Quiz\n---\n\n- (4 points) Why?\n  - **Correct**\n    - because\n  - **Rubric**\n    - Correct (+0)\n    - Partially Correct (-2)\n    - Incorrect (-4)\n";

/// A copy with one answer, a blank picture.
fn copy() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("cs1"), Some("teacher")).unwrap();
    let id = assignments::create(&course, KEY).unwrap().id;
    let blank = RenderedPage {
        width: 120,
        height: 60,
        rgb: vec![255; 120 * 60 * 3],
    };
    let picture = add_asset(&course, &blank.to_png().unwrap(), "png").unwrap();
    let paper = SubmissionDocument {
        student_name: "Ann Leeson".into(),
        questions: vec![SubmissionQuestion {
            question_id: "q1".into(),
            response_image_path: Some(picture),
            ..SubmissionQuestion::default()
        }],
        ..SubmissionDocument::default()
    };
    publish(&course, &id, paper, &Default::default(), "1").unwrap();
    // Fenced, as on macOS and Linux: on Windows the folder would otherwise
    // wait for the teacher's confirmation, which these tests do not exercise.
    let program = Program::this().fenced(true);
    let made = copies::make(&course, &id, &MakeCopy::default(), &program).unwrap();
    (dir, made.path.into())
}

#[derive(Parser)]
struct Line {
    #[command(subcommand)]
    command: AgentCommand,
}

/// What a command prints, run in `folder`.
fn say(folder: &Path, args: &[&str]) -> anyhow::Result<String> {
    let line = Line::try_parse_from([&["agent"], args].concat())?;
    let mut out = Vec::new();
    run_in(folder, line.command, &mut out)?;
    Ok(String::from_utf8(out)?)
}

#[test]
fn an_assistant_grades_from_the_command_line() {
    let (_dir, folder) = copy();
    let tasks: Value = serde_json::from_str(&say(&folder, &["tasks", "--json"]).unwrap()).unwrap();
    let task = tasks[0]["id"].as_str().unwrap();
    let picture = tasks[0]["response_image"].as_str().unwrap();
    assert!(folder.join(picture).is_file());
    // From a folder inside the copy too.
    let inside = folder.join("answers");
    assert!(
        say(&inside, &["status"])
            .unwrap()
            .contains("Still to grade: 1")
    );

    say(&folder, &["transcribe", task, "--text", "be cause"]).unwrap();
    assert!(say(&folder, &["show", task]).unwrap().contains("be cause"));
    let grade = [
        "grade",
        task,
        "--rubric",
        "Partially Correct",
        "--comment",
        "- close",
    ];
    let said = say(&folder, &grade).unwrap();
    assert!(said.contains("(2 points)"), "{said}");
    assert!(
        say(&folder, &["tasks"])
            .unwrap()
            .contains("Nothing is left")
    );
    let wrong = say(&folder, &["grade", task, "--rubric", "Great"]).unwrap_err();
    assert!(wrong.to_string().contains("not a rubric option"));

    let partial = ["--partial", "Off by one=-2", "--partial", "No base case=-2"];
    let suggest = [
        "suggest",
        "q1",
        "--kind",
        "rubric",
        "--message",
        "Two mistakes",
    ];
    say(&folder, &[&suggest[..], &partial].concat()).unwrap();
    assert!(
        say(&folder, &["suggestions"])
            .unwrap()
            .contains("waiting: Two mistakes")
    );
    assert!(say(&folder, &["check-key", "qa.md"]).is_ok());

    std::fs::write(folder.join("results.jsonl"), "{}\n").unwrap();
    assert!(say(&folder, &["record", "results.jsonl"]).is_err());
    let outside = folder.parent().unwrap();
    let refused = say(outside, &["status"]).unwrap_err().to_string();
    assert!(refused.contains("not a copy"), "{refused}");
}

#[test]
fn the_same_work_is_done_through_mcp() {
    let (_dir, folder) = copy();
    let call = |id: u32, name: &str, arguments: Value| {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
               "params": {"name": name, "arguments": arguments}})
    };
    let task = Folder::open(&folder).unwrap().tasks().unwrap()[0]
        .id
        .clone();
    let messages = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-03-26", "clientInfo": {"name": "chat"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        call(3, "show_task", json!({"task": task})),
        call(
            4,
            "grade",
            json!({"task": task, "rubric": ["Correct"], "confidence": 0.9, "comment": "fits"}),
        ),
        call(5, "grade", json!({"task": task, "rubric": ["Great"]})),
        call(6, "status", Value::Null),
        call(7, "read_file", json!({"path": "/etc/hosts"})),
        json!({"jsonrpc": "2.0", "id": 8, "method": "nope"}),
    ];
    let mut input: String = messages.iter().map(|m| format!("{m}\n")).collect();
    input.push_str("not json\n");
    let mut output = Vec::new();
    mcp::serve(
        Folder::open(&folder).unwrap(),
        input.as_bytes(),
        &mut output,
    )
    .unwrap();
    let replies: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 9);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(replies[1]["result"]["tools"].as_array().unwrap().len(), 8);
    let shown = replies[2]["result"]["content"].as_array().unwrap();
    assert_eq!(shown.last().unwrap()["mimeType"], "image/png");
    // Nothing the assistant is shown says where the folder is.
    assert!(!replies[2].to_string().contains("cs1"));
    assert_eq!(replies[3]["result"]["isError"], false);
    assert_eq!(replies[4]["result"]["isError"], true);
    let status = replies[5]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(status.contains("\"suggested_by_you\": 1"), "{status}");
    assert_eq!(replies[6]["error"]["code"], -32602);
    assert_eq!(replies[7]["error"]["code"], -32601);
    assert_eq!(replies[8]["error"]["code"], -32700);
    let graded = Folder::open(&folder)
        .unwrap()
        .task(&task)
        .unwrap()
        .to_json();
    assert_eq!(
        (&graded["points"], &graded["status"]),
        (&json!(4.0), &json!("suggested"))
    );
}

#[test]
fn an_assistant_copies_a_pdf_from_the_command_line() {
    let dir = tempfile::tempdir().unwrap();
    let course = Course::create(&dir.path().join("cs1"), Some("teacher")).unwrap();
    let pdf = generate_template_pdf(&[], &TemplateSpec::letter("Quiz"))
        .unwrap()
        .pdf;
    let program = Program::this().fenced(true);
    let made = new_assignment::make(&course, "quiz.pdf", &pdf, &program).unwrap();
    let folder = PathBuf::from(made.path);

    let shown = say(&folder, &["show-page", "1"]).unwrap();
    assert!(Path::new(shown.trim_end()).is_file(), "{shown}");
    assert!(say(&folder, &["show-page", "9"]).is_err());
    let cut = ["cut-picture", "1", "0.1", "0", "0.5", "0.2", "graph"];
    let said = say(&folder, &cut).unwrap();
    assert!(said.contains("](images/graph.png){width=66%}"), "{said}");
    // A negative number is a number, refused in words the assistant can use.
    let off = ["cut-picture", "1", "-0.1", "0", "0.5", "0.2", "graph"];
    let refused = say(&folder, &off).unwrap_err().to_string();
    assert!(refused.contains("on the page"), "{refused}");
    for name in ["../x", "a/b"] {
        let bad = ["cut-picture", "1", "0", "0", "0.5", "0.2", name];
        assert!(say(&folder, &bad).is_err(), "{name}");
    }

    // What cut-picture prints is put into the key as it is.
    let key = format!("---\ntitle: Quiz\n---\n\n- (1 point) What is this?\n{said}");
    std::fs::write(folder.join("qa.md"), &key).unwrap();
    assert!(say(&folder, &["check-key", "qa.md"]).is_ok());
    // Here a missing picture is an error too.
    std::fs::remove_file(folder.join("images/graph.png")).unwrap();
    assert!(say(&folder, &["check-key", "qa.md"]).is_err());
}

#[test]
fn a_grading_copy_has_no_pdf_to_look_at() {
    let (_dir, folder) = copy();
    let cut = ["cut-picture", "1", "0", "0", "1", "1", "graph"];
    for command in [&["show-page", "1"][..], &cut] {
        let refused = say(&folder, command).unwrap_err().to_string();
        assert!(refused.contains("only works in a folder"), "{refused}");
    }
    assert!(!folder.join("images/graph.png").exists());
}
