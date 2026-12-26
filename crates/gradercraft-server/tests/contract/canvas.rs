//! Canvas: the gradebook file, the connection, sending and importing. The
//! Canvas here is a stand-in; nothing reaches the network.

use super::*;
use gradercraft_core::canvas::client::{CanvasBody, CanvasReply, CanvasRequest, CanvasWeb};
use gradercraft_core::course::Course;
use gradercraft_core::submissions::{SubmissionDocument, SubmissionQuestion, publish};
use serde_json::json;
use std::io::Write;

/// Accepts only the token `good`, and knows every student but 404.
pub struct FakeCanvas;

impl CanvasWeb for FakeCanvas {
    fn send(&self, asked: &CanvasRequest) -> Result<CanvasReply, String> {
        let path = asked
            .url
            .strip_prefix("https://school.test")
            .ok_or("no such host")?;
        let (status, body) = if asked.token.as_deref() != Some("good") {
            (401, json!({}))
        } else if path == "/api/v1/users/self" {
            (200, json!({ "id": 1, "name": "Prof. Ada" }))
        } else if asked.method == "PUT" {
            assert!(matches!(asked.body, CanvasBody::Form(_)));
            if path.ends_with("sis_user_id:404") {
                (404, json!({}))
            } else {
                (200, json!({}))
            }
        } else if path.contains("/assignments") {
            (
                200,
                json!([{ "id": 70, "name": "Quiz 1", "points_possible": 2.0 }]),
            )
        } else {
            (
                200,
                json!([{ "id": 7, "name": "Data", "course_code": "CS" }]),
            )
        };
        Ok(CanvasReply {
            status,
            body: body.to_string(),
            ..CanvasReply::default()
        })
    }
}

/// A graded paper (or not, without points) of the one-question [`QUIZ`].
fn graded(folder: &std::path::Path, one: &str, sid: &str, points: Option<f64>) {
    let paper = SubmissionDocument {
        student_name: format!("Student {sid}"),
        student_id: sid.into(),
        questions: vec![SubmissionQuestion {
            question_id: "q1".into(),
            points_awarded: points,
            ..SubmissionQuestion::default()
        }],
        ..SubmissionDocument::default()
    };
    let course = Course::open(folder).unwrap();
    let id = one.rsplit('/').next().unwrap();
    publish(&course, id, paper, &Default::default(), &format!("s-{sid}")).unwrap();
}

