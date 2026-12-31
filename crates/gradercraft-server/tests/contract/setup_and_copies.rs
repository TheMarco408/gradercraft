//! Course copies, course storage, Help and Setup. Nothing here reaches the
//! person's password store, the network or a window.

use super::*;
use gradercraft_core::ai_setup::{Asked, Reply as WebReply, Web, WebError};
use gradercraft_core::key_store::MemoryStore;
use serde_json::json;

/// Ollama is not there, and a cloud service accepts only the key `good`. It
/// gives every question the same answer, which fits each kind of work.
struct FakeWeb;

impl Web for FakeWeb {
    fn ask(&self, asked: Asked) -> Result<WebReply, WebError> {
        if asked.url.starts_with("http://127.0.0.1") {
            return Err(WebError("connection refused".into()));
        }
        let work = asked.body.as_ref().is_some_and(|body| {
            let text = body.to_string();
            assert!(!text.contains("Ann Lee"), "{text}");
            body.get("output_config").is_some()
        });
        let said = json!({
            "text": "two", "rationale": "Right.", "rubric_labels": ["Correct"], "confidence": 0.9,
            "partial_credit": [{"description": "Off by one", "deduction": 1, "comment": "Close."}],
        });
        let said = if work {
            said.to_string()
        } else {
            "ready".into()
        };
        let good = asked.headers.iter().any(|(_, value)| value == "good");
        Ok(if good {
            WebReply {
                status: 200,
                body: json!({"content": [{"type": "text", "text": said}], "stop_reason": "end_turn"}),
            }
        } else {
            WebReply {
                status: 401,
                body: json!({"error": {"message": "invalid x-api-key"}}),
            }
        })
    }
}

/// GitHub, with a version newer than any real one.
struct FakeReleases;

impl Web for FakeReleases {
    fn ask(&self, _: Asked) -> Result<gradercraft_core::ai_setup::Reply, WebError> {
        Ok(gradercraft_core::ai_setup::Reply {
            status: 200,
            body: json!({"tag_name": "v999.0.0", "assets": []}),
        })
    }
}

pub fn outside() -> Outside {
    Outside {
        keys: Arc::new(MemoryStore::default()),
        web: Box::new(FakeWeb),
        canvas: Box::new(crate::canvas::FakeCanvas),
        releases: Box::new(FakeReleases),
        // As on macOS and Linux; a test of Windows's warning says otherwise.
        assistant_fenced: true,
    }
}

