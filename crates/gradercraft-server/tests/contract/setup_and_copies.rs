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
    assert_eq!(files(), 0);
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
        (&admin, "GET", "/api/help/update".into(), Value::Null, 403),
        (&admin, "POST", "/api/help/update".into(), Value::Null, 403),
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