#[tokio::test]
async fn grades_fill_a_gradebook_export() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    graded(&folder, &one, "1001", Some(1.5));
    graded(&folder, &one, "1002", None);

    let (status, shown) = call(&scratch, "GET", &format!("{one}/canvas/grades"), None).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(keys(&shown), schema_keys("CanvasGradesPreview"));
    assert_eq!(keys(&shown["grades"][0]), schema_keys("CanvasGradeRow"));
    assert_eq!(
        (&shown["ready"], &shown["curved"]),
        (&json!(1), &json!(false))
    );
    assert_eq!(shown["grades"][0]["total"], 1.5);
    assert_eq!(shown["grades"][1]["status"], "ungraded");
    assert_eq!(shown["ai_unconfirmed"], 0);
    let (_, all) = call(
        &scratch,
        "GET",
        &format!("{one}/canvas/grades?partial=true"),
        None,
    )
    .await;
    assert_eq!(all["ready"], 2);
    for (query, kind) in [
        ("partial=x", "bool_parsing"),
        ("course_id=x", "int_parsing"),
    ] {
        let uri = format!("{one}/canvas/grades?{query}");
        let (status, refused) = call(&scratch, "GET", &uri, None).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["detail"][0]["type"], kind);
    }

    let export = "Student,ID,SIS User ID,Section,Quiz 1 (70)\n\"L, Ada\",1,1001,A,\n";
    let send = async |rest: &str, body: &[u8]| {
        let uri = format!("{one}/canvas/gradebook{rest}");
        call_raw(&scratch, "POST", &uri, "text/csv", body.to_vec()).await
    };
    let (status, columns) = send("/columns", export.as_bytes()).await;
    assert_eq!(status, StatusCode::OK, "{columns}");
    assert_eq!(
        columns,
        json!([{ "heading": "Quiz 1 (70)", "title": "Quiz 1", "canvas_id": "70" }])
    );
    let (status, filled) = send("?column=Quiz%201%20(70)", export.as_bytes()).await;
    assert_eq!(status, StatusCode::OK, "{filled}");
    assert_eq!(keys(&filled), schema_keys("GradebookResult"));
    assert!(filled["csv"].as_str().unwrap().contains("1,1001,A,1.5"));
    assert_eq!(filled["filled"], 1);

    let (status, refused) = send("?column=x", b"Name\nAda\n").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        refused["detail"]
            .as_str()
            .unwrap()
            .contains("gradebook export")
    );
    assert_eq!(
        send("/columns", b"\xff\xfe").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        send("", export.as_bytes()).await.1["detail"][0]["type"],
        "missing"
    );
    let (status, _) = call(
        &scratch,
        "GET",
        &one.replace(one.rsplit('/').next().unwrap(), "none/canvas/grades"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_ai_score_nobody_confirmed_is_counted_and_held_back() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    let paper = SubmissionDocument {
        student_name: "Student 1001".into(),
        student_id: "1001".into(),
        questions: vec![SubmissionQuestion {
            question_id: "q1".into(),
            points_awarded: Some(2.0),
            analysis: "[AI · 99% · some-model] Full marks.".into(),
            ..SubmissionQuestion::default()
        }],
        ..SubmissionDocument::default()
    };
    let course = Course::open(&folder).unwrap();
    let id = one.rsplit('/').next().unwrap();
    publish(&course, id, paper, &Default::default(), "s-1001").unwrap();

    let uri = format!("{one}/canvas/grades?partial=true");
    let (status, shown) = call(&scratch, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(keys(&shown), schema_keys("CanvasGradesPreview"));
    assert_eq!(
        (&shown["ready"], &shown["ai_unconfirmed"]),
        (&json!(0), &json!(1))
    );
    assert_eq!(shown["grades"][0]["status"], "ai-unconfirmed");
}

#[tokio::test]
async fn grades_are_sent_once_to_a_connected_canvas() {
    let scratch = Scratch::new(None);
    let (base, one, folder) = assignment_with(&scratch, QUIZ).await;
    for sid in ["1001", "404"] {
        graded(&folder, &one, sid, Some(2.0));
    }
    let canvas = format!("{base}/canvas");
    let post = format!("{one}/canvas/post");
    let input = |more: Value| {
        let mut body = json!({ "course_id": 7, "assignment_id": 70, "confirm_send": true });
        body.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        Some(body)
    };

    let (status, before) = call(&scratch, "GET", &canvas, None).await;
    assert_eq!(status, StatusCode::OK, "{before}");
    assert_eq!(keys(&before), schema_keys("CanvasStatus"));
    assert_eq!(
        before,
        json!({ "base_url": "", "token_saved": false, "can_configure": true })
    );
    let (status, refused) = call(&scratch, "POST", &post, input(json!({}))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(refused["detail"].as_str().unwrap().contains("isn't set up"));
    assert_eq!(
        call(&scratch, "GET", &post, None).await,
        (StatusCode::OK, Value::Null)
    );
    let (status, _) = call(&scratch, "GET", &format!("{canvas}/courses"), None).await;
    assert_eq!(status, StatusCode::CONFLICT);

    for (body, status) in [
        (
            json!({ "base_url": "school.test", "token": "bad" }),
            StatusCode::CONFLICT,
        ),
        (
            json!({ "base_url": "http://school.test", "token": "good" }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "base_url": "school.test", "token": ["sec-ret"] }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "base_url": "school.test", "token": "" }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (found, refused) = call(&scratch, "PUT", &canvas, Some(body)).await;
        assert_eq!(found, status, "{refused}");
        assert!(!refused.to_string().contains("sec-ret"));
    }
    let good = json!({ "base_url": "school.test/courses/7", "token": "good" });
    let (status, connected) = call(&scratch, "PUT", &canvas, Some(good)).await;
    assert_eq!(status, StatusCode::OK, "{connected}");
    assert_eq!(keys(&connected), schema_keys("CanvasConnected"));
    assert_eq!(connected["account"], "Prof. Ada");
    assert_eq!(connected["status"]["base_url"], "https://school.test");

    let (_, courses) = call(&scratch, "GET", &format!("{canvas}/courses"), None).await;
    assert_eq!(keys(&courses[0]), schema_keys("CanvasCourseInfo"));
    let (_, found) = call(
        &scratch,
        "GET",
        &format!("{canvas}/courses/7/assignments"),
        None,
    )
    .await;
    assert_eq!(keys(&found[0]), schema_keys("CanvasAssignmentInfo"));
    let (status, _) = call(
        &scratch,
        "GET",
        &format!("{canvas}/courses/x/assignments"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, _) = call(
        &scratch,
        "POST",
        &post,
        input(json!({ "confirm_send": false })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let finished = async |more: Value| {
        let (status, job) = call(&scratch, "POST", &post, input(more)).await;
        assert_eq!(status, StatusCode::OK, "{job}");
        assert_eq!(keys(&job), schema_keys("CanvasPostJob"));
        until(&scratch, &post, |job| job["status"] == "done").await
    };
    let counts =
        |job: &Value| ["posted", "skipped_unchanged"].map(|name| job[name].as_u64().unwrap());
    let first = finished(json!({})).await;
    assert_eq!(counts(&first), [1, 0], "{first}");
    assert_eq!(
        keys(&first["failures"][0]),
        schema_keys("CanvasPostFailure")
    );
    assert_eq!(first["failures"][0]["student"], "Student 404");
    // Canvas has it: skipped, unless asked for. The failure is tried again.
    let again = finished(json!({})).await;
    assert_eq!(counts(&again), [0, 1]);
    assert_eq!(again["failures"].as_array().unwrap().len(), 1);
    assert_eq!(
        counts(&finished(json!({ "resend_unchanged": true })).await),
        [1, 0]
    );
    // A feedback PDF that is not there yet holds that student back.
    let attached = finished(json!({ "attach_feedback": true })).await;
    assert_eq!(counts(&attached), [0, 0]);
    let sent = format!("{one}/canvas/grades?course_id=7&canvas_assignment_id=70");
    let (_, shown) = call(&scratch, "GET", &sent, None).await;
    assert_eq!(
        (&shown["already_sent"], &shown["grades"][1]["sent"]),
        (&json!(1), &json!("no"))
    );

    let (status, _) = call(&scratch, "POST", &format!("{post}/cancel"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&scratch, "DELETE", &canvas, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, after) = call(&scratch, "GET", &canvas, None).await;
    assert_eq!(after["token_saved"], false);
}

#[tokio::test]
async fn a_submissions_download_becomes_named_papers() {
    let scratch = Scratch::new(None);
    let (base, one, folder) = assignment_with(&scratch, PRINT_KEY).await;
    without_outline(&folder, &one);
    let import = format!("{one}/canvas/import");
    let upload =
        async |bytes: Vec<u8>| call_raw(&scratch, "POST", &import, "application/zip", bytes).await;
    let (status, refused) = upload(vec![]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    let (status, _) = call(&scratch, "POST", &format!("{one}/template/generate"), None).await;
    assert_eq!(status, StatusCode::OK);
    for (first, last, sid) in [("Ada", "Lovelace", "1001"), ("Grace", "Hopper", "1002")] {
        let student = json!({ "first_name": first, "last_name": last, "sid": sid, "email": null });
        let (status, made) = call(
            &scratch,
            "POST",
            &format!("{base}/roster/students"),
            Some(student),
        )
        .await;
        assert!(status.is_success(), "{made}");
    }
    let (status, pdf) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        &format!("{one}/pdf"),
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let turned = gradercraft_core::pdf::rotate_page(&pdf, 0, 180).unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("lovelaceada_late_111_900_quiz.pdf", &pdf[..]),
        ("hoppergracem_222_901_quiz.pdf", &turned[..]),
        ("coxbob_333_902_quiz.docx", b"x"),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    let zip = zip.finish().unwrap().into_inner();

    assert_eq!(
        call(&scratch, "GET", &import, None).await,
        (StatusCode::OK, Value::Null)
    );
    let (status, job) = upload(zip.clone()).await;
    assert_eq!(status, StatusCode::OK, "{job}");
    assert_eq!(keys(&job), schema_keys("CanvasImportJob"));
    let done = async || {
        until(&scratch, &import, |job| {
            job["status"] == "done" || job["status"] == "failed"
        })
        .await
    };
    let job = done().await;
    assert_eq!(job["status"], "done", "{job}");
    assert_eq!(
        keys(&job["students"][0]),
        schema_keys("CanvasImportStudent")
    );
    assert_eq!(
        job["students"][0],
        json!({ "canvas_name": "lovelaceada", "student_name": "Ada Lovelace", "late": true,
                "outcome": "queued", "reason": "" })
    );
    assert_eq!(job["students"][1]["outcome"], "unmatched");
    assert!(
        job["students"][1]["reason"]
            .as_str()
            .unwrap()
            .contains("Grace Hopper")
    );
    assert!(
        job["skipped_files"][0]
            .as_str()
            .unwrap()
            .contains("a Word file")
    );

    let papers = until(&scratch, &format!("{one}/submissions"), |papers| {
        papers.as_array().is_some_and(|papers| papers.len() == 2)
    })
    .await;
    assert!(
        papers
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["student_id"] == "1001")
    );

    // The name fits, but a person says so before a grade goes out.
    let grades = format!("{one}/canvas/grades?partial=true");
    let status_of = |shown: &Value| {
        let rows = shown["grades"].as_array().unwrap();
        let row = rows.iter().find(|row| row["student_id"] == "1001");
        row.unwrap()["status"].clone()
    };
    let (_, shown) = call(&scratch, "GET", &grades, None).await;
    assert_eq!(status_of(&shown), "unconfirmed", "{shown}");
    let papers = papers.as_array().unwrap();
    let ada = papers.iter().find(|p| p["student_id"] == "1001").unwrap();
    assert_eq!(ada["match_percent"], 100.0);
    // Canvas put `_late_` in Ada's file name only, so only her paper is marked.
    assert_eq!(ada["late"], true);
    let other = papers.iter().find(|p| p["student_id"] != "1001").unwrap();
    assert_eq!(other["late"], false);
    let (status, _) = call(
        &scratch,
        "PUT",
        &format!("{one}/submissions/{}/student", ada["id"]),
        Some(json!({ "student_name": "Ada Lovelace", "student_id": "1001" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, shown) = call(&scratch, "GET", &grades, None).await;
    assert_eq!(status_of(&shown), "ready", "{shown}");

    // Again: everything is there already.
    let (status, _) = upload(zip).await;
    assert_eq!(status, StatusCode::OK);
    let job = done().await;
    for student in job["students"].as_array().unwrap() {
        assert_eq!(student["outcome"], "skipped", "{job}");
    }
    let (status, _) = call(&scratch, "DELETE", &import, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(call(&scratch, "GET", &import, None).await.1, Value::Null);

    upload(b"not a zip".to_vec()).await;
    let job = done().await;
    assert_eq!(job["status"], "failed");
    // No zip is left behind.
    let left = std::fs::read_dir(scratch_folder(&scratch, &base).join(".gradercraft"))
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".canvas-")
        })
        .count();
    assert_eq!(left, 0);
}

fn scratch_folder(scratch: &Scratch, base: &str) -> std::path::PathBuf {
    let id = base.split('/').nth(2).unwrap();
    scratch.state.inner.registry.get(id).unwrap().path
}

#[tokio::test]
async fn only_instructors_use_canvas_and_only_this_computer_connects_it() {
    let scratch = signed_in_scratch();
    let (id, folder) = course_in(&scratch, "CS 146", "Courses/a").await;
    add_staff(&folder, "ta@school.edu", "grader");
    add_staff(&folder, "prof@school.edu", "instructor");
    let ta = account(&scratch, "ta@school.edu").await;
    let prof = account(&scratch, "prof@school.edu").await;
    let base = format!("/courses/{id}/api");
    let canvas = format!("{base}/canvas");
    let good = json!({ "base_url": "school.test", "token": "good" });

    for (method, path) in [
        ("GET", canvas.clone()),
        ("PUT", canvas.clone()),
        ("DELETE", canvas.clone()),
        ("GET", format!("{canvas}/courses")),
        ("GET", format!("{base}/assignments/a/canvas/grades")),
        ("POST", format!("{base}/assignments/a/canvas/post")),
        ("POST", format!("{base}/assignments/a/canvas/import")),
    ] {
        let refused = remote(&scratch, method, &path, Some(&ta), Some(good.clone())).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{method} {path}");
    }

    // An instructor elsewhere sees the connection but cannot change it.
    let shown = remote(&scratch, "GET", &canvas, Some(&prof), None).await;
    assert_eq!(shown.status, StatusCode::OK, "{}", shown.body);
    assert_eq!(shown.body["can_configure"], false);
    for method in ["PUT", "DELETE"] {
        let refused = remote(&scratch, method, &canvas, Some(&prof), Some(good.clone())).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{method}");
    }
    let connected = at_computer(&scratch, "PUT", &canvas, Some(good)).await;
    assert_eq!(connected.status, StatusCode::OK, "{}", connected.body);
}