async fn saved(scratch: &Scratch, id: &str, body: Value) -> Value {
    let uri = format!("/api/workspaces/{id}/copies");
    let (status, job) = call(scratch, "POST", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{job}");
    assert_eq!(keys(&job), schema_keys("CopyJob"));
    let uri = format!("/api/course-copies/{}", job["id"].as_str().unwrap());
    until(scratch, &uri, |job| job["status"] != "saving").await
}

async fn upload(scratch: &Scratch, name: &str, bytes: Vec<u8>) -> (StatusCode, Value) {
    let uri = format!("/api/course-copies/uploads?filename={name}");
    call_raw(scratch, "POST", &uri, "application/octet-stream", bytes).await
}

#[tokio::test]
async fn an_encrypted_course_copy_is_saved_downloaded_and_opened() {
    let scratch = Scratch::new(None);
    let (id, _) = course_in(&scratch, "CS 146", "cs146").await;
    let job = saved(
        &scratch,
        &id,
        json!({"passphrase": "correct horse", "remember": true}),
    )
    .await;
    assert_eq!(job["status"], "ready", "{job}");
    assert_eq!(job["message"], "Ready to download.");
    assert_eq!(
        (&job["encrypted"], &job["remember_error"]),
        (&json!(true), &json!(""))
    );

    let uri = format!("/api/course-copies/{}/file", job["id"].as_str().unwrap());
    let response = scratch
        .app("127.0.0.1:50000")
        .oneshot(
            Request::builder()
                .uri(&uri)
                .header("host", "127.0.0.1:8100")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let disposition = response.headers()["content-disposition"].to_str().unwrap();
    assert!(disposition.starts_with("attachment; filename*=utf-8''CS%20146"));
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes.len() as u64, job["size"].as_u64().unwrap());
    assert!(bytes.starts_with(b"OGENC1\n"));

    // This computer remembers it, so it opens without asking.
    let (status, uploaded) = upload(&scratch, "a.gradercraft-copy", bytes.to_vec()).await;
    assert_eq!(status, StatusCode::OK, "{uploaded}");
    assert_eq!(keys(&uploaded), schema_keys("UploadedCopy"));
    assert_eq!(
        (&uploaded["locked"], &uploaded["remembered"]),
        (&json!(true), &json!(true))
    );
    let open = |uploaded: &Value| {
        format!(
            "/api/course-copies/uploads/{}/open",
            uploaded["id"].as_str().unwrap()
        )
    };
    // A wrong passphrase leaves the upload for another try.
    let (status, refused) = call(
        &scratch,
        "POST",
        &open(&uploaded),
        Some(json!({"passphrase": "wrong"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    let courses = scratch.dir.path().join("opened");
    scratch
        .state
        .inner
        .registry
        .set_default_parent(Some(&courses))
        .unwrap();
    let (status, opened) = call(&scratch, "POST", &open(&uploaded), Some(json!({}))).await;
    assert_eq!(status, StatusCode::CREATED, "{opened}");
    assert_eq!(keys(&opened), schema_keys("WorkspaceSummary"));
    assert_eq!(opened["number"], "CS 146");
    assert_ne!(opened["id"], id.as_str());
    let (status, gone) = call(&scratch, "POST", &open(&uploaded), Some(json!({}))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        gone["detail"],
        "This upload is no longer here. Choose the file again."
    );
}

#[tokio::test]
async fn course_copies_that_cannot_be_made_or_opened_say_why() {
    let scratch = Scratch::new(None);
    let (id, _) = course_in(&scratch, "CS 146", "cs146").await;
    let copies = format!("/api/workspaces/{id}/copies");
    for (method, uri, body, expected) in [
        ("POST", "/api/workspaces/none/copies", json!({}), 404),
        ("POST", copies.as_str(), json!({"passphrase": ""}), 422),
        (
            "POST",
            copies.as_str(),
            json!({"passphrase": "x".repeat(1025)}),
            422,
        ),
        ("GET", "/api/course-copies/none", Value::Null, 404),
        ("GET", "/api/course-copies/none/file", Value::Null, 404),
        (
            "POST",
            "/api/course-copies/uploads/none/open",
            json!({}),
            404,
        ),
    ] {
        let body = (!body.is_null()).then_some(body);
        let (status, answer) = call(&scratch, method, uri, body).await;
        assert_eq!(status.as_u16(), expected, "{method} {uri} {answer}");
        assert!(!answer["detail"].is_null());
    }
    let (status, refused) = upload(&scratch, "course.zip", b"PK".to_vec()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused["detail"], "Choose a .gradercraft-copy file.");
    let (_, uploaded) = upload(&scratch, "a.gradercraft-copy", b"not a copy".to_vec()).await;
    let uri = format!(
        "/api/course-copies/uploads/{}/open",
        uploaded["id"].as_str().unwrap()
    );
    let (status, refused) = call(&scratch, "POST", &uri, Some(json!({}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
}

#[tokio::test]
async fn an_upload_the_browser_gives_up_leaves_no_file() {
    use futures_util::StreamExt;
    let scratch = Scratch::new(None);
    let start = futures_util::stream::iter([Ok::<_, std::io::Error>(vec![0u8; 100_000])]);
    let request = Request::builder()
        .method("POST")
        .uri("/api/course-copies/uploads?filename=a.gradercraft-copy")
        .header("host", "127.0.0.1:8100")
        .body(Body::from_stream(
            start.chain(futures_util::stream::pending()),
        ))
        .unwrap();
    let waiting = scratch.dir.path().join("server/course-copies");
    let files = || std::fs::read_dir(&waiting).unwrap().count();
    let upload = tokio::spawn(scratch.app("127.0.0.1:50000").oneshot(request));
    while files() == 0 {
        tokio::task::yield_now().await;
    }
    upload.abort();
    assert!(upload.await.is_err());
    // The upload runs as a task of its own, which ends a moment later.
    let started = std::time::Instant::now();
    while files() != 0 {
        assert!(started.elapsed().as_secs() < 20, "the file is still there");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    // Nor does it go on holding back an update.
    assert!(scratch.state.pause_for_update().await.is_ok());
}

#[tokio::test]
async fn the_folder_for_new_courses_is_read_checked_and_changed() {
    let scratch = Scratch::new(None);
    let parent = scratch.dir.path().join("Teaching");
    let uri = "/api/course-storage";
    let (status, storage) = call(
        &scratch,
        "PUT",
        uri,
        Some(json!({"path": parent.to_string_lossy()})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{storage}");
    assert_eq!(keys(&storage), schema_keys("CourseStorage"));
    assert_eq!(storage["is_default"], false);
    assert_eq!(call(&scratch, "GET", uri, None).await.1, storage);

    let (status, suggested) = call(
        &scratch,
        "POST",
        "/api/course-storage/suggest",
        Some(json!({"number": "CS 146", "name": "Data", "term": "fall", "year": 2026})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{suggested}");
    assert!(suggested["path"].as_str().unwrap().contains("Teaching"));
    // A form that is only begun still gets a folder.
    let (status, _) = call(
        &scratch,
        "POST",
        "/api/course-storage/suggest",
        Some(json!({"number": ""})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (id, folder) = course_in(&scratch, "CS 146", "cs146").await;
    let check =
        async |body: Value| call(&scratch, "POST", "/api/course-storage/check", Some(body)).await;
    let (status, taken) =
        check(json!({"path": folder.to_string_lossy(), "purpose": "course"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&taken), ["folder", "path", "problem", "warning"]);
    assert!(taken["problem"].is_string(), "{taken}");
    let free = scratch.dir.path().join("moved");
    let body =
        |id: &str| json!({"path": free.to_string_lossy(), "purpose": "move", "workspace_id": id});
    let (status, moved) = check(body(&id)).await;
    assert_eq!((status, &moved["problem"]), (StatusCode::OK, &Value::Null));
    assert_eq!(check(body("none")).await.0, StatusCode::NOT_FOUND);
    let (status, blank) = check(json!({"path": " ", "purpose": "course"})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(blank["detail"], "Enter a folder.");

    let (status, _) = call(&scratch, "PUT", uri, Some(json!({"path": 5}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, storage) = call(&scratch, "PUT", uri, Some(json!({"path": null}))).await;
    assert_eq!(
        (status, &storage["is_default"]),
        (StatusCode::OK, &json!(true))
    );
}

/// Nothing is known until someone asks; then every page is told.
#[tokio::test]
async fn a_newer_version_is_found_when_asked_and_remembered() {
    let scratch = Scratch::new(None);
    let uri = "/api/help/update";
    assert_eq!(
        call(&scratch, "GET", uri, None).await,
        (StatusCode::OK, Value::Null)
    );
    let (status, found) = call(&scratch, "POST", uri, None).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(keys(&found), schema_keys("UpdateCheck"));
    assert_eq!(
        (&found["newer"], &found["latest_version"]),
        (&json!(true), &json!("999.0.0"))
    );
    assert_eq!(call(&scratch, "GET", uri, None).await.1, found);
}

/// Someone who has just installed GraderCraft has no course yet.
#[tokio::test]
async fn this_computer_is_checked_without_a_course() {
    let scratch = Scratch::new(None);
    let (status, health) = call(&scratch, "GET", "/api/help/health", None).await;
    assert_eq!(status, StatusCode::OK, "{health}");
    assert_eq!(keys(&health), schema_keys("HealthReport"));
    assert_eq!(health["checks"][0]["name"], "GraderCraft");
}

/// Without a chosen folder, new courses stay inside the test's own server
/// home, and a folder the course list does not have is named.
#[tokio::test]
async fn the_courses_folder_is_described_and_stays_in_the_server_home() {
    let scratch = Scratch::new(None);
    let uri = "/api/help/courses-folder";
    let (status, empty) = call(&scratch, "GET", uri, None).await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    assert_eq!(keys(&empty), schema_keys("CoursesFolder"));
    assert_eq!(empty["exists"], false);
    // Not made yet, so there is nothing to open.
    let (status, refused) = call(&scratch, "POST", "/api/help/courses-folder/show", None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");

    let body = json!({"number": "CS 146", "name": "Data"});
    let (status, made) = call(&scratch, "POST", "/api/workspaces", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let parent = scratch.state.inner.registry.default_parent();
    assert!(parent.starts_with(scratch.dir.path().canonicalize().unwrap()));
    gradercraft_core::course::Course::create(&parent.join("left-over"), Some("x")).unwrap();

    let (_, found) = call(&scratch, "GET", uri, None).await;
    assert_eq!(
        (&found["exists"], &found["courses"], &found["elsewhere"]),
        (&json!(true), &json!(1), &json!(0))
    );
    assert!(found["courses_bytes"].as_u64().unwrap() > 0);
    assert_eq!(found["unlisted"].as_array().unwrap().len(), 1);
    assert_eq!(keys(&found["unlisted"][0]), schema_keys("UnlistedCourse"));
    assert_eq!(found["unlisted"][0]["name"], "left-over");
}

#[tokio::test]
async fn help_describes_this_computer_and_a_course() {
    let scratch = Scratch::new(None);
    let (status, computer) = call(&scratch, "GET", "/api/help/computer", None).await;
    assert_eq!(status, StatusCode::OK, "{computer}");
    assert_eq!(keys(&computer), schema_keys("ComputerDetails"));

    let (id, folder) = course_in(&scratch, "CS 146", "cs146").await;
    let uri = format!("/api/help/courses/{id}/storage");
    let (status, storage) = call(&scratch, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{storage}");
    assert_eq!(keys(&storage), schema_keys("CourseStorageDetails"));
    assert_eq!(
        (&storage["available"], &storage["can_show_folder"]),
        (&json!(true), &json!(true))
    );
    assert!(storage["database_bytes"].as_u64().unwrap() > 0);

    // Its folder is gone: said, not an error. And no window can open.
    std::fs::rename(&folder, scratch.dir.path().join("elsewhere")).unwrap();
    let (status, storage) = call(&scratch, "GET", &uri, None).await;
    assert_eq!(
        (status, &storage["available"]),
        (StatusCode::OK, &json!(false))
    );
    let show = format!("/api/help/courses/{id}/show-folder");
    let (status, refused) = call(&scratch, "POST", &show, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        refused["detail"]
            .as_str()
            .unwrap()
            .starts_with("Could not show the folder")
    );
    for (method, uri) in [
        ("GET", "/api/help/courses/none/storage"),
        ("POST", "/api/help/courses/none/show-folder"),
    ] {
        let (status, _) = call(&scratch, method, uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test]
async fn setup_adds_tests_chooses_and_removes_a_service() {
    let scratch = Scratch::new(None);
    let (id, _) = course_in(&scratch, "CS 146", "cs146").await;
    let ask = async |method: &str, path: &str, body: Option<Value>| {
        let uri = format!("/courses/{id}/api/setup/{path}");
        call(&scratch, method, &uri, body).await
    };

    let (status, health) = ask("GET", "health", None).await;
    assert_eq!(status, StatusCode::OK, "{health}");
    assert_eq!(keys(&health), schema_keys("HealthReport"));
    for check in health["checks"].as_array().unwrap() {
        assert_eq!(keys(check), schema_keys("HealthCheck"));
    }

    let (status, setup) = ask("GET", "ai", None).await;
    assert_eq!(status, StatusCode::OK, "{setup}");
    assert_eq!(keys(&setup), schema_keys("AISetup"));
    assert_eq!(keys(&setup["providers"][0]), schema_keys("ProviderInfo"));
    assert_eq!(keys(&setup["services"][0]), schema_keys("ServiceChoice"));
    assert_eq!(
        (&setup["provider"], &setup["can_configure"]),
        (&json!("ollama"), &json!(true))
    );

    let add = |key: &str| Some(json!({"name": "anthropic", "key": key}));
    let (status, result) = ask("POST", "ai/services", add("bad")).await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert_eq!(keys(&result), schema_keys("TestResult"));
    assert_eq!(result["ok"], false);
    let (_, result) = ask("POST", "ai/services", add("good")).await;
    assert_eq!(result["ok"], true, "{result}");

    let choose = |accept: bool| Some(json!({"provider": "anthropic", "accept_cloud": accept}));
    let (status, _) = ask("PUT", "ai/provider", choose(false)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, setup) = ask("GET", "ai", None).await;
    let consent = &setup["providers"][1]["consent"];
    assert_eq!(keys(consent), schema_keys("ConsentInfo"));
    assert!(!setup.to_string().contains("good"));
    let (status, setup) = ask("PUT", "ai/provider", choose(true)).await;
    assert_eq!(
        (status, &setup["consent_given"]),
        (StatusCode::OK, &json!(true))
    );
    let test = "ai/providers/anthropic/test";
    let confirm = |yes: bool| Some(json!({ "confirm_send": yes }));
    assert_eq!(
        ask("POST", test, confirm(false)).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(ask("POST", test, confirm(true)).await.1["ok"], true);

    let (status, setup) = ask(
        "PUT",
        "ai/handwriting",
        Some(json!({"local_model_for_handwriting": true})),
    )
    .await;
    assert_eq!(
        (status, &setup["local_model_for_handwriting"]),
        (StatusCode::OK, &json!(true))
    );
    for path in [
        "ai/consent",
        "ai/providers/anthropic/key",
        "ai/providers/anthropic",
    ] {
        let (status, refused) = ask("DELETE", path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{path} {refused}");
    }
    let (_, setup) = ask("GET", "ai", None).await;
    assert_eq!(setup["provider"], "ollama");

    for (method, path, body, expected) in [
        ("PUT", "ai/provider", Some(json!({})), 422),
        ("PUT", "ai/provider", Some(json!({"provider": "none"})), 404),
        ("PUT", "ai/handwriting", Some(json!({})), 422),
        (
            "POST",
            "ai/services",
            Some(json!({"name": "none", "key": "k"})),
            404,
        ),
        (
            "POST",
            "ai/services",
            Some(json!({"name": "openai", "key": "k".repeat(2001)})),
            422,
        ),
        ("POST", "ai/providers/none/test", confirm(true), 404),
        ("DELETE", "ai/providers/none/key", None, 404),
        ("DELETE", "ai/providers/ollama", None, 409),
    ] {
        let (status, refused) = ask(method, path, body).await;
        assert_eq!(status.as_u16(), expected, "{method} {path} {refused}");
        assert!(!refused["detail"].is_null());
    }
}

/// Where student work goes, what is on this disk and whole courses are not
/// for a grader, nor, where it is about this computer, for someone away from
/// it.
#[tokio::test]
async fn others_cannot_change_setup_take_copies_or_see_this_computer() {
    let scratch = signed_in_scratch();
    let (id, folder) = course_in(&scratch, "CS 146", "cs146").await;
    add_staff(&folder, "grader@school.edu", "grader");
    add_staff(&folder, "prof@school.edu", "instructor");
    let grader = account(&scratch, "grader@school.edu").await;
    let instructor = account(&scratch, "prof@school.edu").await;
    let admin = account(&scratch, "boss@school.edu").await;
    let setup = |path: &str| format!("/courses/{id}/api/setup/{path}");
    let course = |path: &str| format!("/api/workspaces/{id}/{path}");
    let help = |path: &str| format!("/api/help/courses/{id}/{path}");

    // (who, method, path, body, expected status)
    let cases: Vec<(&str, &str, String, Value, u16)> = vec![
        (&grader, "GET", setup("health"), Value::Null, 403),
        (&grader, "GET", setup("ai"), Value::Null, 403),
        (&grader, "POST", course("copies"), json!({}), 403),
        (&grader, "GET", help("storage"), Value::Null, 403),
        (&instructor, "GET", setup("health"), Value::Null, 200),
        (&instructor, "GET", setup("ai"), Value::Null, 200),
        (
            &instructor,
            "PUT",
            setup("ai/provider"),
            json!({"provider": "ollama"}),
            403,
        ),
        (
            &instructor,
            "PUT",
            setup("ai/handwriting"),
            json!({"local_model_for_handwriting": true}),
            403,
        ),
        (&instructor, "DELETE", setup("ai/consent"), Value::Null, 403),
        (
            &instructor,
            "POST",
            setup("ai/services"),
            json!({"name": "openai", "key": "k"}),
            403,
        ),
        (
            &instructor,
            "POST",
            setup("ai/providers/ollama/test"),
            json!({}),
            403,
        ),
        (
            &instructor,
            "DELETE",
            setup("ai/providers/openai/key"),
            Value::Null,
            403,
        ),
        (
            &instructor,
            "DELETE",
            setup("ai/providers/openai"),
            Value::Null,
            403,
        ),
        (&instructor, "GET", help("storage"), Value::Null, 200),
        (
            &instructor,
            "POST",
            "/api/course-copies/uploads/x/open".into(),
            json!({}),
            403,
        ),
        (
            &instructor,
            "POST",
            "/api/course-copies/uploads?filename=a.gradercraft-copy".into(),
            json!({}),
            403,
        ),
        (
            &instructor,
            "GET",
            "/api/course-storage".into(),
            Value::Null,
            403,
        ),
        (
            &admin,
            "GET",
            "/api/course-storage".into(),
            Value::Null,
            403,
        ),
        (
            &admin,
            "PUT",
            "/api/course-storage".into(),
            json!({"path": null}),
            403,
        ),
        (
            &admin,
            "POST",
            "/api/course-storage/check".into(),
            json!({"path": "/etc", "purpose": "course"}),
            403,
        ),
        (
            &admin,
            "POST",
            "/api/course-storage/suggest".into(),
            json!({"number": "x"}),
            403,
        ),
        (&admin, "GET", "/api/help/computer".into(), Value::Null, 403),
        (&admin, "GET", "/api/help/health".into(), Value::Null, 403),
        (
            &admin,
            "GET",
            "/api/help/courses-folder".into(),
            Value::Null,
            403,
        ),
        (
            &admin,
            "POST",
            "/api/help/courses-folder/show".into(),
            Value::Null,
            403,
        ),
        (&admin, "GET", "/api/help/update".into(), Value::Null, 403),
        (&admin, "POST", "/api/help/update".into(), Value::Null, 403),
        (
            &admin,
            "GET",
            "/api/help/update/install".into(),
            Value::Null,
            403,
        ),
        (
            &admin,
            "POST",
            "/api/help/update/install".into(),
            Value::Null,
            403,
        ),
        (&admin, "POST", help("show-folder"), Value::Null, 403),
    ];
    for (cookie, method, uri, body, expected) in cases {
        let body = (!body.is_null()).then_some(body);
        let nobody = remote(&scratch, method, &uri, None, body.clone()).await;
        assert_eq!(nobody.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
        let reply = remote(&scratch, method, &uri, Some(cookie), body).await;
        assert_eq!(
            reply.status.as_u16(),
            expected,
            "{method} {uri} {}",
            reply.body
        );
    }

    // A copy made by its instructor is not for a grader, and a passphrase is
    // not remembered for someone away from this computer.
    let reply = remote(
        &scratch,
        "POST",
        &course("copies"),
        Some(&instructor),
        Some(json!({"passphrase": "secret words", "remember": true})),
    )
    .await;
    assert_eq!(reply.status, StatusCode::ACCEPTED, "{}", reply.body);
    let job = format!("/api/course-copies/{}", reply.body["id"].as_str().unwrap());
    until(&scratch, &job, |job| job["status"] == "ready").await;
    for uri in [job.clone(), format!("{job}/file")] {
        let reply = remote(&scratch, "GET", &uri, Some(&grader), None).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
    }
    let (_, bytes) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        &format!("{job}/file"),
        "127.0.0.1:8100",
    )
    .await;
    let (_, uploaded) = upload(&scratch, "a.gradercraft-copy", bytes).await;
    assert_eq!(uploaded["remembered"], false, "{uploaded}");
}

const INSTALL: &str = "/api/help/update/install";

/// Make this server able to update itself, as the desktop app does, and keep
/// each update it starts, as if it went on.
fn installs(
    scratch: &Scratch,
) -> Arc<std::sync::Mutex<Vec<gradercraft_core::update_install::InstallRun>>> {
    let runs = Arc::new(std::sync::Mutex::new(Vec::new()));
    let kept = runs.clone();
    let installer = &scratch.state.inner.installer;
    installer.set(move |run| kept.lock().unwrap().push(run));
    runs
}

#[tokio::test]
async fn a_server_outside_the_desktop_app_cannot_update_itself() {
    let scratch = Scratch::new(None);
    let (status, state) = call(&scratch, "GET", INSTALL, None).await;
    assert_eq!(status, StatusCode::OK, "{state}");
    assert_eq!(keys(&state), schema_keys("UpdateInstall"));
    assert_eq!(
        (&state["available"], &state["status"], &state["busy"]),
        (&json!(false), &json!("idle"), &json!([]))
    );
    let (status, refused) = call(&scratch, "POST", INSTALL, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        refused["detail"].as_str().unwrap().contains("by hand"),
        "{refused}"
    );
}

#[tokio::test]
async fn two_requests_start_one_update_and_a_failed_one_can_be_tried_again() {
    let scratch = Scratch::new(None);
    let runs = installs(&scratch);
    let (one, two) = tokio::join!(
        call(&scratch, "POST", INSTALL, None),
        call(&scratch, "POST", INSTALL, None)
    );
    let mut statuses = [one.0, two.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::ACCEPTED, StatusCode::CONFLICT]);
    let begun = if one.0 == StatusCode::ACCEPTED {
        one.1
    } else {
        two.1
    };
    assert_eq!(keys(&begun), schema_keys("UpdateInstall"));
    assert_eq!(begun["status"], "downloading");
    assert_eq!(runs.lock().unwrap().len(), 1);

    let run = runs.lock().unwrap().pop().unwrap();
    run.found("999.0.0");
    run.received(5, Some(10));
    let (_, state) = call(&scratch, "GET", INSTALL, None).await;
    assert_eq!(
        (&state["version"], &state["downloaded"], &state["total"]),
        (&json!("999.0.0"), &json!(5), &json!(10))
    );
    run.failed("No internet.");
    let (_, state) = call(&scratch, "GET", INSTALL, None).await;
    assert_eq!(
        (&state["status"], &state["message"]),
        (&json!("failed"), &json!("No internet."))
    );
    let (status, again) = call(&scratch, "POST", INSTALL, None).await;
    assert_eq!(
        (status, &again["message"]),
        (StatusCode::ACCEPTED, &json!(""))
    );
}

#[tokio::test]
async fn an_update_waits_for_background_work_and_feedback_pdfs() {
    let scratch = Scratch::new(None);
    let runs = installs(&scratch);
    let work = scratch
        .state
        .inner
        .activities
        .begin("Scans are being processed");
    let (_, state) = call(&scratch, "GET", INSTALL, None).await;
    assert_eq!(state["busy"], json!(["Scans are being processed"]));
    let (status, refused) = call(&scratch, "POST", INSTALL, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        refused["detail"]
            .as_str()
            .unwrap()
            .contains("Scans are being processed"),
        "{refused}"
    );
    drop(work);

    // A feedback PDF that waits for its moment, in an open course.
    let (id, folder) = course_in(&scratch, "CS 146", "cs146").await;
    let open = format!("/courses/{id}/api/workspace");
    assert_eq!(call(&scratch, "GET", &open, None).await.0, StatusCode::OK);
    let course = gradercraft_core::course::Course::open(&folder).unwrap();
    let mark = |sql: &'static str| {
        course.write(|db| Ok(db.execute_batch(sql)?)).unwrap();
    };
    mark(
        "INSERT INTO assignments VALUES ('a', 'Quiz', '');
         INSERT INTO submissions VALUES ('a', 1, '{}', NULL, 'scan-1', 0);
         INSERT INTO feedback_jobs VALUES ('a', 1, 1, 'pending', '', NULL, 9e12);",
    );
    let (_, state) = call(&scratch, "GET", INSTALL, None).await;
    assert_eq!(state["busy"], json!(["Feedback PDFs are being made"]));
    assert!(scratch.state.pause_for_update().await.is_err());
    // One that failed, or was left marked as running, holds nothing back.
    for left in [
        "UPDATE feedback_jobs SET status='failed', error='Broken.'",
        "UPDATE feedback_jobs SET status='running', error=''",
    ] {
        mark(left);
        let (_, state) = call(&scratch, "GET", INSTALL, None).await;
        assert_eq!(state["busy"], json!([]), "{left}");
    }
    assert!(runs.lock().unwrap().is_empty());
    assert_eq!(
        call(&scratch, "POST", INSTALL, None).await.0,
        StatusCode::ACCEPTED
    );
}

/// The check just before installing: work that began during the download
/// stops the update, and nothing new begins once it is certain.
#[tokio::test]
async fn while_an_update_is_installed_nothing_can_be_changed() {
    let scratch = Scratch::new(None);
    let (id, folder) = course_in(&scratch, "CS 146", "cs146").await;
    let open = format!("/courses/{id}/api/workspace");
    let change = format!("/api/workspaces/{id}");
    let form = || Some(json!({"number": "CS 147", "name": "Data", "term": null, "year": null}));
    assert_eq!(call(&scratch, "GET", &open, None).await.0, StatusCode::OK);

    let work = scratch
        .state
        .inner
        .activities
        .begin("The AI is drafting grades");
    let busy = scratch.state.pause_for_update().await.err().unwrap();
    assert_eq!(busy, ["The AI is drafting grades"]);
    // Everything goes on as before.
    assert_eq!(
        call(&scratch, "PUT", &change, form()).await.0,
        StatusCode::OK
    );
    drop(work);

    let paused = scratch.state.pause_for_update().await.ok().unwrap();
    assert!(scratch.state.pause_for_update().await.is_err());
    for (method, uri, body) in [
        ("PUT", change.as_str(), form()),
        ("GET", open.as_str(), None),
    ] {
        let (status, refused) = call(&scratch, method, uri, body).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method} {uri}");
        assert!(
            refused["detail"]
                .as_str()
                .unwrap()
                .contains("being updated"),
            "{refused}"
        );
    }
    // The page can still ask how far the update is.
    assert_eq!(call(&scratch, "GET", INSTALL, None).await.0, StatusCode::OK);
    // The course's lock was let go, as when the server has stopped.
    drop(gradercraft_core::course_service::lock_course(&folder).unwrap());
    drop(paused);
    assert_eq!(call(&scratch, "GET", &open, None).await.0, StatusCode::OK);
}

/// A course whose safety copy cannot be saved stays closed, and says why.
#[tokio::test]
async fn an_old_course_that_cannot_be_copied_says_why() {
    use gradercraft_core::course::{BACKUPS, Course, DATABASE};
    let scratch = Scratch::new(None);
    let (id, folder) = course_in(&scratch, "CS 146", "cs146").await;
    Course::open(&folder)
        .unwrap()
        .write(|db| {
            Ok(db.execute_batch(
                "ALTER TABLE submissions DROP COLUMN late; PRAGMA user_version = 22;",
            )?)
        })
        .unwrap();
    let blocked = folder.join(DATABASE).with_file_name(BACKUPS);
    std::fs::write(&blocked, "in the way").unwrap();
    let open = format!("/courses/{id}/api/workspace");
    let (status, refused) = call(&scratch, "GET", &open, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        refused["detail"].as_str().unwrap().contains("safety copy"),
        "{refused}"
    );
    std::fs::remove_file(&blocked).unwrap();
    assert_eq!(call(&scratch, "GET", &open, None).await.0, StatusCode::OK);
}

/// A change whose browser goes away is finished, and an update waits for it.
#[tokio::test]
async fn an_update_waits_for_a_change_nobody_waits_for_any_more() {
    use std::sync::mpsc::channel;
    let scratch = Scratch::new(None);
    // The folder window stands in for slow work on a waiting thread.
    let (opened, is_open) = channel::<()>();
    let (answer, answered) = channel::<()>();
    let answered = std::sync::Mutex::new(answered);
    scratch.state.inner.folder_window.set(move |_, _| {
        opened.send(()).unwrap();
        let _ = answered.lock().unwrap().recv();
        Ok(None)
    });
    let request = Request::builder()
        .method("POST")
        .uri("/api/folder-intake/browse")
        .header("host", "127.0.0.1:8100")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"path": "/"}"#))
        .unwrap();
    let asking = tokio::spawn(scratch.app("127.0.0.1:50000").oneshot(request));
    let within = std::time::Duration::from_secs(20);
    tokio::task::spawn_blocking(move || is_open.recv_timeout(within).unwrap())
        .await
        .unwrap();
    asking.abort();
    assert!(asking.await.is_err());
    assert_eq!(
        scratch.state.busy().await,
        ["A window to choose a folder is open"]
    );
    answer.send(()).unwrap();
    assert!(scratch.state.pause_for_update().await.is_ok());
}
