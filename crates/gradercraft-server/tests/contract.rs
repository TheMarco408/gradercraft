//! Each route GraderCraft serves exists in the contract with the same
//! method, and returns what the contract says.

use axum::{
    body::{Body, to_bytes},
    extract::connect_info::MockConnectInfo,
    http::{Request, StatusCode},
};
use gradercraft_core::accounts::unix_now;
use gradercraft_core::owner::owner_cookie_name;
use gradercraft_core::registry::Registry;
use gradercraft_core::settings::ServerSettings;
use gradercraft_server::{AppState, Outside, ROUTES, contract, router};
use serde_json::Value;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::Notify;
use tower::ServiceExt;

#[path = "contract/ai.rs"]
mod ai;
#[path = "contract/canvas.rs"]
mod canvas;
#[path = "contract/owner.rs"]
mod owner;
#[path = "contract/setup_and_copies.rs"]
mod setup_and_copies;
use setup_and_copies::outside;

/// A server with a scratch home, so tests never touch the real course list.
struct Scratch {
    dir: tempfile::TempDir,
    state: AppState,
}

/// The key a scratch server signs its cookies with, as `secrets.json` would
/// hold it.
const SCRATCH_KEY: &str = "scratch-key-0123456789abcdef0123456789abcdef";

impl Scratch {
    /// Sign-in off, as on a teacher's own computer.
    fn new(shutdown: Option<Arc<Notify>>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(&dir.path().join("server")).unwrap();
        let settings = ServerSettings {
            session_key: SCRATCH_KEY.into(),
            ..ServerSettings::default()
        };
        let state = AppState::new(
            registry,
            "abcdef0123456789".into(),
            shutdown,
            settings,
            outside(),
        )
        .unwrap();
        Self { dir, state }
    }

    /// The app as reached from `peer`, by a browser that holds the owner
    /// cookie: from this computer, that is the owner. Every request gets
    /// the cookie added beside any it already has, under the name for the
    /// port in its `Host`, as a browser would send it.
    fn app(&self, peer: &str) -> axum::Router {
        let value = self.owner_cookie();
        self.app_without_owner_cookie(peer)
            .layer(tower::util::MapRequestLayer::new(
                move |mut request: Request<Body>| {
                    let host = request
                        .headers()
                        .get("host")
                        .and_then(|h| h.to_str().ok())
                        .map(str::to_string);
                    let cookie = format!("{}={value}", owner_cookie_name(host.as_deref()));
                    request
                        .headers_mut()
                        .append("cookie", cookie.parse().unwrap());
                    request
                },
            ))
    }

    /// The app as reached from `peer` by a browser without the owner cookie.
    fn app_without_owner_cookie(&self, peer: &str) -> axum::Router {
        let addr: SocketAddr = peer.parse().unwrap();
        router(self.state.clone()).layer(MockConnectInfo(addr))
    }

    /// A fresh owner cookie value for this server's run.
    fn owner_cookie(&self) -> String {
        self.state.owner_cookie_value().unwrap()
    }
}

async fn send(app: axum::Router, method: &str, uri: &str, host: &str) -> (StatusCode, Vec<u8>) {
    send_json(app, method, uri, host, None).await
}

async fn send_json(
    app: axum::Router,
    method: &str,
    uri: &str,
    host: &str,
    body: Option<Value>,
) -> (StatusCode, Vec<u8>) {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("host", host);
    let request = match body {
        Some(body) => builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    (
        status,
        to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
}

#[test]
fn every_route_is_in_the_contract() {
    let operations = contract::operations();
    for (method, path) in ROUTES {
        assert!(
            operations.iter().any(|(m, p)| m == method && p == path),
            "{method} {path} is not in contract/openapi.json"
        );
    }
}

#[test]
fn coverage_counts_add_up() {
    assert_eq!(
        contract::missing().len() + ROUTES.len(),
        contract::operations().len()
    );
}

#[tokio::test]
async fn server_info_has_the_contract_fields() {
    let (status, body) = send(
        Scratch::new(None).app("127.0.0.1:50000"),
        "GET",
        "/api/server",
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&body).unwrap();
    let schema = &contract::document()["components"]["schemas"]["ServerInfo"]["properties"];
    let mut expected: Vec<&String> = schema.as_object().unwrap().keys().collect();
    let mut actual: Vec<&String> = body.as_object().unwrap().keys().collect();
    expected.sort();
    actual.sort();
    assert_eq!(actual, expected);
    assert_eq!(body["id"].as_str().unwrap().len(), 36);
    assert_eq!(body["can_quit"], true);
    assert_eq!(body["code"], "abcdef0123456789");
}

#[tokio::test]
async fn a_remote_visitor_is_refused_while_sign_in_is_off() {
    let shutdown = Arc::new(Notify::new());
    for (method, path) in [
        ("GET", "/api/server"),
        ("POST", "/api/server/quit"),
        ("GET", "/api/workspaces"),
    ] {
        let (status, body) = send(
            Scratch::new(Some(shutdown.clone())).app("192.168.1.20:50000"),
            method,
            path,
            "grader.example.edu",
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            body["detail"],
            "Remote access is disabled for this workspace."
        );
    }
}

#[tokio::test]
async fn a_request_started_by_another_site_is_refused() {
    let scratch = Scratch::new(None);
    let request = Request::builder()
        .method("POST")
        .uri("/api/workspaces")
        .header("host", "127.0.0.1:8100")
        .header("origin", "https://evil.example")
        .header("sec-fetch-site", "cross-site")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"number": "CS 146", "name": "Data"}"#))
        .unwrap();
    let response = scratch
        .app("127.0.0.1:50000")
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        body["detail"],
        "Open http://127.0.0.1:8100/ in a new browser tab, then try again."
    );
    assert!(scratch.state.inner.registry.list().unwrap().is_empty());
}

/// The keys of a contract schema, sorted.
fn schema_keys(name: &str) -> Vec<String> {
    let mut keys: Vec<String> = contract::document()["components"]["schemas"][name]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    keys.sort();
    keys
}

fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

#[tokio::test]
async fn courses_are_created_listed_changed_and_removed() {
    let scratch = Scratch::new(None);
    let folder = scratch.dir.path().join("Courses/cs146");
    let local = || scratch.app("127.0.0.1:50000");
    let host = "127.0.0.1:8100";

    let (status, body) = send_json(
        local(),
        "POST",
        "/api/workspaces",
        host,
        Some(serde_json::json!({
            "number": "CS 146", "name": "Data Structures", "term": "fall", "year": 2026,
            "folder": folder.to_string_lossy(),
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let created: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(keys(&created), schema_keys("WorkspaceSummary"));
    assert_eq!(created["available"], true);
    let id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["url"], format!("/courses/{id}/"));

    let (status, body) = send(local(), "GET", "/api/workspaces", host).await;
    assert_eq!(status, StatusCode::OK);
    let listed: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["number"], "CS 146");

    let (status, body) = send_json(
        local(),
        "PUT",
        &format!("/api/workspaces/{id}"),
        host,
        Some(serde_json::json!({"number": "CS 147", "name": "Algorithms", "term": null, "year": null})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let updated: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        (updated["number"].as_str(), updated["term"].is_null()),
        (Some("CS 147"), true)
    );

    let (status, body) = send_json(
        local(),
        "POST",
        "/api/workspaces",
        host,
        Some(serde_json::json!({
            "number": "CS 148", "name": "Again", "folder": folder.join("inner").to_string_lossy(),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let refused: Value = serde_json::from_slice(&body).unwrap();
    assert!(
        refused["detail"]
            .as_str()
            .unwrap()
            .contains("another course")
    );

    let path = format!("/api/workspaces/{id}");
    let (status, _) = send(local(), "DELETE", &path, host).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = send(local(), "DELETE", &path, host).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        body["detail"],
        "This course isn't registered with this server."
    );
    // Removing only takes the course off the list.
    assert!(folder.join(".gradercraft/workspace.sqlite3").is_file());
}

#[tokio::test]
async fn a_bad_course_form_gets_field_messages() {
    let scratch = Scratch::new(None);
    let (status, body) = send_json(
        scratch.app("127.0.0.1:50000"),
        "POST",
        "/api/workspaces",
        "127.0.0.1:8100",
        Some(serde_json::json!({"number": "", "name": "Data", "year": 3000})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&body).unwrap();
    let locs: Vec<&Value> = body["detail"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| &i["loc"])
        .collect();
    assert_eq!(
        locs,
        [
            &serde_json::json!(["body", "number"]),
            &serde_json::json!(["body", "year"])
        ]
    );
    assert!(scratch.state.inner.registry.list().unwrap().is_empty());
}

#[tokio::test]
async fn sign_in_is_off_and_signing_out_does_nothing() {
    let scratch = Scratch::new(None);
    let (status, body) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        "/auth/me",
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(keys(&body), schema_keys("AuthStatus"));
    assert_eq!(body["enabled"], false);
    assert!(body["user"].is_null());
    let (status, _) = send(
        scratch.app("127.0.0.1:50000"),
        "POST",
        "/auth/logout",
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn quit_stops_the_server_only_when_it_can_be_stopped() {
    let (status, _) = send(
        Scratch::new(None).app("127.0.0.1:50000"),
        "POST",
        "/api/server/quit",
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let shutdown = Arc::new(Notify::new());
    let (status, _) = send(
        Scratch::new(Some(shutdown.clone())).app("127.0.0.1:50000"),
        "POST",
        "/api/server/quit",
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // The notification was stored, so this returns at once.
    tokio::time::timeout(std::time::Duration::from_secs(1), shutdown.notified())
        .await
        .expect("quit notified the server");
}

#[tokio::test]
async fn unknown_server_paths_are_404_not_the_app_page() {
    for path in ["/api/nothing-here", "/auth/nothing", "/assets/missing.js"] {
        let (status, body) = send(
            Scratch::new(None).app("127.0.0.1:50000"),
            "GET",
            path,
            "127.0.0.1:8100",
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["detail"], "Not Found");
    }
}

#[tokio::test]
async fn other_paths_get_the_app_page_or_a_build_hint() {
    let (status, body) = send(
        Scratch::new(None).app("127.0.0.1:50000"),
        "GET",
        "/grade/somewhere",
        "127.0.0.1:8100",
    )
    .await;
    let text = String::from_utf8(body).unwrap();
    match status {
        StatusCode::OK => {
            assert!(text.contains("<div id=\"root\">") || text.contains("<!doctype html"))
        }
        StatusCode::SERVICE_UNAVAILABLE => assert!(text.contains("has not been built")),
        other => panic!("unexpected status {other}"),
    }
}

/// A course created through the API in the scratch home; returns its id and
/// folder.
async fn new_course(scratch: &Scratch) -> (String, std::path::PathBuf) {
    let folder = scratch.dir.path().join("Courses/cs146");
    let (status, body) = send_json(
        scratch.app("127.0.0.1:50000"),
        "POST",
        "/api/workspaces",
        "127.0.0.1:8100",
        Some(serde_json::json!({
            "number": "CS 146", "name": "Data Structures", "folder": folder.to_string_lossy(),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let created: Value = serde_json::from_slice(&body).unwrap();
    (created["id"].as_str().unwrap().to_string(), folder)
}

async fn get_json(scratch: &Scratch, path: &str) -> (StatusCode, Value) {
    let (status, body) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        path,
        "127.0.0.1:8100",
    )
    .await;
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn an_opened_course_serves_its_identity_viewer_and_sign_in() {
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;

    let (status, info) = get_json(&scratch, &format!("/courses/{id}/api/workspace")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&info), schema_keys("WorkspaceInfo"));
    assert_eq!(info["id"], id.as_str());
    assert_eq!(info["course"]["number"], "CS 146");
    assert_eq!(info["event_cursor"], 0);

    let (status, viewer) = get_json(&scratch, &format!("/courses/{id}/api/me")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&viewer), schema_keys("Viewer"));
    assert_eq!(viewer["role"], "instructor");
    assert_eq!(viewer["login"], viewer["owner"]);
    assert_eq!(viewer["may_change_others"], true);

    let (status, auth) = get_json(&scratch, &format!("/courses/{id}/auth/me")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(auth["enabled"], false);

    // The server holds the course while it is open.
    assert!(matches!(
        gradercraft_core::course_service::lock_course(&folder),
        Err(gradercraft_core::course_service::LockError::InUse)
    ));

    let (status, missing) = get_json(&scratch, &format!("/courses/{id}/api/nothing")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(missing["detail"], "Not Found");
}

#[tokio::test]
async fn only_a_page_request_marks_the_course_opened() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let opened = || scratch.state.inner.registry.get(&id).unwrap().last_opened;
    get_json(&scratch, &format!("/courses/{id}/api/workspace")).await;
    assert_eq!(opened(), None);
    for path in [
        format!("/courses/{id}"),
        format!("/courses/{id}/"),
        format!("/courses/{id}/grade/a1"),
    ] {
        let (status, _) = send(
            scratch.app("127.0.0.1:50000"),
            "GET",
            &path,
            "127.0.0.1:8100",
        )
        .await;
        assert!(
            [StatusCode::OK, StatusCode::SERVICE_UNAVAILABLE].contains(&status),
            "{path}: {status}"
        );
    }
    assert!(opened().is_some());
}

#[tokio::test]
async fn course_pictures_come_only_from_its_assets_folder() {
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;
    let assets = folder.join(".gradercraft/assets");
    std::fs::create_dir_all(&assets).unwrap();
    let hash = "0123456789abcdef".repeat(4);
    // Each served with a fixed type from its extension, never guessed.
    for (extension, kind) in [
        ("png", "image/png"),
        ("pdf", "application/pdf"),
        ("jpg", "image/jpeg"),
    ] {
        let name = format!("{hash}.{extension}");
        std::fs::write(assets.join(&name), b"<html><script>1</script>").unwrap();
        let (status, headers, body) = raw(
            &scratch,
            "GET",
            &format!("/courses/{id}/api/assets/{name}"),
            Vec::new(),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{name}");
        assert_eq!(body, b"<html><script>1</script>");
        assert_eq!(headers["content-type"], kind, "{name}");
        assert_eq!(headers["x-content-type-options"], "nosniff", "{name}");
    }

    // A file of another kind or name is not served, even when it is there.
    for name in [
        format!("{hash}.html"),
        format!("{hash}.svg"),
        "q1.png".into(),
    ] {
        std::fs::write(assets.join(&name), b"<html></html>").unwrap();
    }
    for name in [
        format!("{hash}.html"),
        format!("{hash}.svg"),
        "q1.png".into(),
        format!("{}.png", "f".repeat(64)),
        "..%2Fworkspace.sqlite3".into(),
    ] {
        let (status, body) = get_json(&scratch, &format!("/courses/{id}/api/assets/{name}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{name}");
        assert_eq!(body["detail"], "Asset not found.");
    }
    // Every response is marked so, not only pictures.
    let (_, headers, _) = raw(&scratch, "GET", "/api/server", Vec::new()).await;
    assert_eq!(headers["x-content-type-options"], "nosniff");
}

#[tokio::test]
async fn an_unknown_unavailable_or_busy_course_is_refused() {
    let scratch = Scratch::new(None);
    let (status, body) = get_json(&scratch, "/courses/nope/api/workspace").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        body["detail"],
        "This course isn't registered with this server."
    );
    let (status, _) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        "/courses/nope/",
        "127.0.0.1:8100",
    )
    .await;
    assert!(
        [StatusCode::NOT_FOUND, StatusCode::SERVICE_UNAVAILABLE].contains(&status),
        "{status}"
    );

    // Another server holds the course.
    let (id, folder) = new_course(&scratch).await;
    let held = gradercraft_core::course_service::lock_course(&folder).unwrap();
    let (status, body) = get_json(&scratch, &format!("/courses/{id}/api/workspace")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body["detail"],
        "Another GraderCraft server is using this course. Close it there, then try again."
    );
    drop(held);

    // Its folder is gone (an unplugged drive).
    std::fs::rename(&folder, scratch.dir.path().join("elsewhere")).unwrap();
    let (status, body) = get_json(&scratch, &format!("/courses/{id}/api/workspace")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        body["detail"]
            .as_str()
            .unwrap()
            .starts_with("This course could not be opened.")
    );
}

/// The first chunk of a change-feed response.
async fn first_event_chunk(
    scratch: &Scratch,
    uri: &str,
    last_event_id: Option<&str>,
) -> (StatusCode, String) {
    use futures_util::StreamExt;
    let mut builder = Request::builder().uri(uri).header("host", "127.0.0.1:8100");
    if let Some(id) = last_event_id {
        builder = builder.header("last-event-id", id);
    }
    let response = scratch
        .app("127.0.0.1:50000")
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let mut stream = response.into_body().into_data_stream();
    let chunk = tokio::time::timeout(std::time::Duration::from_secs(5), stream.next())
        .await
        .expect("a first chunk")
        .map(|c| String::from_utf8(c.unwrap().to_vec()).unwrap())
        .unwrap_or_default();
    (status, chunk)
}

#[tokio::test]
async fn the_change_feed_sends_changes_after_the_cursor() {
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;
    let course = gradercraft_core::course::Course::open(&folder).unwrap();
    course
        .write(|db| {
            for question in ["q1", "q2"] {
                db.execute(
                    "INSERT INTO events (assignment_id, submission_id, question_id, revision, kind) \
                     VALUES ('a1', 1, ?1, 'r1', 'grade')",
                    [question],
                )?;
            }
            Ok(())
        })
        .unwrap();
    let feed = format!("/courses/{id}/api/events");

    let (status, chunk) = first_event_chunk(&scratch, &feed, None).await;
    assert_eq!(status, StatusCode::OK);
    let frames: Vec<&str> = chunk.split("\n\n").filter(|f| !f.is_empty()).collect();
    assert_eq!(frames.len(), 2, "{chunk}");
    assert!(frames[0].starts_with("id: 1\ndata: "), "{chunk}");
    let event: Value = serde_json::from_str(frames[1].split_once("data: ").unwrap().1).unwrap();
    assert_eq!(
        event,
        serde_json::json!({
            "kind": "grade", "cursor": 2, "assignment_id": "a1", "submission_id": 1,
            "question_id": "q2", "revision": "r1",
        })
    );

    let (_, chunk) = first_event_chunk(&scratch, &format!("{feed}?after=1"), None).await;
    assert!(chunk.starts_with("id: 2\n"), "{chunk}");
    // A reconnecting browser's Last-Event-ID wins over ?after=.
    let (_, chunk) = first_event_chunk(&scratch, &format!("{feed}?after=0"), Some("2")).await;
    assert_eq!(chunk, ": connected\n\n");

    let (status, body) = get_json(&scratch, &format!("{feed}?after=soon")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["query", "after"])
    );
    let (status, chunk) = first_event_chunk(&scratch, &feed, Some("later")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(chunk.contains("Invalid event cursor."));
}

#[tokio::test]
async fn freed_space_counts_the_course_files() {
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;
    std::fs::create_dir_all(folder.join(".gradercraft/assets")).unwrap();
    std::fs::write(folder.join(".gradercraft/assets/a.png"), [0u8; 5000]).unwrap();
    let (status, body) = get_json(&scratch, &format!("/api/workspaces/{id}/freed-space")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&body), schema_keys("FreedSpace"));
    assert!(body["bytes"].as_u64().unwrap() >= 5000);
    let (status, body) = get_json(&scratch, "/api/workspaces/nope/freed-space").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        body["detail"],
        "This course isn't registered with this server."
    );
}

#[tokio::test]
async fn deleting_needs_the_course_number_typed() {
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;
    let path = format!("/api/workspaces/{id}/delete");
    let host = "127.0.0.1:8100";
    let (status, body) = send_json(
        scratch.app("127.0.0.1:50000"),
        "POST",
        &path,
        host,
        Some(serde_json::json!({"number": "CS 147"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["detail"], "Type CS 146 to delete this course.");
    let (status, body) = send_json(
        scratch.app("127.0.0.1:50000"),
        "POST",
        &path,
        host,
        Some(serde_json::json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["body", "number"])
    );
    assert!(folder.join(".gradercraft/workspace.sqlite3").is_file());

    // Another server holds it.
    let held = gradercraft_core::course_service::lock_course(&folder).unwrap();
    let (status, body) = send_json(
        scratch.app("127.0.0.1:50000"),
        "POST",
        &path,
        host,
        Some(serde_json::json!({"number": " CS 146 "})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        body["detail"],
        "Another GraderCraft server is using this course. Close it there, then try again."
    );
    drop(held);
    assert_eq!(scratch.state.inner.registry.list().unwrap().len(), 1);
}

/// Quit stops a server whose page still listens to the change feed, a
/// connection that stays open by design. The desktop app closes its window
/// when the server has stopped, so a server that waits leaves it open.
#[tokio::test]
async fn quitting_does_not_wait_for_an_open_change_feed() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let shutdown = Arc::new(Notify::new());
    let scratch = Scratch::new(Some(shutdown.clone()));
    let (id, _) = new_course(&scratch).await;
    let listener = gradercraft_server::startup::listen(0).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(gradercraft_server::startup::run(
        listener,
        gradercraft_server::startup::Prepared {
            state: scratch.state.clone(),
            shutdown,
            forgotten: Vec::new(),
        },
        std::future::pending(),
    ));

    // A real connection: only those keep a server from stopping.
    let mut feed = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let request = format!(
        "GET /courses/{id}/api/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         Cookie: {}={}\r\n\r\n",
        owner_cookie_name(Some(&format!("127.0.0.1:{port}"))),
        scratch.owner_cookie()
    );
    feed.write_all(request.as_bytes()).await.unwrap();
    let mut start = [0u8; 12];
    feed.read_exact(&mut start).await.unwrap();
    assert_eq!(&start, b"HTTP/1.1 200");

    let (status, _) = send(
        scratch.app("127.0.0.1:50000"),
        "POST",
        "/api/server/quit",
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // Shorter than the server's own time limit: the feed itself must end.
    tokio::time::timeout(std::time::Duration::from_secs(3), server)
        .await
        .expect("the server stops while a feed is open")
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn deleting_an_open_course_closes_it_and_removes_its_files() {
    use futures_util::StreamExt;
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;
    std::fs::write(folder.join("notes.txt"), b"the teacher's own file").unwrap();

    // Open it, and keep a change feed open on it.
    let response = scratch
        .app("127.0.0.1:50000")
        .oneshot(
            Request::builder()
                .uri(format!("/courses/{id}/api/events"))
                .header("host", "127.0.0.1:8100")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let mut feed = response.into_body().into_data_stream();
    assert!(feed.next().await.is_some());

    let (status, body) = send_json(
        scratch.app("127.0.0.1:50000"),
        "POST",
        &format!("/api/workspaces/{id}/delete"),
        "127.0.0.1:8100",
        Some(serde_json::json!({"number": "CS 146"})),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "{}",
        String::from_utf8_lossy(&body)
    );

    // The feed ends at once rather than at the next heartbeat.
    let next = tokio::time::timeout(std::time::Duration::from_secs(5), feed.next())
        .await
        .expect("the feed ended");
    assert!(next.is_none());

    assert!(scratch.state.inner.registry.list().unwrap().is_empty());
    assert!(!folder.join(".gradercraft").exists());
    let leftovers: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(leftovers, vec![std::ffi::OsString::from("notes.txt")]);
    let (status, _) = get_json(&scratch, &format!("/courses/{id}/api/workspace")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_open_course_moves_to_a_new_folder() {
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;
    std::fs::write(folder.join("notes.txt"), b"mine").unwrap();
    let (status, _) = get_json(&scratch, &format!("/courses/{id}/api/workspace")).await;
    assert_eq!(status, StatusCode::OK);
    let path = format!("/api/workspaces/{id}/move");
    let host = "127.0.0.1:8100";

    // Refused: inside another place that is not empty.
    let full = scratch.dir.path().join("full");
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join("x"), b"x").unwrap();
    let (status, body) = send_json(
        scratch.app("127.0.0.1:50000"),
        "POST",
        &path,
        host,
        Some(serde_json::json!({"folder": full.to_string_lossy()})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["detail"], "Choose an empty folder, or a new one.");

    let target = scratch.dir.path().join("Elsewhere/CS 146");
    let (status, body) = send_json(
        scratch.app("127.0.0.1:50000"),
        "POST",
        &path,
        host,
        Some(serde_json::json!({"folder": target.to_string_lossy()})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(keys(&body), schema_keys("CourseStorage"));
    assert_eq!(body["is_default"], false);
    let moved = std::path::PathBuf::from(body["path"].as_str().unwrap());
    assert_eq!(moved, gradercraft_core::course_folder::resolved(&target));
    assert!(!folder.exists());
    assert_eq!(std::fs::read(moved.join("notes.txt")).unwrap(), b"mine");

    // The course opens again from its new folder.
    let (status, info) = get_json(&scratch, &format!("/courses/{id}/api/workspace")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(info["id"], id.as_str());
    assert_eq!(scratch.state.inner.registry.get(&id).unwrap().path, moved);
    assert!(moved.join(".gradercraft/service.lock").exists());
}

async fn call(
    scratch: &Scratch,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let (status, bytes) = send_json(
        scratch.app("127.0.0.1:50000"),
        method,
        path,
        "127.0.0.1:8100",
        body,
    )
    .await;
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

const QUIZ: &str =
    "---\ntitle: Quiz 1\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n";

#[tokio::test]
async fn assignments_are_created_listed_saved_and_deleted() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/assignments");

    let (status, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!((status, list), (StatusCode::OK, serde_json::json!([])));

    let (status, made) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "qa_markdown": QUIZ })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(keys(&made), schema_keys("Assignment"));
    assert_eq!(made["title"], "Quiz 1");
    let one = format!("{base}/{}", made["id"].as_str().unwrap());

    let (_, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!(list, serde_json::json!([made]));

    let changed = QUIZ.replace("Quiz 1", "Quiz 2");
    let (status, saved) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({ "qa_markdown": changed, "expected_qa_markdown": QUIZ })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&saved), schema_keys("AssignmentSaved"));
    assert_eq!(
        (saved["title"].as_str(), saved["regraded"].as_u64()),
        (Some("Quiz 2"), Some(0))
    );

    // Saved from a stale copy: refused.
    let (status, body) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({ "qa_markdown": QUIZ, "expected_qa_markdown": QUIZ })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body["detail"],
        "This assignment changed. Reopen it before saving."
    );

    let (status, bytes) = send(
        scratch.app("127.0.0.1:50000"),
        "DELETE",
        &one,
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!((status, bytes.len()), (StatusCode::NO_CONTENT, 0));
    let (status, body) = call(&scratch, "DELETE", &one, None).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment not found."))
    );
    let (_, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!(list, serde_json::json!([]));
}

#[tokio::test]
async fn a_bad_answer_key_is_refused_with_where_it_is() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/assignments");

    let (status, body) = call(&scratch, "POST", &base, Some(serde_json::json!({}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["body", "qa_markdown"])
    );

    let (status, body) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "qa_markdown": "---\ntitle: Empty\n---\n" })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("No grading questions found.")
        )
    );

    let (status, body) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "qa_markdown": "just words" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["detail"].as_str().unwrap().contains("line 1"),
        "{body}"
    );
    assert!(body.get("location").is_none(), "{body}");

    // A problem inside a question says where it is.
    let bad = "- (5 points) Parent\n  - (2 points) Child\n    - (1 points) Grandchild\n";
    let (status, body) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "qa_markdown": bad })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["location"]["line"], 2, "{body}");

    let (status, body) = call(
        &scratch,
        "PUT",
        &format!("{base}/nope"),
        Some(serde_json::json!({ "qa_markdown": QUIZ, "expected_qa_markdown": QUIZ })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment not found."))
    );
}

#[tokio::test]
async fn an_assignment_is_duplicated_under_a_new_title() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/assignments");
    let (_, made) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "qa_markdown": QUIZ })),
    )
    .await;
    let copy_path = format!("{base}/{}/duplicate", made["id"].as_str().unwrap());

    let (status, copy) = call(
        &scratch,
        "POST",
        &copy_path,
        Some(serde_json::json!({ "title": "Quiz 1 (copy)" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(keys(&copy), schema_keys("Assignment"));
    assert_eq!(copy["title"], "Quiz 1 (copy)");
    let (_, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!(list, serde_json::json!([made, copy]));

    let (status, body) = call(
        &scratch,
        "POST",
        &copy_path,
        Some(serde_json::json!({ "title": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"][0]["type"], "string_too_short");
    let (status, body) = call(
        &scratch,
        "POST",
        &copy_path,
        Some(serde_json::json!({ "title": "x".repeat(201) })),
    )
    .await;
    assert_eq!(
        (status, body["detail"][0]["type"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("string_too_long"))
    );
    let (status, body) = call(
        &scratch,
        "POST",
        &copy_path,
        Some(serde_json::json!({ "title": "   " })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("Enter an assignment name.")
        )
    );
    let (status, body) = call(
        &scratch,
        "POST",
        &format!("{base}/nope/duplicate"),
        Some(serde_json::json!({ "title": "X" })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment not found."))
    );
}

#[tokio::test]
async fn next_term_starts_a_new_course_with_the_chosen_assignments() {
    let scratch = Scratch::new(None);
    let (old, _) = new_course(&scratch).await;
    let base = format!("/courses/{old}/api/assignments");
    let (_, first) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "qa_markdown": QUIZ })),
    )
    .await;
    call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "qa_markdown": QUIZ.replace("Quiz 1", "Quiz 2") })),
    )
    .await;
    let folder = scratch.dir.path().join("Courses/cs146-spring");
    let path = format!("/api/workspaces/{old}/next-term");

    let (status, made) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({
            "number": "CS 146", "name": "Data Structures", "term": "spring", "year": 2027,
            "folder": folder.to_string_lossy(), "assignment_ids": [first["id"]],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    assert_eq!(keys(&made), schema_keys("WorkspaceSummary"));
    assert_ne!(made["id"], old);
    let (_, list) = call(
        &scratch,
        "GET",
        &format!("/courses/{}/api/assignments", made["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(list.as_array().map(|l| l.len()), Some(1));
    assert_eq!(list[0]["title"], "Quiz 1");

    // An assignment not in the old course: 404, and no course is left behind.
    let other = scratch.dir.path().join("Courses/other");
    let (status, body) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({
            "number": "CS 147", "name": "X", "folder": other.to_string_lossy(), "assignment_ids": ["nope"],
        })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment not found: nope"))
    );
    assert!(!other.exists());
    let (_, courses) = call(&scratch, "GET", "/api/workspaces", None).await;
    assert_eq!(courses.as_array().map(|c| c.len()), Some(2));

    let (status, body) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "number": "A", "name": "B", "assignment_ids": "all" })),
    )
    .await;
    assert_eq!(
        (status, body["detail"][0]["type"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("list_type"))
    );
    let (status, body) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "number": "A", "name": "B", "extra": 1 })),
    )
    .await;
    assert_eq!(
        (status, body["detail"][0]["type"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("extra_forbidden"))
    );
    let (status, _) = call(
        &scratch,
        "POST",
        "/api/workspaces/unknown/next-term",
        Some(serde_json::json!({ "number": "A", "name": "B" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A request with a raw body (a roster CSV, or JSON that is not JSON).
async fn call_raw(
    scratch: &Scratch,
    method: &str,
    path: &str,
    content_type: &str,
    body: Vec<u8>,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "127.0.0.1:8100")
        .header("content-type", content_type)
        .body(Body::from(body))
        .unwrap();
    let response = scratch
        .app("127.0.0.1:50000")
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

const ROSTER: &str =
    "First Name,Last Name,SID,Email\nAda,Lovelace,1001,ada@x.edu\nGrace,Hopper,1002,\n";

#[tokio::test]
async fn students_are_added_listed_edited_and_removed() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/roster");

    let (status, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!((status, list), (StatusCode::OK, serde_json::json!([])));

    let (status, ada) = call(
        &scratch,
        "POST",
        &format!("{base}/students"),
        Some(serde_json::json!({
            "sid": " 1001 ", "first_name": "Ada", "last_name": "Lovelace", "email": "ADA@x.edu",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(keys(&ada), schema_keys("Student"));
    assert_eq!(
        (
            ada["sid"].as_str(),
            ada["email"].as_str(),
            ada["revision"].as_i64()
        ),
        (Some("1001"), Some("ada@x.edu"), Some(1))
    );
    let one = format!("{base}/students/{}", ada["id"].as_str().unwrap());

    let (_, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!(list, serde_json::json!([ada]));
    for student in list.as_array().unwrap() {
        assert_eq!(keys(student), schema_keys("Student"));
    }

    let (status, changed) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({
            "sid": "1001", "first_name": "Ada", "last_name": "King", "expected_revision": 1,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&changed), schema_keys("StudentChange"));
    assert_eq!(
        (
            changed["revision"].as_i64(),
            changed["renamed"].as_i64(),
            changed["email"].is_null()
        ),
        (Some(2), Some(0), true)
    );

    let (status, gone) = call(&scratch, "DELETE", &one, None).await;
    assert_eq!((status, gone), (StatusCode::NO_CONTENT, Value::Null));
    let (_, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!(list, serde_json::json!([]));
    let (_, events) = get_json(&scratch, &format!("/courses/{id}/api/workspace")).await;
    assert_eq!(events["event_cursor"], 3);
}

#[tokio::test]
async fn student_requests_that_are_wrong_say_what_is() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/roster/students");
    let ada = serde_json::json!({"sid": "1", "first_name": "Ada", "email": "a@x.edu"});
    let (_, made) = call(&scratch, "POST", &base, Some(ada)).await;
    let one = format!("{base}/{}", made["id"].as_str().unwrap());

    // 422: fields, in the shape the web app reads.
    let (status, body) = call(&scratch, "POST", &base, Some(serde_json::json!({}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"][0]["type"], "missing");
    assert_eq!(body["detail"][0]["loc"], serde_json::json!(["body", "sid"]));
    let (_, body) = call(
        &scratch,
        "POST",
        &base,
        Some(
            serde_json::json!({"sid": "9", "first_name": "a\tb", "last_name": 5, "email": "nope"}),
        ),
    )
    .await;
    let found: Vec<(&str, &str)> = body["detail"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["type"].as_str().unwrap(), e["msg"].as_str().unwrap()))
        .collect();
    assert_eq!(
        found,
        [
            (
                "control_character",
                "First name can't contain line breaks or tabs."
            ),
            ("string_type", "Input should be a valid string"),
            ("email", "nope isn't a valid email address."),
        ]
    );
    let (_, body) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({"sid": "9"})),
    )
    .await;
    assert_eq!(
        (
            body["detail"][0]["type"].as_str(),
            body["detail"][0]["msg"].as_str()
        ),
        (Some("missing_name"), Some("Enter a first or last name."))
    );
    let (_, body) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({"sid": " ", "last_name": "x"})),
    )
    .await;
    assert_eq!(body["detail"][0]["msg"], "Enter an SID.");
    let (status, body) = call_raw(&scratch, "POST", &base, "application/json", b"{".to_vec()).await;
    assert_eq!(
        (status, body["detail"][0]["type"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("json_invalid"))
    );
    let (status, body) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({"sid": "1", "first_name": "A"})),
    )
    .await;
    assert_eq!(
        (status, body["detail"][0]["loc"].clone()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            serde_json::json!(["body", "expected_revision"])
        )
    );

    // 409: an ID or email another student has names the field; a stale edit.
    let (status, body) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({"sid": "1", "first_name": "B"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body["detail"],
        serde_json::json!([{"loc": ["body", "sid"], "msg": "SID 1 already belongs to Ada.", "type": "conflict"}])
    );
    let (status, body) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({"sid": "2", "first_name": "B", "email": "a@x.edu"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["body", "email"])
    );
    assert_eq!(
        body["detail"][0]["msg"],
        "a@x.edu already belongs to Ada (SID 1)."
    );
    let (status, body) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({"sid": "1", "first_name": "A", "expected_revision": 5})),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("Someone else changed this student while you were editing.")
        )
    );

    // 404: a student that is gone.
    let gone = format!("{base}/nope");
    let (status, body) = call(
        &scratch,
        "PUT",
        &gone,
        Some(serde_json::json!({"sid": "1", "first_name": "A", "expected_revision": 1})),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::NOT_FOUND,
            Some("This student is no longer on the roster.")
        )
    );
    let (status, body) = call(&scratch, "DELETE", &gone, None).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::NOT_FOUND,
            Some("This student is no longer on the roster.")
        )
    );
}

#[tokio::test]
async fn a_roster_file_is_previewed_then_imported() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/roster");
    let csv = |text: &str| text.as_bytes().to_vec();

    let (status, preview) = call_raw(
        &scratch,
        "POST",
        &format!("{base}/import/preview"),
        "text/csv",
        csv(ROSTER),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&preview), schema_keys("RosterImport"));
    assert_eq!(preview["added"].as_array().map(Vec::len), Some(2));
    assert_eq!(keys(&preview["added"][0]), schema_keys("StudentDetails"));
    let (_, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!(list, serde_json::json!([]), "a preview changes nothing");

    let fingerprint = preview["fingerprint"].as_str().unwrap().to_string();
    let import = format!("{base}/import?expected={fingerprint}");
    let (status, done) = call_raw(&scratch, "POST", &import, "text/csv", csv(ROSTER)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(done, preview);
    let (_, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!(list.as_array().map(Vec::len), Some(2));
    assert_eq!(list[0]["last_name"], "Hopper");

    // The same file again changes nothing; a change shows as an update.
    let (_, again) = call_raw(
        &scratch,
        "POST",
        &format!("{base}/import/preview"),
        "text/csv",
        csv(ROSTER),
    )
    .await;
    assert_eq!(
        (
            again["added"].as_array().map(Vec::len),
            again["unchanged"].as_i64()
        ),
        (Some(0), Some(2))
    );
    let edited = ROSTER.replace("Grace", "Grace M.");
    let (_, update) = call_raw(
        &scratch,
        "POST",
        &format!("{base}/import/preview"),
        "text/csv",
        csv(&edited),
    )
    .await;
    assert_eq!(keys(&update["updated"][0]), schema_keys("RosterUpdate"));
    assert_eq!(update["updated"][0]["after"]["first_name"], "Grace M.");
}

#[tokio::test]
async fn a_roster_file_with_problems_or_a_stale_preview_is_refused() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/roster");
    let csv = |text: &str| text.as_bytes().to_vec();
    let preview_path = format!("{base}/import/preview");

    // Problems are listed by the preview (200) and refuse the import (422).
    let bad = "First Name,Last Name,SID\nAda,Lovelace,1\nNo,Id,\n";
    let (status, preview) = call_raw(&scratch, "POST", &preview_path, "text/csv", csv(bad)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&preview["problems"][0]), schema_keys("RosterProblem"));
    assert_eq!(
        (
            preview["problems"][0]["row"].as_i64(),
            preview["problems"][0]["message"].as_str()
        ),
        (Some(3), Some("Enter an SID."))
    );
    let fingerprint = preview["fingerprint"].as_str().unwrap();
    let (status, body) = call_raw(
        &scratch,
        "POST",
        &format!("{base}/import?expected={fingerprint}"),
        "text/csv",
        csv(bad),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("Fix the problems in this file, then import it again.")
        )
    );
    let (_, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!(list, serde_json::json!([]));

    // A file that is not a roster at all is a problem without a row.
    let (status, preview) = call_raw(
        &scratch,
        "POST",
        &preview_path,
        "text/csv",
        csv("Name\nAda\n"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(preview["problems"][0]["row"].is_null());
    let (_, preview) = call_raw(
        &scratch,
        "POST",
        &preview_path,
        "text/csv",
        vec![0xff, 0xfe],
    )
    .await;
    assert!(
        preview["problems"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("This file isn't UTF-8")
    );
    let (_, preview) = call_raw(
        &scratch,
        "POST",
        &preview_path,
        "text/csv",
        vec![b'a'; 2_000_001],
    )
    .await;
    assert!(
        preview["problems"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("This file is over 2 MB")
    );

    // A preview that no longer matches: 409; no `expected`: 422.
    let (status, body) = call_raw(
        &scratch,
        "POST",
        &format!("{base}/import?expected=old"),
        "text/csv",
        csv(ROSTER),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("The roster changed after you reviewed this file.")
        )
    );
    let (status, body) = call_raw(
        &scratch,
        "POST",
        &format!("{base}/import"),
        "text/csv",
        csv(ROSTER),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["query", "expected"])
    );
}

// The assignment editor's drafts.

#[tokio::test]
async fn a_draft_is_previewed_with_notes_or_refused_with_where() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let path = format!("/courses/{id}/api/drafts/preview");

    let source = "---\ntitle: Quiz\nunsupported: value\n---\n\n- (2 points) Name the process.\n  Keep the explanation brief.\n  - **Answer**\n    - Scheduling\n  - **Expected**\n    - Something\n";
    let (status, preview) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "qa_markdown": source })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(keys(&preview), schema_keys("QAPreview"));
    assert_eq!(
        preview["notes"],
        serde_json::json!([
            { "line": 3, "kind": "ignored", "message": "Ignored: 'unsupported' is not a supported setting." },
            { "line": 7, "kind": "continuation", "message": "Joined to line 6. Start it with '- ' to make a new item." },
            { "line": 10, "kind": "ignored", "message": "Ignored: 'Expected' sections are not used for grading." },
        ])
    );
    let question = &preview["document"]["questions"][0];
    assert_eq!(
        question["prompt"],
        "Name the process.\nKeep the explanation brief."
    );
    assert_eq!(question["answers"], serde_json::json!(["Scheduling"]));

    // A rubric problem in version B says where it is.
    let versions = "## Version A\n- (10 points) Valid question\n  - **Answer**\n    - Yes\n\n## Version B\n- (0 points) Broken question\n  - **Rubric**\n    - Correct (10)\n    - Partially Correct (0)\n    - Incorrect (0)\n";
    let (status, refused) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "qa_markdown": versions })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused,
        serde_json::json!({
            "detail": "question 'q1' rubric item 'Correct' must stay within -0 to +0 points",
            "location": { "line": 9, "version": "B", "question_path": [0], "rubric_path": [0] },
        })
    );

    // A question with one choice is located at its line.
    let (status, refused) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({
            "qa_markdown": "- (10 points) Question\n  - **Choices**\n    - A. Only choice\n",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused["location"],
        serde_json::json!({ "line": 1, "version": "", "question_path": [0], "rubric_path": null })
    );

    // A frontmatter problem points at its setting.
    for value in ["1.5", "3", "invalid", "nan"] {
        let source = format!(
            "---\ntitle: Quiz\nquestions_start_page: {value}\n---\n- (2 points) Name the process.\n  - **Answer**\n    - Scheduling\n"
        );
        let (status, refused) = call(
            &scratch,
            "POST",
            &path,
            Some(serde_json::json!({ "qa_markdown": source })),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            refused,
            serde_json::json!({
                "detail": format!("questions_start_page must be 1 or 2, got '{value}'"),
                "location": { "line": 3, "version": "", "question_path": [], "rubric_path": null },
            })
        );
    }

    // No questions: refused without a location; a missing field: 422 issues.
    let (status, refused) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "qa_markdown": "---\ntitle: Empty\n---\n" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused,
        serde_json::json!({ "detail": "No grading questions found." })
    );
    let (status, refused) = call(&scratch, "POST", &path, Some(serde_json::json!({}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused["detail"][0]["loc"],
        serde_json::json!(["body", "qa_markdown"])
    );
}

/// The web editor marks a question select all, without a correct choice, and
/// the key check of the saved assignment says that it is still open.
#[tokio::test]
async fn select_all_without_an_answer_is_kept_and_pointed_out() {
    let scratch = Scratch::new(None);
    let key =
        "---\ntitle: Quiz\n---\n\n- (2 points) Primes\n  - **Choices**\n    - A) 2\n    - B) 4\n";
    let (base, one, _) = assignment_with(&scratch, key).await;
    let (_, qa) = call(&scratch, "GET", &format!("{one}/qa"), None).await;
    let question = &qa["document"]["questions"][0];
    // Left out while it is not set, as in keys written before it existed.
    assert_eq!(question.get("select_all"), None);
    let mut edit = serde_json::json!({ "select_all": true });
    for field in ["source_line", "prompt", "points", "answers", "rubric"] {
        edit[field] = question[field].clone();
    }
    edit["rubric"] = serde_json::json!([]);
    let (status, result) = call(
        &scratch,
        "POST",
        &format!("{base}/drafts/edit"),
        Some(serde_json::json!({ "qa_markdown": key, "edits": [edit] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    let edited = &result["preview"]["document"]["questions"][0];
    assert_eq!(edited["select_all"], true);
    assert_eq!(edited["correct_choice_labels"], serde_json::json!([]));
    let (_, check) = call(&scratch, "GET", &format!("{one}/key-check"), None).await;
    let problem = &check["problems"][0];
    assert_eq!(problem["question_id"], "q1");
    assert!(
        problem["message"]
            .as_str()
            .unwrap()
            .contains("no correct choice yet")
    );
}

#[tokio::test]
async fn an_edit_comes_back_with_its_preview_or_why_it_does_not_read() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let preview_path = format!("/courses/{id}/api/drafts/preview");
    let edit_path = format!("/courses/{id}/api/drafts/edit");
    let pick = |question: &Value, changes: Value| {
        let mut edit = serde_json::json!({});
        for key in ["source_line", "prompt", "points", "answers", "rubric"] {
            edit[key] = question[key].clone();
        }
        for (key, value) in changes.as_object().unwrap() {
            edit[key] = value.clone();
        }
        edit
    };

    // Answer space and new page are set and removed.
    let source = "---\ntitle: Space\n---\n\n- (2 points) One\n- (2 points) Two\n  - **Space**\n    - 4 lines\n";
    let (_, preview) = call(
        &scratch,
        "POST",
        &preview_path,
        Some(serde_json::json!({ "qa_markdown": source })),
    )
    .await;
    let questions = preview["document"]["questions"].as_array().unwrap().clone();
    assert_eq!(
        (&questions[1]["space"], &questions[1]["new_page"]),
        (&serde_json::json!(4), &serde_json::json!(false))
    );
    let (status, result) = call(
        &scratch,
        "POST",
        &edit_path,
        Some(serde_json::json!({
            "qa_markdown": source,
            "edits": [
                pick(&questions[0], serde_json::json!({ "space": "rest", "new_page": true })),
                pick(&questions[1], serde_json::json!({ "space": "auto" })),
            ],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert_eq!(keys(&result), schema_keys("VisualEditResult"));
    assert_eq!(result["validation_error"], Value::Null);
    let edited = &result["preview"]["document"]["questions"];
    assert_eq!(
        (&edited[0]["space"], &edited[0]["new_page"]),
        (&serde_json::json!("rest"), &serde_json::json!(true))
    );
    assert_eq!(edited[1]["space"], Value::Null);

    // A rubric change that no longer reads is located after lines shift.
    let nested = "- (10 points) Parent\n  - (10 points) Child\n    - **Rubric**\n      - Bonus\n        - Extra (2)\n      - Correct (0)\n      - Partially Correct\n        - Missing step (-4)\n        - Another step (-6)\n      - Incorrect (-10)\n";
    let (_, preview) = call(
        &scratch,
        "POST",
        &preview_path,
        Some(serde_json::json!({ "qa_markdown": nested })),
    )
    .await;
    let mut child = preview["document"]["questions"][0]["subquestions"][0].clone();
    child["rubric"][2]["subitems"][1]["points_delta"] = serde_json::json!(-20);
    let (status, result) = call(
        &scratch,
        "POST",
        &edit_path,
        Some(serde_json::json!({
            "qa_markdown": nested,
            "metadata": { "title": "New title", "instructions": "New instructions" },
            "edits": [{
                "source_line": 2,
                "prompt": child["prompt"],
                "points": child["points"],
                "answers": child["answers"],
                "rubric": child["rubric"],
            }],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert_eq!(
        result["validation_error"],
        "subquestion 'q1a' rubric item 'Another step' must stay within -10 to +10 points"
    );
    assert_eq!(
        result["validation_location"],
        serde_json::json!({ "line": 14, "version": "", "question_path": [0, 0], "rubric_path": [2, 1] })
    );
    assert_eq!(result["preview"], Value::Null);
    let line = result["qa_markdown"]
        .as_str()
        .unwrap()
        .lines()
        .nth(13)
        .unwrap()
        .trim()
        .to_string();
    assert_eq!(line, "- Another step (-20)");

    // Edits that do not fit the model are a 422 list; points must be whole
    // or half.
    let (status, refused) = call(
        &scratch,
        "POST",
        &edit_path,
        Some(serde_json::json!({ "qa_markdown": source })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        refused["detail"][0]["msg"]
            .as_str()
            .unwrap()
            .contains("edits"),
        "{refused}"
    );
    let (status, refused) = call(
        &scratch,
        "POST",
        &edit_path,
        Some(serde_json::json!({
            "qa_markdown": source,
            "edits": [pick(&questions[0], serde_json::json!({ "points": 1.25 }))],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        refused["detail"][0]["msg"]
            .as_str()
            .unwrap()
            .contains("whole or half"),
        "{refused}"
    );
}

#[tokio::test]
async fn a_drafts_pdf_and_layout_answer_in_either_order() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let drafts = format!("/courses/{id}/api/drafts");
    let body = serde_json::json!({ "qa_markdown":
        "---\ntitle: Quiz\nsubtitle: Unit 3\npage_numbers: page_of\nfooter: Good luck\nname_position: right\ncover_page: yes\n---\n\n- (2 points) a\n" });
    let body = serde_json::to_vec(&body).unwrap();
    for order in [["pdf", "layout"], ["layout", "pdf"]] {
        for name in order {
            let path = format!("{drafts}/{name}");
            let request = Request::builder()
                .method("POST")
                .uri(&path)
                .header("host", "127.0.0.1:8100")
                .header("content-type", "application/json")
                .body(Body::from(body.clone()))
                .unwrap();
            let response = scratch
                .app("127.0.0.1:50000")
                .oneshot(request)
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            if name == "pdf" {
                assert!(bytes.starts_with(b"%PDF"));
            } else {
                let layout: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(keys(&layout), schema_keys("AssignmentLayout"));
            }
        }
    }
}

#[tokio::test]
async fn points_are_balanced_to_a_total_or_refused_with_why() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let path = format!("/courses/{id}/api/drafts/balance-points");

    let (status, result) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({
            "target": 100,
            "questions": [
                { "points": 2 },
                { "points": 4, "parts": [1, 3] },
                { "points": 5, "pinned": true },
            ],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert_eq!(keys(&result), schema_keys("BalancePointsResult"));
    assert_eq!(
        keys(&result["questions"][0]),
        schema_keys("BalancedQuestion")
    );
    assert_eq!(
        result,
        serde_json::json!({ "questions": [
            { "points": 31.5, "parts": [] },
            { "points": 63.5, "parts": [16, 47.5] },
            { "points": 5, "parts": [] },
        ]})
    );

    let (_, even) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "target": 10, "mode": "even", "questions": [{ "points": 1 }, { "points": 9 }] })),
    )
    .await;
    assert_eq!(even["questions"][0]["points"], 5);
    assert_eq!(even["questions"][1]["points"], 5);

    let (status, refused) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "target": 10.25, "questions": [{ "points": 1 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused["detail"],
        "The total must be a multiple of 0.5 points."
    );

    let (status, refused) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "target": 0, "mode": "random", "questions": [{ "points": -1 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let locs: Vec<&Value> = refused["detail"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| &i["loc"])
        .collect();
    assert_eq!(
        locs,
        [
            &serde_json::json!(["body", "target"]),
            &serde_json::json!(["body", "mode"]),
            &serde_json::json!(["body", "questions", 0, "points"]),
        ]
    );
    assert_eq!(
        refused["detail"][0]["msg"],
        "Input should be greater than 0"
    );
}

// ---- The answer key, read and written -------------------------

const PARTS_KEY: &str = "---\ntitle: Midterm\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n\n- (6 points) Answer both.\n  - (3 points) Name a metal.\n    - **Answer**\n      - iron\n  - (3 points) Name a gas.\n";

/// A course with one assignment made from `key`: (its URL, its id).
async fn assignment_with(scratch: &Scratch, key: &str) -> (String, String, std::path::PathBuf) {
    let (id, folder) = new_course(scratch).await;
    let base = format!("/courses/{id}/api");
    let (status, made) = call(
        scratch,
        "POST",
        &format!("{base}/assignments"),
        Some(serde_json::json!({ "qa_markdown": key })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let one = format!("{base}/assignments/{}", made["id"].as_str().unwrap());
    (base, one, folder)
}

/// Take an assignment's outline away, as when its PDF could not be made: every
/// assignment made from a key has one otherwise.
fn without_outline(folder: &std::path::Path, one: &str) {
    let id = one.rsplit('/').next().unwrap().to_string();
    exec_sql(folder, "DELETE FROM outlines WHERE assignment_id=?1", &[id]);
}

/// Put a paper with these points per question into the course database.
fn add_paper(folder: &std::path::Path, assignment_id: &str, id: i64, scores: &[(&str, f64)]) {
    let course = gradercraft_core::course::Course::open(folder).unwrap();
    course
        .write(|db| {
            db.execute(
                "INSERT INTO submissions (assignment_id, id, original, version, source_key) \
                 VALUES (?1, ?2, '{\"student_name\": \"Ann\"}', NULL, ?3)",
                rusqlite_params(assignment_id, id),
            )?;
            for (question, points) in scores {
                db.execute(
                    "INSERT INTO answers (assignment_id, submission_id, question_id, value) \
                     VALUES (?1, ?2, ?3, ?4)",
                    [
                        assignment_id,
                        &id.to_string(),
                        question,
                        &format!("{{\"points_awarded\": {points}}}"),
                    ],
                )?;
            }
            Ok(())
        })
        .unwrap();
}

fn rusqlite_params(assignment_id: &str, id: i64) -> [String; 3] {
    [
        assignment_id.to_string(),
        id.to_string(),
        format!("scan-{id}"),
    ]
}

#[tokio::test]
async fn the_answer_key_and_its_progress_are_read() {
    let scratch = Scratch::new(None);
    let (base, one, folder) = assignment_with(&scratch, PARTS_KEY).await;
    let assignment_id = one.rsplit('/').next().unwrap().to_string();

    let (status, summaries) = call(
        &scratch,
        "GET",
        &format!("{base}/assignment-summaries"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&summaries[0]), schema_keys("AssignmentSummary"));
    assert_eq!(summaries[0]["title"], "Midterm");
    assert_eq!(summaries[0]["question_count"], 3);
    assert_eq!(summaries[0]["possible_points"], 8.0);
    assert_eq!(summaries[0]["submission_count"], 0);
    assert_eq!(summaries[0]["average_percent"], Value::Null);

    let (status, qa) = call(&scratch, "GET", &format!("{one}/qa"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&qa), schema_keys("QAPreview"));
    assert_eq!(qa["document"]["title"], "Midterm");

    let (status, source) = call(&scratch, "GET", &format!("{one}/source"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&source), schema_keys("AssignmentInput"));
    assert_eq!(source["qa_markdown"], PARTS_KEY);

    let (status, fields) = call(&scratch, "GET", &format!("{one}/answer-fields"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fields.as_array().unwrap().len(), 3);
    assert_eq!(keys(&fields[0]), schema_keys("AnswerFieldInfo"));
    let labels: Vec<&str> = fields
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["1", "2a", "2b"]);
    assert_eq!(fields[0]["version"], Value::Null);
    assert_eq!(fields[0]["answers"], serde_json::json!(["2"]));
    assert_eq!(fields[1]["question_id"], "q2a");

    let (status, check) = call(&scratch, "GET", &format!("{one}/key-check"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&check), schema_keys("KeyCheckResult"));
    assert_eq!(check["errors"], serde_json::json!([]));
    // The last part has no answer and no rubric.
    assert_eq!(keys(&check["problems"][0]), schema_keys("KeyProblem"));
    assert_eq!(check["problems"][0]["question_id"], "q2b");

    // With no papers: every question is listed, none graded.
    let (status, stats) = call(&scratch, "GET", &format!("{one}/statistics"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&stats[0]), schema_keys("AssignmentVersionStatistics"));
    assert_eq!(keys(&stats[0]["scores"]), schema_keys("QuestionStatistics"));
    assert_eq!(
        keys(&stats[0]["questions"][0]),
        schema_keys("AssignmentQuestionStatistics")
    );
    assert_eq!(stats[0]["version"], Value::Null);
    assert_eq!(stats[0]["questions"].as_array().unwrap().len(), 3);
    assert_eq!(stats[0]["scores"]["graded_count"], 0);

    // Two papers: one graded in full, one in part.
    add_paper(
        &folder,
        &assignment_id,
        1,
        &[("q1", 2.0), ("q2a", 3.0), ("q2b", 1.0)],
    );
    add_paper(&folder, &assignment_id, 2, &[("q1", 1.0)]);
    let (_, summaries) = call(
        &scratch,
        "GET",
        &format!("{base}/assignment-summaries"),
        None,
    )
    .await;
    assert_eq!(summaries[0]["submission_count"], 2);
    assert_eq!(summaries[0]["graded_submission_count"], 1);
    assert_eq!(summaries[0]["response_count"], 6);
    assert_eq!(summaries[0]["graded_response_count"], 4);
    assert_eq!(summaries[0]["average_percent"], 75.0);
    let (_, stats) = call(&scratch, "GET", &format!("{one}/statistics"), None).await;
    assert_eq!(stats[0]["partial_count"], 1);
    assert_eq!(stats[0]["ungraded_count"], 0);
    assert_eq!(stats[0]["scores"]["average"], 6.0);
    assert_eq!(stats[0]["questions"][1]["parent_id"], "q2");
    assert_eq!(stats[0]["questions"][0]["submission_id"], 1);

    for suffix in ["qa", "source", "answer-fields", "key-check", "statistics"] {
        let (status, body) = call(
            &scratch,
            "GET",
            &format!("{base}/assignments/nope/{suffix}"),
            None,
        )
        .await;
        assert_eq!(
            (status, body["detail"].as_str()),
            (StatusCode::NOT_FOUND, Some("Assignment not found.")),
            "{suffix}"
        );
    }
}

#[tokio::test]
async fn a_whole_answer_key_is_replaced_only_from_the_key_it_started_from() {
    let scratch = Scratch::new(None);
    let (base, one, _) = assignment_with(&scratch, QUIZ).await;
    let path = format!("{one}/answer-key");
    let changed = QUIZ.replace("Quiz 1", "Quiz 2");

    let (status, saved) = call(
        &scratch,
        "PUT",
        &path,
        Some(serde_json::json!({ "qa_markdown": changed, "expected_qa_markdown": QUIZ })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(keys(&saved), schema_keys("AnswerKeyReplaced"));
    assert_eq!(
        (saved["refreshed"].as_u64(), saved["regraded"].as_u64()),
        (Some(0), Some(0))
    );
    let (_, source) = call(&scratch, "GET", &format!("{one}/source"), None).await;
    assert_eq!(source["qa_markdown"], changed);
    let (_, list) = call(&scratch, "GET", &format!("{base}/assignments"), None).await;
    assert_eq!(list[0]["title"], "Quiz 2");

    // From a stale copy.
    let (status, body) = call(
        &scratch,
        "PUT",
        &path,
        Some(serde_json::json!({ "qa_markdown": QUIZ, "expected_qa_markdown": QUIZ })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body["detail"],
        "The answer key changed since this edit started. Read it again and retry."
    );

    // A key that cannot be read says where; fields are required.
    let (status, body) = call(
        &scratch,
        "PUT",
        &path,
        Some(serde_json::json!({ "qa_markdown": "just words", "expected_qa_markdown": changed })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["detail"].as_str().unwrap().contains("line 1"),
        "{body}"
    );
    let (status, body) = call(&scratch, "PUT", &path, Some(serde_json::json!({}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["body", "qa_markdown"])
    );
    let (status, body) = call(
        &scratch,
        "PUT",
        &format!("{base}/assignments/nope/answer-key"),
        Some(serde_json::json!({ "qa_markdown": QUIZ, "expected_qa_markdown": QUIZ })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment not found."))
    );
}

#[tokio::test]
async fn one_questions_rubric_is_saved_against_the_rubric_it_started_from() {
    let scratch = Scratch::new(None);
    let (base, one, _) = assignment_with(&scratch, PARTS_KEY).await;
    let rubric = serde_json::json!([
        { "label": "Correct", "points_delta": 0 },
        { "label": "Partially Correct", "points_delta": -1 },
        { "label": "Incorrect", "points_delta": -2 },
    ]);
    let path = format!("{one}/questions/q1/rubric");

    let (status, result) = call(
        &scratch,
        "PUT",
        &path,
        Some(serde_json::json!({ "rubric": rubric, "expected_rubric": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert_eq!(keys(&result), schema_keys("RubricEditResult"));
    assert_eq!(result["changed"], true);
    assert_eq!(result["regraded"], 0);
    let (_, source) = call(&scratch, "GET", &format!("{one}/source"), None).await;
    assert!(
        source["qa_markdown"]
            .as_str()
            .unwrap()
            .contains("Partially Correct")
    );
    // Everything else in the key is as it was.
    assert!(
        source["qa_markdown"]
            .as_str()
            .unwrap()
            .contains("Name a metal.")
    );

    // The same rubric again changes nothing.
    let (status, result) = call(
        &scratch,
        "PUT",
        &path,
        Some(serde_json::json!({ "rubric": rubric, "expected_rubric": rubric })),
    )
    .await;
    assert_eq!(
        (status, &result["changed"]),
        (StatusCode::OK, &Value::Bool(false))
    );

    // Another editor saved first.
    let (status, body) = call(
        &scratch,
        "PUT",
        &path,
        Some(serde_json::json!({ "rubric": [], "expected_rubric": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        body["detail"]
            .as_str()
            .unwrap()
            .contains("changed somewhere else"),
        "{body}"
    );

    // Answers are not edited here; a question with parts is graded by its parts.
    let (status, body) = call(
        &scratch,
        "PUT",
        &path,
        Some(serde_json::json!({ "rubric": rubric, "expected_rubric": rubric, "answers": ["x"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        body["detail"]
            .as_str()
            .unwrap()
            .starts_with("Accepted answers"),
        "{body}"
    );
    let (status, body) = call(
        &scratch,
        "PUT",
        &format!("{one}/questions/q2/rubric"),
        Some(serde_json::json!({ "rubric": rubric, "expected_rubric": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["detail"]
            .as_str()
            .unwrap()
            .contains("graded by its parts"),
        "{body}"
    );
    let (status, body) = call(
        &scratch,
        "PUT",
        &format!("{one}/questions/q9/rubric"),
        Some(serde_json::json!({ "rubric": rubric, "expected_rubric": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    // A body of the wrong shape, and an assignment that is not there.
    let (status, body) = call(
        &scratch,
        "PUT",
        &path,
        Some(serde_json::json!({ "rubric": 3 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["detail"].is_array(), "{body}");
    let (status, body) = call(
        &scratch,
        "PUT",
        &format!("{base}/assignments/nope/questions/q1/rubric"),
        Some(serde_json::json!({ "rubric": [], "expected_rubric": [] })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment not found."))
    );
}

#[tokio::test]
async fn versions_are_added_and_removed_until_papers_arrive() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    let assignment_id = one.rsplit('/').next().unwrap().to_string();
    let path = format!("{one}/versions");

    let (status, outline) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "label": "B", "copy_from": "A" })),
    )
    .await;
    // An unversioned key becomes version A first, so copying from A works.
    assert_eq!(status, StatusCode::CREATED, "{outline}");
    assert_eq!(keys(&outline), schema_keys("AssignmentOutline"));
    assert_eq!(outline["version"], "B");
    assert_eq!(outline["versions"], serde_json::json!(["A", "B"]));
    assert_eq!(outline["outline"]["questions"].as_array().unwrap().len(), 1);
    assert_eq!(outline["lock"], Value::Null);
    let (_, source) = call(&scratch, "GET", &format!("{one}/source"), None).await;
    assert!(
        source["qa_markdown"]
            .as_str()
            .unwrap()
            .contains("Version B")
    );

    let (status, outline) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "label": "C" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(outline["outline"]["questions"], serde_json::json!([]));

    for (body, message) in [
        (
            serde_json::json!({ "label": "A" }),
            "Version A already exists.",
        ),
        (
            serde_json::json!({ "label": "D", "copy_from": "Z" }),
            "Version Z does not exist.",
        ),
        (
            serde_json::json!({ "label": "a/b" }),
            "Name versions with up to 20 letters, digits, spaces, or dashes.",
        ),
    ] {
        let (status, body) = call(&scratch, "POST", &path, Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["detail"], message);
    }
    let (status, body) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "label": "x".repeat(21) })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"][0]["type"], "string_too_long");
    let (status, body) = call(&scratch, "POST", &path, Some(serde_json::json!({}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["detail"].is_array(), "{body}");

    let (status, outline) = call(&scratch, "DELETE", &format!("{path}/C"), None).await;
    assert_eq!(status, StatusCode::OK, "{outline}");
    assert_eq!(keys(&outline), schema_keys("AssignmentOutline"));
    assert_eq!(outline["versions"], serde_json::json!(["A", "B"]));
    assert_eq!(outline["version"], "A");
    let (status, body) = call(&scratch, "DELETE", &format!("{path}/C"), None).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("Version C does not exist.")
        )
    );
    call(&scratch, "DELETE", &format!("{path}/B"), None).await;
    let (status, body) = call(&scratch, "DELETE", &format!("{path}/A"), None).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("An assignment needs at least one version.")
        )
    );

    let (status, body) = call(
        &scratch,
        "POST",
        &path.replace(&assignment_id, "nope"),
        Some(serde_json::json!({ "label": "B" })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment not found."))
    );

    // Papers fix the versions.
    add_paper(&folder, &assignment_id, 1, &[("q1", 2.0)]);
    let (status, body) = call(
        &scratch,
        "POST",
        &path,
        Some(serde_json::json!({ "label": "B" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        body["detail"].as_str().unwrap().contains("submissions"),
        "{body}"
    );
}

/// A request with a raw body: the status, headers and body bytes.
async fn raw(
    scratch: &Scratch,
    method: &str,
    path: &str,
    body: Vec<u8>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "127.0.0.1:8100")
        .body(Body::from(body))
        .unwrap();
    let response = scratch
        .app("127.0.0.1:50000")
        .oneshot(request)
        .await
        .unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, headers, bytes.to_vec())
}

#[tokio::test]
async fn course_checks_are_read_and_changed_a_field_at_a_time() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let path = format!("/courses/{id}/api/course/checks");

    let (status, checks) = call(&scratch, "GET", &path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&checks), schema_keys("CourseChecks"));
    assert_eq!(
        checks,
        serde_json::json!({
            "answer_areas": "ask", "check_answer_areas": "ask", "check_splits": "always",
        })
    );

    let (status, changed) = call(
        &scratch,
        "PATCH",
        &path,
        Some(serde_json::json!({ "check_splits": "skip_when_clean" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&changed), schema_keys("CourseChecks"));
    assert_eq!(changed["check_splits"], "skip_when_clean");
    // Left out and null both leave a field alone.
    let (_, changed) = call(
        &scratch,
        "PATCH",
        &path,
        Some(serde_json::json!({ "answer_areas": "find", "check_answer_areas": null })),
    )
    .await;
    assert_eq!(
        changed,
        serde_json::json!({
            "answer_areas": "find", "check_answer_areas": "ask", "check_splits": "skip_when_clean",
        })
    );
    let (_, again) = call(&scratch, "GET", &path, None).await;
    assert_eq!(again, changed);
    let (status, same) = call(&scratch, "PATCH", &path, Some(serde_json::json!({}))).await;
    assert_eq!((status, same), (StatusCode::OK, changed));

    let (status, body) = call(
        &scratch,
        "PATCH",
        &path,
        Some(serde_json::json!({ "answer_areas": "sometimes" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"][0]["type"], "literal_error");
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["body", "answer_areas"])
    );
    assert_eq!(
        body["detail"][0]["msg"],
        "Input should be 'ask', 'find' or 'draw'"
    );
    let (_, again) = call(&scratch, "GET", &path, None).await;
    assert_eq!(again["answer_areas"], "find");
    let (status, body) = call(&scratch, "PATCH", &path, Some(serde_json::json!([1]))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"][0]["type"], "model_attributes_type");
}

#[tokio::test]
async fn point_defaults_are_read_changed_and_cleared() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let path = format!("/courses/{id}/api/course/points");

    let (status, points) = call(&scratch, "GET", &path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&points), schema_keys("CoursePoints"));
    assert_eq!(
        points,
        serde_json::json!({ "default_points": 10, "partial_fraction": 0.5, "target_total": null })
    );

    let (status, changed) = call(
        &scratch,
        "PATCH",
        &path,
        Some(serde_json::json!({ "default_points": 2.5, "target_total": 100 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&changed), schema_keys("CoursePoints"));
    assert_eq!(
        changed,
        serde_json::json!({ "default_points": 2.5, "partial_fraction": 0.5, "target_total": 100 })
    );
    // A whole number of points is a whole number, not 100.0.
    let (_, bytes) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        &path,
        "127.0.0.1:8100",
    )
    .await;
    assert!(
        String::from_utf8(bytes)
            .unwrap()
            .contains("\"target_total\":100}")
    );

    let (_, cleared) = call(
        &scratch,
        "PATCH",
        &path,
        Some(serde_json::json!({ "target_total": null })),
    )
    .await;
    assert_eq!(cleared["target_total"], Value::Null);
    assert_eq!(cleared["default_points"], 2.5);
    let (_, again) = call(&scratch, "GET", &path, None).await;
    assert_eq!(again, cleared);

    for (body, message) in [
        (
            serde_json::json!({ "default_points": 0 }),
            "Default points must be more than zero, in whole or half points.",
        ),
        (
            serde_json::json!({ "default_points": 2.25 }),
            "Default points must be more than zero, in whole or half points.",
        ),
        (
            serde_json::json!({ "partial_fraction": 1 }),
            "Partial credit must take off more than none and less than all of the points.",
        ),
        (
            serde_json::json!({ "target_total": -5 }),
            "The usual total must be more than zero, in whole or half points.",
        ),
        (
            serde_json::json!({ "default_points": null }),
            "Default points and partial credit cannot be cleared.",
        ),
        (
            serde_json::json!({ "partial_fraction": null }),
            "Default points and partial credit cannot be cleared.",
        ),
    ] {
        let (status, error) = call(&scratch, "PATCH", &path, Some(body.clone())).await;
        assert_eq!(
            (status, error["detail"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some(message)),
            "{body}"
        );
    }
    let (status, error) = call(
        &scratch,
        "PATCH",
        &path,
        Some(serde_json::json!({ "default_points": "ten" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error["detail"][0]["loc"],
        serde_json::json!(["body", "default_points"])
    );
    let (_, again) = call(&scratch, "GET", &path, None).await;
    assert_eq!(again, cleared);
}

/// A one-page blank assignment saved as an asset of the course folder, as
/// uploading one will; returns the file name the web app sends back.
fn saved_page(folder: &std::path::Path) -> String {
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/Course Assignment Scan/student-pdfs/submission-0001.pdf");
    let (page, _) =
        gradercraft_core::styles::extract_style_page(&std::fs::read(sample).unwrap()).unwrap();
    let course = gradercraft_core::course::Course::open(folder).unwrap();
    let source = gradercraft_core::styles::add_pdf_asset(&course, &page).unwrap();
    source.strip_prefix("assets/").unwrap().to_string()
}

fn header_areas() -> Value {
    serde_json::json!({
        "header": {"x": 0, "y": 0, "width": 1, "height": 0.2},
        "name_field": {"x": 0.08, "y": 0.15, "width": 0.45, "height": 0.04},
        "student_id_field": {"x": 0.54, "y": 0.15, "width": 0.4, "height": 0.04},
        "title": {"x": 0.08, "y": 0.09, "width": 0.84, "height": 0.04},
    })
}

fn with(mut base: Value, extra: Value) -> Value {
    for (key, value) in extra.as_object().unwrap() {
        base[key] = value.clone();
    }
    base
}

#[tokio::test]
async fn styles_are_created_listed_changed_and_deleted() {
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/assignment-styles");
    let (status, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!((status, list), (StatusCode::OK, serde_json::json!([])));

    // A style with only its own answer boxes keeps the standard header.
    let (status, lined) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({
            "name": "  Lined   style ",
            "boxes": { "label": "problem", "space": "lined", "border": true },
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{lined}");
    assert_eq!(keys(&lined), schema_keys("AssignmentStyleInfo"));
    assert_eq!(lined["name"], "Lined style");
    assert_eq!(lined["page_size"], serde_json::json!([612.0, 792.0]));
    assert_eq!(
        (
            &lined["header"],
            &lined["page_url"],
            &lined["built_header"],
            &lined["font"]
        ),
        (
            &Value::Null,
            &Value::Null,
            &Value::Null,
            &Value::from("serif")
        )
    );
    assert_eq!(
        lined["boxes"],
        serde_json::json!({ "label": "problem", "space": "lined", "border": true })
    );
    assert_eq!(keys(&lined["boxes"]), schema_keys("AnswerBoxModel"));

    // A style with its own header names the page uploaded for it.
    let page = saved_page(&folder);
    let (status, own) = call(
        &scratch,
        "POST",
        &base,
        Some(with(
            serde_json::json!({ "name": "Department", "page": page }),
            header_areas(),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{own}");
    assert_eq!(keys(&own), schema_keys("AssignmentStyleInfo"));
    assert_eq!(own["page_url"], format!("/api/assets/{page}"));
    assert_eq!(keys(&own["header"]), schema_keys("StyleBoxModel"));
    assert_eq!(
        own["header"],
        serde_json::json!({"x": 0.0, "y": 0.0, "width": 1.0, "height": 0.2})
    );
    assert_eq!(own["boxes"]["space"], "blank");
    let (status, _) = get_json(
        &scratch,
        &format!(
            "/courses/{id}/{}",
            own["page_url"].as_str().unwrap().trim_start_matches('/')
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // A style with a built header.
    let (status, starter) = call(&scratch, "GET", &format!("{base}/starter-header"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&starter), schema_keys("BuiltHeaderModel"));
    assert_eq!(keys(&starter["rows"][0]), schema_keys("HeaderRowModel"));
    assert_eq!(keys(&starter["footer"]), schema_keys("PageFooterModel"));
    assert_eq!(starter["rows"].as_array().unwrap().len(), 6);
    assert_eq!(starter["rows"][1]["center"], "**{title}**");
    let (status, built) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "name": "Built", "built_header": starter, "font": "times" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{built}");
    assert_eq!(built["built_header"], starter);
    assert_eq!(built["font"], "times");

    // Listed by name.
    let (_, list) = call(&scratch, "GET", &base, None).await;
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Built", "Department", "Lined style"]);

    // Rename and change boxes; the header stays. The built header can go.
    let one = format!("{base}/{}", own["id"].as_str().unwrap());
    let (status, changed) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({
            "name": "Dept grid",
            "boxes": { "label": "question", "space": "grid", "border": false },
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(keys(&changed), schema_keys("AssignmentStyleInfo"));
    assert_eq!(
        (changed["name"].as_str(), &changed["header"]),
        (Some("Dept grid"), &own["header"])
    );
    assert_eq!(changed["boxes"]["space"], "grid");
    let two = format!("{base}/{}", built["id"].as_str().unwrap());
    let (status, plain) = call(
        &scratch,
        "PUT",
        &two,
        Some(serde_json::json!({ "name": "Built", "boxes": {}, "built_header": null, "font": "courier" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plain}");
    assert_eq!(
        (&plain["built_header"], plain["font"].as_str()),
        (&Value::Null, Some("courier"))
    );
    // Left out, the built header stays.
    let (_, kept) = call(
        &scratch,
        "PUT",
        &format!("{base}/{}", built["id"].as_str().unwrap()),
        Some(serde_json::json!({ "name": "Built", "boxes": {}, "built_header": starter })),
    )
    .await;
    assert_eq!(kept["built_header"], starter);
    let (_, kept) = call(
        &scratch,
        "PUT",
        &two,
        Some(serde_json::json!({ "name": "Built", "boxes": {} })),
    )
    .await;
    assert_eq!(
        (&kept["built_header"], kept["font"].as_str()),
        (&starter, Some("courier"))
    );

    let (status, bytes) = send(
        scratch.app("127.0.0.1:50000"),
        "DELETE",
        &one,
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!((status, bytes.len()), (StatusCode::NO_CONTENT, 0));
    let (status, body) = call(&scratch, "DELETE", &one, None).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment style not found."))
    );
    let (_, list) = call(&scratch, "GET", &base, None).await;
    assert_eq!(list.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn bad_styles_are_refused_with_the_reason() {
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/assignment-styles");
    let page = saved_page(&folder);

    let outside = with(
        header_areas(),
        serde_json::json!({
            "name": "Bad", "page": page,
            "name_field": {"x": 0.1, "y": 0.5, "width": 0.3, "height": 0.04},
        }),
    );
    let (status, body) = call(&scratch, "POST", &base, Some(outside)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"], "The name field must be inside the header.");

    for (request, message) in [
        (
            with(
                serde_json::json!({ "name": "Bad", "page": "../workspace.sqlite3" }),
                header_areas(),
            ),
            "Upload the blank assignment again.",
        ),
        (
            with(
                serde_json::json!({ "name": "Odd" }),
                serde_json::json!({
                    "header": header_areas()["header"], "name_field": header_areas()["name_field"],
                }),
            ),
            "Upload the blank assignment the areas were drawn on.",
        ),
        (
            serde_json::json!({ "name": "No name", "page": page, "header": header_areas()["header"] }),
            "Draw where students write their name.",
        ),
        (
            serde_json::json!({ "name": "No header", "page": page }),
            "Draw the header on the blank assignment, or keep the standard header.",
        ),
        (
            serde_json::json!({ "name": "Both", "page": page, "built_header": {"rows": []} }),
            "A style has either its own blank assignment's header or a built header, not both.",
        ),
        (
            serde_json::json!({ "name": "  " }),
            "Enter a name for the style.",
        ),
        (
            serde_json::json!({ "name": "Empty", "built_header": {"rows": []} }),
            "Add at least the Name row to the header.",
        ),
    ] {
        let (status, body) = call(&scratch, "POST", &base, Some(request.clone())).await;
        assert_eq!(
            (status, body["detail"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some(message)),
            "{request}"
        );
    }
    let missing = format!("{}.pdf", "a".repeat(64));
    let (status, body) = call(
        &scratch,
        "POST",
        &base,
        Some(with(
            serde_json::json!({ "name": "Gone", "page": missing }),
            header_areas(),
        )),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Asset not found."))
    );

    // Request shapes get the 422 list.
    let (status, body) = call(&scratch, "POST", &base, Some(serde_json::json!({}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        (
            body["detail"][0]["type"].as_str(),
            &body["detail"][0]["loc"]
        ),
        (Some("missing"), &serde_json::json!(["body", "name"]))
    );
    let (status, body) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "name": "x".repeat(201), "font": "comic", "boxes": {"space": "dots"} })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let found: Vec<(&str, String)> = body["detail"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["type"].as_str().unwrap(), i["loc"].to_string()))
        .collect();
    assert_eq!(
        found,
        [
            ("string_too_long", r#"["body","name"]"#.to_string()),
            ("literal_error", r#"["body","boxes","space"]"#.to_string()),
            ("literal_error", r#"["body","font"]"#.to_string()),
        ]
    );
    let (status, body) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "name": "x", "header": {"x": 0} })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"].as_array().unwrap().len(), 3);
    let (status, _, _) = raw(&scratch, "POST", &base, b"nope".to_vec()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Names are taken whatever their case.
    let (status, _) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "name": "Department" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, body) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "name": "department" })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("This course already has a style named department.")
        )
    );
    let (_, other) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "name": "Other" })),
    )
    .await;
    let one = format!("{base}/{}", other["id"].as_str().unwrap());
    let (status, body) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({ "name": "dept", "boxes": {} })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({ "name": "DEPARTMENT", "boxes": {} })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body["detail"],
        "This course already has a style named DEPARTMENT."
    );
    let (status, body) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({ "name": "x", "boxes": {"space": "dots"} })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["body", "boxes", "space"])
    );
    let (status, body) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({ "name": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"][0]["type"], "missing");
    let (status, body) = call(
        &scratch,
        "PUT",
        &format!("{base}/missing"),
        Some(serde_json::json!({ "name": "x", "boxes": {} })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment style not found."))
    );

    // A header copied from a blank assignment cannot become a built one.
    let (_, own) = call(
        &scratch,
        "POST",
        &base,
        Some(with(
            serde_json::json!({ "name": "Own", "page": page }),
            header_areas(),
        )),
    )
    .await;
    let (status, body) = call(
        &scratch,
        "PUT",
        &format!("{base}/{}", own["id"].as_str().unwrap()),
        Some(serde_json::json!({ "name": "Own", "boxes": {}, "built_header": null })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some(
                "This style uses its blank assignment's header. To build a header, make a new style."
            )
        )
    );
}

#[tokio::test]
async fn a_style_is_exported_and_imported_into_another_course() {
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/assignment-styles");
    let page = saved_page(&folder);
    let (_, own) = call(
        &scratch,
        "POST",
        &base,
        Some(with(
            serde_json::json!({ "name": "Department of Café" , "page": page }),
            header_areas(),
        )),
    )
    .await;
    let own_id = own["id"].as_str().unwrap();

    let (status, headers, file) =
        raw(&scratch, "GET", &format!("{base}/{own_id}/export"), vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/json");
    assert_eq!(
        headers["content-disposition"],
        "attachment; filename*=UTF-8''Department%20of%20Caf%C3%A9.gcstyle.json"
    );
    let data: Value = serde_json::from_slice(&file).unwrap();
    assert_eq!(data["format"], "gradercraft-assignment-style");
    assert!(data["source_pdf"].is_string());

    // Into the same course twice: the name is made free.
    let (status, first) = {
        let (s, _, body) = raw(&scratch, "POST", &format!("{base}/import"), file.clone()).await;
        (s, serde_json::from_slice::<Value>(&body).unwrap())
    };
    assert_eq!(status, StatusCode::CREATED, "{first}");
    assert_eq!(keys(&first), schema_keys("AssignmentStyleInfo"));
    assert_eq!(first["name"], "Department of Café 2");
    assert_eq!(first["header"], own["header"]);
    assert!(
        first["page_url"]
            .as_str()
            .unwrap()
            .starts_with("/api/assets/")
    );

    for (body, status, message) in [
        (
            b"{}".to_vec(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "This is not a GraderCraft assignment style file.",
        ),
        (
            b"nope".to_vec(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "This is not a GraderCraft assignment style file.",
        ),
    ] {
        let (s, _, bytes) = raw(&scratch, "POST", &format!("{base}/import"), body).await;
        let error: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!((s, error["detail"].as_str()), (status, Some(message)));
    }
    let big = vec![b' '; gradercraft_core::styles::MAX_STYLE_FILE_BYTES + 1];
    let (s, _, bytes) = raw(&scratch, "POST", &format!("{base}/import"), big).await;
    let error: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        (s, error["detail"].as_str()),
        (
            StatusCode::PAYLOAD_TOO_LARGE,
            Some("This assignment style file is too large.")
        )
    );
    let (s, _, bytes) = raw(&scratch, "GET", &format!("{base}/missing/export"), vec![]).await;
    let error: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        (s, error["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment style not found."))
    );
}

// POST /api/assignment-styles/pages and /preview.

fn sample_submission() -> Vec<u8> {
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/Course Assignment Scan/student-pdfs/submission-0001.pdf");
    std::fs::read(sample).unwrap()
}

fn error_of(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap()
}

#[tokio::test]
async fn a_blank_assignment_is_uploaded_and_its_first_page_kept() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/assignment-styles");
    let upload = sample_submission();
    let (status, _, bytes) = raw(&scratch, "POST", &format!("{base}/pages"), upload.clone()).await;
    let page = error_of(&bytes);
    assert_eq!(status, StatusCode::CREATED, "{page}");
    assert_eq!(keys(&page), schema_keys("StylePage"));
    let size = gradercraft_core::pdf::page_geometry(&upload, 0)
        .unwrap()
        .shown_size();
    let kept = page["page_size"].as_array().unwrap();
    assert!((kept[0].as_f64().unwrap() - size.0).abs() < 0.01);
    assert!((kept[1].as_f64().unwrap() - size.1).abs() < 0.01);
    let name = page["page"].as_str().unwrap();
    assert!(gradercraft_core::styles::is_page_name(name), "{name}");
    assert_eq!(page["page_url"], format!("/api/assets/{name}"));
    let (status, headers, kept_pdf) = raw(
        &scratch,
        "GET",
        &format!("/courses/{id}{}", page["page_url"].as_str().unwrap()),
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/pdf");
    assert_eq!(gradercraft_core::pdf::page_count(&kept_pdf).unwrap(), 1);

    // The same page again is the same asset.
    let (status, _, again) = raw(&scratch, "POST", &format!("{base}/pages"), upload).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(error_of(&again)["page"], page["page"]);

    // The kept page is what a style is made from.
    let (status, style) = call(
        &scratch,
        "POST",
        &base,
        Some(with(
            serde_json::json!({"name": "Mine", "page": name}),
            header_areas(),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{style}");
}

#[tokio::test]
async fn a_blank_assignment_that_cannot_be_used_is_refused() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let path = format!("/courses/{id}/api/assignment-styles/pages");
    let (status, _, bytes) = raw(&scratch, "POST", &path, b"not a pdf".to_vec()).await;
    assert_eq!(
        (status, error_of(&bytes)["detail"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("Choose a PDF file."))
    );
    let (status, _, bytes) = raw(&scratch, "POST", &path, Vec::new()).await;
    assert_eq!(
        (status, error_of(&bytes)["detail"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("Choose a PDF file."))
    );
    let big = vec![0u8; 50 * 1024 * 1024 + 1];
    let (status, _, bytes) = raw(&scratch, "POST", &path, big).await;
    assert_eq!(
        (status, error_of(&bytes)["detail"].as_str()),
        (
            StatusCode::PAYLOAD_TOO_LARGE,
            Some("The blank assignment can be at most 50 MB.")
        )
    );
    let (_, list) = call(
        &scratch,
        "GET",
        &format!("/courses/{id}/api/assignment-styles"),
        None,
    )
    .await;
    assert_eq!(
        list,
        serde_json::json!([]),
        "a refused upload saves no style"
    );
}

const PREVIEW_KEY: &str = "---\ntitle: Quiz 3\n---\n\n- (4 points) What is a stack?\n  - **Answer**\n    - A last-in first-out list.\n";

/// A preview's status, headers and body.
async fn preview(
    scratch: &Scratch,
    id: &str,
    body: Value,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    raw(
        scratch,
        "POST",
        &format!("/courses/{id}/api/assignment-styles/preview"),
        serde_json::to_vec(&body).unwrap(),
    )
    .await
}

#[tokio::test]
async fn an_unsaved_built_header_style_is_previewed_as_a_pdf() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let (_, starter) = call(
        &scratch,
        "GET",
        &format!("/courses/{id}/api/assignment-styles/starter-header"),
        None,
    )
    .await;
    let mut header = starter.clone();
    header["rows"][2]["center"] = "Prof. Rivera".into();

    // The sample assignment, without saying which.
    let (status, headers, pdf) =
        preview(&scratch, &id, serde_json::json!({"built_header": header})).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&pdf));
    assert_eq!(headers["content-type"], "application/pdf");
    assert_eq!(
        headers["content-disposition"],
        "inline; filename=\"assignment.pdf\""
    );
    assert_eq!(headers["cache-control"], "no-store");
    assert!(pdf.starts_with(b"%PDF"));
    // Letter, with the footer "Page 1 of 1" the starter header sets.
    let geometry = gradercraft_core::pdf::page_geometry(&pdf, 0).unwrap();
    assert_eq!(geometry.shown_size(), (612.0, 792.0));

    // Another answer key, another version, a font family: a different PDF.
    let (status, _, own) = preview(
        &scratch,
        &id,
        serde_json::json!({"built_header": header, "qa_markdown": PREVIEW_KEY, "font": "times"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(own, pdf);
    // An empty key counts as none.
    let (status, _, empty) = preview(
        &scratch,
        &id,
        serde_json::json!({"built_header": header, "qa_markdown": ""}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        gradercraft_core::pdf::page_count(&empty).unwrap(),
        gradercraft_core::pdf::page_count(&pdf).unwrap()
    );

    // Nothing is saved.
    let (_, list) = call(
        &scratch,
        "GET",
        &format!("/courses/{id}/api/assignment-styles"),
        None,
    )
    .await;
    assert_eq!(list, serde_json::json!([]));
}

#[tokio::test]
async fn a_preview_with_an_own_header_draws_the_uploaded_page() {
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;
    let page = saved_page(&folder);
    let (status, _, pdf) = preview(
        &scratch,
        &id,
        with(
            serde_json::json!({"page": page, "qa_markdown": PREVIEW_KEY, "boxes": {"label": "problem"}}),
            header_areas(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&pdf));
    let rendered = gradercraft_core::pdf::PdfDocument::open(pdf).unwrap();
    let first = rendered.render_page(0, 72).unwrap();
    // The header area of the uploaded page is copied: its top fifth has ink.
    let top_fifth = first.height as usize / 5;
    let dark = first.rgb[..top_fifth * first.width as usize * 3]
        .chunks(3)
        .filter(|p| p[0] < 128)
        .count();
    assert!(dark > 200, "only {dark} dark pixels in the header");
}

#[tokio::test]
async fn a_preview_refuses_what_a_saved_style_would() {
    let scratch = Scratch::new(None);
    let (id, folder) = new_course(&scratch).await;
    let (_, starter) = call(
        &scratch,
        "GET",
        &format!("/courses/{id}/api/assignment-styles/starter-header"),
        None,
    )
    .await;
    // A built header without its Name row.
    let mut no_name = starter.clone();
    no_name["rows"] = Value::Array(
        starter["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["kind"] != "name_id")
            .cloned()
            .collect(),
    );
    let (status, _, bytes) =
        preview(&scratch, &id, serde_json::json!({"built_header": no_name})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        error_of(&bytes)["detail"]
            .as_str()
            .unwrap()
            .contains("Name row")
    );

    // Areas without the blank assignment they were drawn on.
    let (status, _, bytes) = preview(&scratch, &id, header_areas()).await;
    assert_eq!(
        (status, error_of(&bytes)["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("Upload the blank assignment the areas were drawn on.")
        )
    );
    // A page that is not one this course holds.
    let (status, _, bytes) = preview(
        &scratch,
        &id,
        with(
            serde_json::json!({"page": "../workspace.sqlite3"}),
            header_areas(),
        ),
    )
    .await;
    assert_eq!(
        (status, error_of(&bytes)["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("Upload the blank assignment again.")
        )
    );
    let page = saved_page(&folder);
    let outside = with(
        serde_json::json!({"page": page}),
        serde_json::json!({
            "header": {"x": 0, "y": 0, "width": 1, "height": 0.2},
            "name_field": {"x": 0.1, "y": 0.5, "width": 0.3, "height": 0.04},
        }),
    );
    let (status, _, bytes) = preview(&scratch, &id, outside).await;
    assert_eq!(
        (status, error_of(&bytes)["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("The name field must be inside the header.")
        )
    );
    // An answer key that cannot be read.
    let (status, _, bytes) = preview(
        &scratch,
        &id,
        serde_json::json!({"qa_markdown": "\n- (1 points) Should fail\n\n## Version A\n- (1 points) question\n"}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        error_of(&bytes)["detail"]
            .as_str()
            .unwrap()
            .contains("content found before the first version header")
    );
    // A version the key does not have.
    let (status, _, bytes) = preview(
        &scratch,
        &id,
        serde_json::json!({"qa_markdown": PREVIEW_KEY, "version": "Z"}),
    )
    .await;
    assert_eq!(
        (status, error_of(&bytes)["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("Choose an available assignment version.")
        )
    );
    // A picture the course does not hold.
    let (status, _, bytes) = preview(
        &scratch,
        &id,
        serde_json::json!({"qa_markdown": "---\ntitle: P\n---\n\n- (2 points) What is this?\n  - **Image**\n    - ![A graph](assets/gone.png)\n"}),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert!(
        error_of(&bytes)["detail"]
            .as_str()
            .unwrap()
            .starts_with("Image not found: assets/gone.png.")
    );
}

#[tokio::test]
async fn a_preview_body_is_checked_like_a_new_style() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    for (body, kind, loc) in [
        (
            serde_json::json!({"font": "comic"}),
            "literal_error",
            serde_json::json!(["body", "font"]),
        ),
        (
            serde_json::json!({"name": 5}),
            "string_type",
            serde_json::json!(["body", "name"]),
        ),
        (
            serde_json::json!({"version": 3}),
            "string_type",
            serde_json::json!(["body", "version"]),
        ),
        (
            serde_json::json!({"qa_markdown": "x".repeat(2_000_001)}),
            "string_too_long",
            serde_json::json!(["body", "qa_markdown"]),
        ),
    ] {
        let (status, _, bytes) = preview(&scratch, &id, body.clone()).await;
        let error = error_of(&bytes);
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(
            (&error["detail"][0]["type"], &error["detail"][0]["loc"]),
            (&Value::from(kind), &loc)
        );
    }
    let (status, _, _) = raw(
        &scratch,
        "POST",
        &format!("/courses/{id}/api/assignment-styles/preview"),
        b"[]".to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

// ---------------------------------------------------------------------
// Scan intake
// ---------------------------------------------------------------------

/// A PDF of the first `pages` pages of the sample scan.
fn scan_pdf(pages: usize) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/Course Assignment Scan/Entire Course Submission Scan.pdf");
    gradercraft_core::pdf::split_range(&std::fs::read(path).unwrap(), 0..pages).unwrap()
}

/// Upload `pdf` as `name`: the status and the JSON answer.
async fn upload_scan(
    scratch: &Scratch,
    one: &str,
    query: &str,
    pdf: Vec<u8>,
) -> (StatusCode, Value) {
    call_raw(
        scratch,
        "POST",
        &format!("{one}/scans?{query}"),
        "application/pdf",
        pdf,
    )
    .await
}

#[tokio::test]
async fn a_scan_is_uploaded_listed_and_read_back() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    without_outline(&folder, &one);

    let (status, list) = call(&scratch, "GET", &format!("{one}/scans"), None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(keys(&list), schema_keys("ScanList"));
    assert_eq!(
        list,
        serde_json::json!({"batches": [], "max_file_bytes": 262_144_000, "max_pages": 3000})
    );

    let pdf = scan_pdf(3);
    let (status, batch) =
        upload_scan(&scratch, &one, "filename=Quiz%20scan.pdf", pdf.clone()).await;
    assert_eq!(status, StatusCode::OK, "{batch}");
    assert_eq!(keys(&batch), schema_keys("ScanBatch"));
    assert_eq!(
        (
            batch["filename"].as_str(),
            batch["page_count"].as_u64(),
            batch["status"].as_str(),
            batch["revision"].as_u64(),
            batch["mode"].as_str(),
            batch["message"].as_str(),
            batch["started"].as_bool(),
        ),
        (
            Some("Quiz scan.pdf"),
            Some(3),
            Some("uploaded"),
            Some(2),
            Some("fixed"),
            // Without a template nothing says how many pages a student has.
            Some(
                "Add a template so GraderCraft knows the pages per student. Choose how to separate this scan."
            ),
            Some(false),
        )
    );
    assert_eq!(batch["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(batch["groups"], serde_json::json!([]));
    assert_eq!(batch["page_matches"], serde_json::json!({}));
    let id = batch["id"].as_str().unwrap().to_string();

    // The same file again, under another name, is the same batch.
    let (_, again) = upload_scan(&scratch, &one, "filename=other.pdf", pdf.clone()).await;
    assert_eq!(again, batch);
    // A folder in the name is dropped.
    let (_, third) = upload_scan(
        &scratch,
        &one,
        "filename=C%3A%5CScans%5Cthree.PDF",
        scan_pdf(2),
    )
    .await;
    assert_eq!(third["filename"], "three.PDF");

    let (_, list) = call(&scratch, "GET", &format!("{one}/scans"), None).await;
    let ids: Vec<&str> = list["batches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [id.as_str(), third["id"].as_str().unwrap()]);

    // The original, as it came, shown in the browser.
    let (status, headers, body) =
        raw(&scratch, "GET", &format!("{one}/scans/{id}/pdf"), vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, pdf);
    assert_eq!(headers["content-type"], "application/pdf");
    assert_eq!(headers["content-length"], pdf.len().to_string().as_str());
    assert_eq!(
        headers["content-disposition"],
        "inline; filename=\"Quiz scan.pdf\""
    );

    // A page picture, small unless asked.
    let page = format!("{one}/scans/{id}/pages/1");
    let (status, headers, small) = raw(&scratch, "GET", &page, vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/png");
    assert_eq!(headers["cache-control"], "private, max-age=86400");
    assert_eq!(&small[..8], b"\x89PNG\r\n\x1a\n");
    let (_, _, again) = raw(&scratch, "GET", &format!("{page}?size=small"), vec![]).await;
    assert_eq!(again, small);
    let (status, _, large) = raw(&scratch, "GET", &format!("{page}?size=large"), vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(large.len() > small.len());
}

#[tokio::test]
async fn a_scan_upload_that_is_wrong_says_what_is() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    without_outline(&folder, &one);
    let issue = |body: &Value| body["detail"][0].clone();

    let (status, body) = upload_scan(&scratch, &one, "", scan_pdf(1)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        issue(&body)["loc"],
        serde_json::json!(["query", "filename"])
    );
    assert_eq!(issue(&body)["type"], "missing");
    let (status, body) = upload_scan(&scratch, &one, "filename=", scan_pdf(1)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(issue(&body)["type"], "string_too_short");
    let long = "x".repeat(252);
    let (status, body) = upload_scan(&scratch, &one, &format!("filename={long}.pdf"), vec![]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(issue(&body)["type"], "string_too_long");

    let (status, body) = upload_scan(&scratch, &one, "filename=notes.txt", scan_pdf(1)).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("Choose a PDF file."))
    );
    let (status, body) = upload_scan(&scratch, &one, "filename=bad.pdf", b"not pdf".to_vec()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["detail"]
            .as_str()
            .unwrap()
            .starts_with("Could not open this scan. "),
        "{body}"
    );
    let (status, body) = upload_scan(&scratch, &one, "filename=empty.pdf", vec![]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    // An assignment that is not there.
    let missing = one.replace(one.rsplit('/').next().unwrap(), "nope");
    let (status, body) = upload_scan(&scratch, &missing, "filename=a.pdf", scan_pdf(1)).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment not found."))
    );
    let (status, body) = call(&scratch, "GET", &format!("{missing}/scans"), None).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment not found."))
    );

    // A paper for one student is made at once, so it needs the outline.
    let (status, body) = upload_scan(
        &scratch,
        &one,
        "filename=a.pdf&student_id=1001",
        scan_pdf(1),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("Draw the outline before creating submissions.")
        )
    );

    // Nothing was kept from any of these, not even a half-written file.
    let (_, list) = call(&scratch, "GET", &format!("{one}/scans"), None).await;
    assert_eq!(list["batches"], serde_json::json!([]));
    let leftovers = std::fs::read_dir(folder.join(".gradercraft/assignments"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".upload-"))
        .count();
    assert_eq!(leftovers, 0);
}

#[tokio::test]
async fn scan_pages_and_files_that_are_not_there_are_404_or_422() {
    let scratch = Scratch::new(None);
    let (_, one, _) = assignment_with(&scratch, QUIZ).await;
    let (_, batch) = upload_scan(&scratch, &one, "filename=a.pdf", scan_pdf(2)).await;
    let id = batch["id"].as_str().unwrap();
    let not_found = |what: &'static str| (StatusCode::NOT_FOUND, Some(what));

    for page in ["0", "3", "-1"] {
        let (status, body) = call(
            &scratch,
            "GET",
            &format!("{one}/scans/{id}/pages/{page}"),
            None,
        )
        .await;
        assert_eq!(
            (status, body["detail"].as_str()),
            not_found("Scan page not found."),
            "{page}"
        );
    }
    let (status, body) = call(&scratch, "GET", &format!("{one}/scans/{id}/pages/x"), None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["path", "page_number"])
    );
    let (status, body) = call(
        &scratch,
        "GET",
        &format!("{one}/scans/{id}/pages/1?size=huge"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["query", "size"])
    );

    let unknown = "11111111-1111-4111-8111-111111111111";
    for path in [
        format!("{one}/scans/{unknown}/pdf"),
        format!("{one}/scans/{unknown}/pages/1"),
        format!("{one}/scans/not-an-id/pdf"),
        format!("{one}/scans/{}/pdf", id.to_uppercase()),
    ] {
        let (status, body) = call(&scratch, "GET", &path, None).await;
        assert_eq!(
            (status, body["detail"].as_str()),
            not_found("Scan not found."),
            "{path}"
        );
    }
    // A scan belongs to its assignment only.
    let base = one.rsplit_once("/assignments").unwrap().0.to_string();
    let (_, made) = call(
        &scratch,
        "POST",
        &format!("{base}/assignments"),
        Some(serde_json::json!({ "qa_markdown": QUIZ.replace("Quiz 1", "Quiz 2") })),
    )
    .await;
    let other = format!("{base}/assignments/{}", made["id"].as_str().unwrap());
    let (status, body) = call(&scratch, "GET", &format!("{other}/scans/{id}/pdf"), None).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        not_found("Scan not found.")
    );
}

#[tokio::test]
async fn a_scan_is_removed_restored_and_deleted_against_its_revision() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    without_outline(&folder, &one);
    let pdf = scan_pdf(2);
    let (_, batch) = upload_scan(&scratch, &one, "filename=a.pdf", pdf.clone()).await;
    let id = batch["id"].as_str().unwrap().to_string();
    let url = format!("{one}/scans/{id}");
    let revision = |n: u64| Some(serde_json::json!({ "expected_revision": n }));

    // The body must carry the revision.
    let (status, body) = call(
        &scratch,
        "POST",
        &format!("{url}/remove"),
        Some(serde_json::json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["body", "expected_revision"])
    );
    let (status, body) = call_raw(
        &scratch,
        "POST",
        &format!("{url}/remove"),
        "application/json",
        b"{".to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"][0]["type"], "json_invalid");

    // Stale revisions are refused, and say so.
    let (status, body) = call(&scratch, "POST", &format!("{url}/remove"), revision(9)).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("This scan changed. Reload it before removing.")
        )
    );
    let (status, body) = call(&scratch, "POST", &format!("{url}/restore"), revision(1)).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("This scan changed. Reload it before restoring.")
        )
    );

    let (status, removed) = call(&scratch, "POST", &format!("{url}/remove"), revision(2)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys(&removed), schema_keys("ScanBatch"));
    assert_eq!(
        (removed["status"].as_str(), removed["revision"].as_u64()),
        (Some("removed"), Some(3))
    );
    assert_eq!(
        removed["message"],
        "Scan removed from intake. Its original PDF is preserved and can be restored."
    );
    let (status, restored) = call(&scratch, "POST", &format!("{url}/restore"), revision(3)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (restored["status"].as_str(), restored["revision"].as_u64()),
        (Some("uploaded"), Some(4))
    );
    let (_, _, body) = raw(&scratch, "GET", &format!("{url}/pdf"), vec![]).await;
    assert_eq!(body, pdf);

    // While a scan exists the paper is printed, so its questions have to stay.
    let (status, body) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({
            "qa_markdown": format!("{QUIZ}\n- (1 point) And 2 + 2?\n"), "expected_qa_markdown": QUIZ,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let message = body["detail"].as_str().unwrap();
    assert!(message.contains("different questions"), "{message}");

    // Deleting needs the revision in the query.
    let (status, body) = call(&scratch, "DELETE", &url, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["query", "expected_revision"])
    );
    let (status, body) = call(
        &scratch,
        "DELETE",
        &format!("{url}?expected_revision=x"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"][0]["type"], "int_parsing");
    let (status, body) = call(
        &scratch,
        "DELETE",
        &format!("{url}?expected_revision=3"),
        None,
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("This scan changed. Reload it before deleting.")
        )
    );
    let (status, bytes) = send(
        scratch.app("127.0.0.1:50000"),
        "DELETE",
        &format!("{url}?expected_revision=4"),
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!((status, bytes.len()), (StatusCode::NO_CONTENT, 0));

    let (_, list) = call(&scratch, "GET", &format!("{one}/scans"), None).await;
    assert_eq!(list["batches"], serde_json::json!([]));
    let (status, body) = call(&scratch, "GET", &format!("{url}/pdf"), None).await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Scan not found."))
    );
    // Deleted, the answer key can be saved again, and the same PDF comes in
    // as a new scan.
    let (status, body) = call(
        &scratch,
        "PUT",
        &one,
        Some(serde_json::json!({
            "qa_markdown": QUIZ.replace("Quiz 1", "Quiz 2"), "expected_qa_markdown": QUIZ,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, again) = upload_scan(&scratch, &one, "filename=a.pdf", pdf).await;
    assert_ne!(again["id"], batch["id"]);
}

#[tokio::test]
async fn a_scan_being_processed_cannot_be_removed_or_deleted() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    let (_, batch) = upload_scan(&scratch, &one, "filename=a.pdf", scan_pdf(1)).await;
    let id = batch["id"].as_str().unwrap();
    // As a job would have left it.
    let record = folder
        .join(".gradercraft/assignments")
        .join(one.rsplit('/').next().unwrap())
        .join(".gradercraft/scans")
        .join(id)
        .join("batch.json");
    let mut stored: Value = serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
    stored["status"] = "processing".into();
    std::fs::write(&record, stored.to_string()).unwrap();
    let (status, body) = call(
        &scratch,
        "POST",
        &format!("{one}/scans/{id}/remove"),
        Some(serde_json::json!({ "expected_revision": 2 })),
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("Wait for processing to finish before removing this scan.")
        )
    );
    let (status, body) = call(
        &scratch,
        "DELETE",
        &format!("{one}/scans/{id}?expected_revision=2"),
        None,
    )
    .await;
    assert_eq!(
        (status, body["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("Wait for this scan to finish processing before deleting it.")
        )
    );
}

#[tokio::test]
async fn feedback_jobs_are_listed_as_stored() {
    let scratch = Scratch::new(None);
    let (base, one, folder) = assignment_with(&scratch, QUIZ).await;
    let (status, jobs) = call(&scratch, "GET", &format!("{base}/jobs"), None).await;
    assert_eq!((status, jobs), (StatusCode::OK, serde_json::json!([])));
    let assignment = one.rsplit('/').next().unwrap().to_string();
    add_paper(&folder, &assignment, 1, &[]);
    let course = gradercraft_core::course::Course::open(&folder).unwrap();
    course
        .write(|db| {
            db.execute(
                "INSERT INTO feedback_jobs (assignment_id, submission_id, generation, status, error, artifact, not_before)
                 VALUES (?1, 1, 3, 'failed', 'No font.', NULL, 12.5)",
                [&assignment],
            )?;
            Ok(())
        })
        .unwrap();
    let (status, jobs) = call(&scratch, "GET", &format!("{base}/jobs"), None).await;
    assert_eq!(status, StatusCode::OK);
    let job = &jobs[0];
    assert_eq!(keys(job), schema_keys("FeedbackJob"));
    assert_eq!(
        (
            job["assignment_id"].as_str(),
            job["submission_id"].as_i64(),
            job["generation"].as_i64(),
            job["status"].as_str(),
            job["error"].as_str(),
            job["artifact"].is_null(),
            job["not_before"].as_f64(),
        ),
        (
            Some(assignment.as_str()),
            Some(1),
            Some(3),
            Some("failed"),
            Some("No font."),
            true,
            Some(12.5),
        )
    );
}

const PRINT_KEY: &str = "---\ntitle: Quiz 1\n---\n\n- (2 points) What is 1 + 1?\n  - **Answer**\n    - 2\n\n- (4 points) Explain.\n  - (2 points) First\n  - (2 points) Second\n";

/// A 1 x 1 PNG.
const PNG: [u8; 70] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xfc, 0xcf, 0xc0, 0x50,
    0x0f, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xa9, 0x8c, 0x21, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn json_of(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap_or(Value::Null)
}

#[tokio::test]
async fn a_draft_is_printed_as_a_pdf_and_its_layout_is_read() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api/drafts");

    let (status, layout) = call(
        &scratch,
        "POST",
        &format!("{base}/layout"),
        Some(serde_json::json!({ "qa_markdown": PRINT_KEY })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{layout}");
    assert_eq!(keys(&layout), schema_keys("AssignmentLayout"));
    assert_eq!(layout["pages"], 1);
    assert_eq!(layout["page_size"], serde_json::json!([612.0, 792.0]));
    assert_eq!(layout["line_height"], 0.02778);
    assert_eq!(keys(&layout["header"]), schema_keys("LayoutBox"));
    assert_eq!(layout["header"]["page"], 1);
    let questions = layout["questions"].as_array().unwrap();
    assert_eq!(questions.len(), 2);
    assert_eq!(keys(&questions[0]), schema_keys("LayoutQuestion"));
    assert_eq!(keys(&questions[0]["box"]), schema_keys("LayoutBox"));
    assert_eq!(questions[0]["id"], "q1");
    assert!(questions[0]["space_box"].is_object());
    assert!(questions[0]["space_lines"].as_f64().unwrap() > 0.0);
    assert_eq!(questions[1]["space_box"], Value::Null);
    let parts = questions[1]["parts"].as_array().unwrap();
    assert_eq!(keys(&parts[0]), schema_keys("LayoutPart"));
    assert_eq!(parts[1]["id"], "q2b");

    let (status, headers, pdf) = raw(
        &scratch,
        "POST",
        &format!("{base}/pdf"),
        serde_json::json!({ "qa_markdown": PRINT_KEY, "version": null, "style_id": null })
            .to_string()
            .into_bytes(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/pdf");
    assert_eq!(
        headers["content-disposition"],
        "inline; filename=\"assignment.pdf\""
    );
    assert_eq!(headers["cache-control"], "no-store");
    assert!(pdf.starts_with(b"%PDF"));
    assert_eq!(gradercraft_core::pdf::page_count(&pdf).unwrap(), 1);

    // What cannot be printed says why, in the shape the web app reads.
    let versioned =
        "---\ntitle: T\n---\n\n## Version A\n\n- (1 point) a\n  - **Answer**\n    - x\n";
    for (body, status, message) in [
        (
            serde_json::json!({ "qa_markdown": versioned, "version": "Z" }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose an available assignment version.",
        ),
        (
            serde_json::json!({ "qa_markdown": PRINT_KEY, "style_id": "nope" }),
            StatusCode::NOT_FOUND,
            "Assignment style not found.",
        ),
        (
            serde_json::json!({ "qa_markdown": PRINT_KEY, "version": "Z" }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose an available assignment version.",
        ),
    ] {
        for path in ["layout", "pdf"] {
            let (s, body) = call(
                &scratch,
                "POST",
                &format!("{base}/{path}"),
                Some(body.clone()),
            )
            .await;
            assert_eq!(
                (s, body["detail"].as_str()),
                (status, Some(message)),
                "{path}"
            );
        }
    }
    let missing = "- (2 points) Q\n  - **Image**\n    - ![x](images/a.png)\n";
    let (s, body) = call(
        &scratch,
        "POST",
        &format!("{base}/pdf"),
        Some(serde_json::json!({ "qa_markdown": missing })),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["detail"]
            .as_str()
            .unwrap()
            .starts_with("Image not found: images/a.png")
    );
    // A key that does not read says where; a body that does not fit is a 422.
    let (s, body) = call(
        &scratch,
        "POST",
        &format!("{base}/layout"),
        Some(serde_json::json!({ "qa_markdown": "just words" })),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["detail"].is_string(), "{body}");
    for body in [
        serde_json::json!({}),
        serde_json::json!({ "qa_markdown": 3 }),
    ] {
        let (s, body) = call(&scratch, "POST", &format!("{base}/pdf"), Some(body)).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(body["detail"].is_array());
    }
}

#[tokio::test]
async fn an_assignments_own_pdf_is_printed_with_its_version() {
    let scratch = Scratch::new(None);
    let (_, one, _) = assignment_with(&scratch, PRINT_KEY).await;
    let (status, headers, pdf) = raw(&scratch, "GET", &format!("{one}/pdf"), vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/pdf");
    assert_eq!(headers["cache-control"], "no-store");
    assert!(pdf.starts_with(b"%PDF"));
    let (status, _, _) = raw(&scratch, "GET", &format!("{one}/pdf?version=A"), vec![]).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, bytes) = raw(&scratch, "GET", &format!("{one}/pdf?version=Z"), vec![]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_of(&bytes)["detail"],
        "Choose an available assignment version."
    );
    let missing = one.replace(one.rsplit('/').next().unwrap(), "nope");
    let (status, _, bytes) = raw(&scratch, "GET", &format!("{missing}/pdf"), vec![]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json_of(&bytes)["detail"], "Assignment not found.");
}

#[tokio::test]
async fn a_formula_sheet_is_kept_then_printed_at_the_end() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api");
    let print = async |key: String| {
        let body = serde_json::json!({ "qa_markdown": key });
        let path = format!("{base}/drafts/pdf");
        let (status, _, pdf) = raw(&scratch, "POST", &path, body.to_string().into_bytes()).await;
        (status, pdf)
    };
    let upload = async |query: &str, body: Vec<u8>| {
        let path = format!("{base}/formula-sheets{query}");
        let (status, _, bytes) = raw(&scratch, "POST", &path, body).await;
        (status, json_of(&bytes))
    };
    // Any PDF will do as a sheet: here a printed assignment.
    let questions = "- (4 points) Use the sheet.\n";
    let (_, sheet) = print(format!("---\ntitle: Formulas\n---\n\n{questions}")).await;
    let (status, kept) = upload("?filename=formulas.pdf", sheet).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(keys(&kept), schema_keys("UploadedFormulaSheet"));
    let src = kept["src"].as_str().unwrap();
    assert!(src.starts_with("assets/") && src.ends_with(".pdf"), "{src}");

    let key = |sheet: &str| {
        format!("---\ntitle: Quiz\nblank_pages: 1\nformula_sheet: {sheet}\n---\n\n{questions}")
    };
    let (status, pdf) = print(key(src)).await;
    assert_eq!(status, StatusCode::OK);
    let pages = gradercraft_core::pdf::page_count(&pdf).unwrap() as u64;
    assert_eq!(pages, 1 + 1 + kept["pages"].as_u64().unwrap());
    let (status, body) = print(key("assets/gone.pdf")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_of(&body)["detail"],
        "Formula sheet not found: assets/gone.pdf. Remove it and add the PDF again."
    );

    let (status, body) = upload("?filename=formulas.png", PNG.to_vec()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["detail"],
        "A formula sheet must be a PDF. Save the file as a PDF and add that one."
    );
    let large = vec![0; 20 * 1024 * 1024 + 1];
    let (status, body) = upload("?filename=big.pdf", large).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["detail"], "A formula sheet can be at most 20 MB.");
    let (status, body) = upload("", PNG.to_vec()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["detail"][0]["loc"],
        serde_json::json!(["query", "filename"])
    );
}

#[tokio::test]
async fn a_question_picture_is_kept_then_printed() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api");

    let (status, _, bytes) = raw(
        &scratch,
        "POST",
        &format!("{base}/question-images?filename=graph.png"),
        PNG.to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let image = json_of(&bytes);
    assert_eq!(keys(&image), schema_keys("UploadedImage"));
    let src = image["src"].as_str().unwrap();
    assert!(src.starts_with("assets/") && src.ends_with(".png"), "{src}");
    // The same picture is the same asset, and it is served.
    let (_, _, again) = raw(
        &scratch,
        "POST",
        &format!("{base}/question-images?filename=other.png"),
        PNG.to_vec(),
    )
    .await;
    assert_eq!(json_of(&again), image);
    let (status, bytes) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        &format!("/courses/{id}{}", image["url"].as_str().unwrap()),
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(bytes.starts_with(b"\x89PNG"));

    let key = format!(
        "---\ntitle: Pictures\n---\n\n- (4 points) Use the graph.\n  - **Image**\n    - ![Graph]({src}){{width=60%}}\n"
    );
    let (status, headers, pdf) = raw(
        &scratch,
        "POST",
        &format!("{base}/drafts/pdf"),
        serde_json::json!({ "qa_markdown": key })
            .to_string()
            .into_bytes(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/pdf");
    assert!(pdf.starts_with(b"%PDF"));

    for (query, body, status, message) in [
        (
            "filename=notes.txt",
            b"hello".to_vec(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose a PNG, JPEG, HEIC, PDF or SVG image.",
        ),
        (
            "filename=a.png",
            b"hello".to_vec(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "Can't read this file as an image. Try a PNG or JPEG.",
        ),
        (
            "filename=big.png",
            vec![0; 10 * 1024 * 1024 + 1],
            StatusCode::PAYLOAD_TOO_LARGE,
            "A picture can be at most 10 MB.",
        ),
    ] {
        let (s, _, bytes) = raw(
            &scratch,
            "POST",
            &format!("{base}/question-images?{query}"),
            body,
        )
        .await;
        assert_eq!(
            (s, json_of(&bytes)["detail"].as_str()),
            (status, Some(message))
        );
    }
    let (s, _, bytes) = raw(
        &scratch,
        "POST",
        &format!("{base}/question-images"),
        PNG.to_vec(),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_of(&bytes)["detail"][0]["loc"],
        serde_json::json!(["query", "filename"])
    );
}

/// Saving the key is all a teacher does: the outline and the pages per student
/// of the scans are there after creating, and follow every save.
#[tokio::test]
async fn the_outline_and_scan_pages_follow_every_save_of_the_key() {
    let scratch = Scratch::new(None);
    let (_, one, _) = assignment_with(&scratch, QUIZ).await;
    let views = async || {
        let (status, outline) = call(&scratch, "GET", &format!("{one}/outline"), None).await;
        assert_eq!(status, StatusCode::OK, "{outline}");
        let (status, setup) = call(&scratch, "GET", &format!("{one}/scan-setup"), None).await;
        assert_eq!(status, StatusCode::OK, "{setup}");
        (outline, setup)
    };
    let (outline, setup) = views().await;
    assert_eq!(outline["versions_with_own_pdf"], serde_json::json!([]));
    assert_eq!(outline["outline"]["name_box"]["page"], 1);
    assert_eq!(outline["outline"]["id_box"]["page"], 1);
    let boxes = |outline: &Value, question: usize| {
        let boxes = &outline["outline"]["questions"][question]["boxes"];
        boxes.as_array().unwrap().len()
    };
    assert_eq!(boxes(&outline, 0), 1);
    assert_eq!(
        (&setup["pages"], &setup["versions"][0]["generated"]),
        (&serde_json::json!(1), &Value::Bool(true))
    );

    // A question on a page of its own, saved without the editor's edits.
    let longer = format!("{QUIZ}- (1 point) Why?\n  - **New page**\n");
    let save = serde_json::json!({ "qa_markdown": longer, "expected_qa_markdown": QUIZ });
    let (status, saved) = call(&scratch, "PUT", &one, Some(save)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (outline, setup) = views().await;
    assert_eq!(boxes(&outline, 1), 1);
    assert_eq!(setup["pages"], 2);

    // A picture that is not there does not stop the save, but there is no PDF.
    let broken = format!("{longer}  - **Image**\n    - ![p](assets/gone.png)\n");
    let save = serde_json::json!({ "qa_markdown": broken, "expected_qa_markdown": longer });
    let (status, saved) = call(&scratch, "PUT", &one, Some(save)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (outline, setup) = views().await;
    assert_eq!(outline["template"], Value::Null);
    assert_eq!(setup["pages"], Value::Null);
}

#[tokio::test]
async fn a_template_is_generated_read_replaced_and_refused_once_papers_arrive() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, PRINT_KEY).await;
    without_outline(&folder, &one);
    let assignment_id = one.rsplit('/').next().unwrap().to_string();
    let template = format!("{one}/template");

    let (status, _, bytes) = raw(&scratch, "GET", &template, vec![]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        json_of(&bytes)["detail"],
        "This assignment has no template yet."
    );

    let (status, outline) = call(&scratch, "POST", &format!("{template}/generate"), None).await;
    assert_eq!(status, StatusCode::OK, "{outline}");
    assert_eq!(keys(&outline), schema_keys("AssignmentOutline"));
    assert_eq!(outline["template"]["filename"], "template.pdf");
    assert_eq!(outline["template"]["page_count"], 1);
    assert_eq!(outline["versions_with_template"], serde_json::json!([""]));
    assert_eq!(outline["versions_with_regions"], serde_json::json!([""]));
    assert_eq!(outline["style_id"], Value::Null);
    assert_eq!(outline["lock"], Value::Null);
    let boxes = outline["outline"]["questions"].as_array().unwrap();
    assert_eq!(boxes[0]["boxes"].as_array().unwrap().len(), 1);
    assert_eq!(boxes[1]["parts"][1]["boxes"].as_array().unwrap().len(), 1);
    assert_eq!(outline["outline"]["name_box"]["page"], 1);

    let (status, headers, pdf) = raw(&scratch, "GET", &template, vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/pdf");
    assert_eq!(
        headers["content-disposition"],
        "inline; filename=\"template.pdf\""
    );
    assert!(pdf.starts_with(b"%PDF"));

    // The teacher's own PDF replaces it.
    let (status, outline) = {
        let (s, _, bytes) = raw(
            &scratch,
            "PUT",
            &format!("{template}?filename=My%20quiz.pdf"),
            pdf.clone(),
        )
        .await;
        (s, json_of(&bytes))
    };
    assert_eq!(status, StatusCode::OK, "{outline}");
    assert_eq!(keys(&outline), schema_keys("AssignmentOutline"));
    assert_eq!(outline["template"]["filename"], "My quiz.pdf");
    assert_eq!(outline["versions_with_regions"], serde_json::json!([""]));
    let (_, headers, _) = raw(&scratch, "GET", &template, vec![]).await;
    assert_eq!(
        headers["content-disposition"],
        "inline; filename*=utf-8''My%20quiz.pdf"
    );

    for (query, body, status, message) in [
        (
            "filename=a.png",
            pdf.clone(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose a PDF file.",
        ),
        (
            "filename=a.pdf",
            b"nope".to_vec(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose a PDF file.",
        ),
        (
            "filename=a.pdf&version=Z",
            pdf.clone(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose an available assignment version.",
        ),
        (
            "filename=a.pdf",
            vec![0; 50 * 1024 * 1024 + 1],
            StatusCode::PAYLOAD_TOO_LARGE,
            "Templates can be at most 50 MB.",
        ),
    ] {
        let (s, _, bytes) = raw(&scratch, "PUT", &format!("{template}?{query}"), body).await;
        assert_eq!(
            (s, json_of(&bytes)["detail"].as_str()),
            (status, Some(message)),
            "{query}"
        );
    }
    let (s, _, bytes) = raw(&scratch, "PUT", &template, pdf.clone()).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_of(&bytes)["detail"][0]["type"], "missing");
    let (s, body) = call(
        &scratch,
        "POST",
        &format!("{template}/generate?style=nope"),
        None,
    )
    .await;
    assert_eq!(
        (s, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment style not found."))
    );
    let (s, body) = call(
        &scratch,
        "POST",
        &format!("{template}/generate?version=Z"),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (s, body) = call(
        &scratch,
        "POST",
        &format!("{template}/generate?style="),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let gone = format!("{}/nope/template", one.rsplit_once('/').unwrap().0);
    let (s, _, _) = raw(
        &scratch,
        "PUT",
        &format!("{gone}?filename=a.pdf"),
        pdf.clone(),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, body) = call(&scratch, "POST", &format!("{gone}/generate"), None).await;
    assert_eq!(
        (s, body["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment not found."))
    );

    // With papers, the questions are fixed: the template is too.
    add_paper(&folder, &assignment_id, 1, &[("q1", 1.0)]);
    let reason =
        "This assignment has submissions, so you can move its boxes but not change its questions.";
    let (s, body) = call(&scratch, "POST", &format!("{template}/generate"), None).await;
    assert_eq!(
        (s, body["detail"].as_str()),
        (StatusCode::CONFLICT, Some(reason))
    );
    let (s, _, bytes) = raw(&scratch, "PUT", &format!("{template}?filename=a.pdf"), pdf).await;
    assert_eq!(
        (s, json_of(&bytes)["detail"].as_str()),
        (StatusCode::CONFLICT, Some(reason))
    );
}

#[tokio::test]
async fn an_assignment_is_made_from_a_teachers_pdf() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let base = format!("/courses/{id}/api");
    let (_, _, pdf) = raw(
        &scratch,
        "POST",
        &format!("{base}/drafts/pdf"),
        serde_json::json!({ "qa_markdown": PRINT_KEY })
            .to_string()
            .into_bytes(),
    )
    .await;

    let (status, _, bytes) = raw(
        &scratch,
        "POST",
        &format!(
            "{base}/assignments/from-template?title=%20Midterm%20%20one&filename=scans%2Fmid.pdf"
        ),
        pdf.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let made = json_of(&bytes);
    assert_eq!(keys(&made), schema_keys("Assignment"));
    assert_eq!(made["title"], "Midterm one");
    let (_, list) = call(&scratch, "GET", &format!("{base}/assignments"), None).await;
    assert_eq!(list[0]["id"], made["id"]);
    let (status, headers, template) = raw(
        &scratch,
        "GET",
        &format!(
            "{base}/assignments/{}/template",
            made["id"].as_str().unwrap()
        ),
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers["content-disposition"],
        "inline; filename=\"mid.pdf\""
    );
    assert_eq!(template, pdf);

    let long = "x".repeat(201);
    for (query, body, status, message) in [
        (
            "title=%20%20&filename=a.pdf",
            pdf.clone(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "Enter an assignment name.",
        ),
        (
            "title=T&filename=a.txt",
            pdf.clone(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose a PDF file.",
        ),
        (
            "title=T&filename=a.pdf",
            b"nope".to_vec(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose a PDF file.",
        ),
    ] {
        let (s, _, bytes) = raw(
            &scratch,
            "POST",
            &format!("{base}/assignments/from-template?{query}"),
            body,
        )
        .await;
        assert_eq!(
            (s, json_of(&bytes)["detail"].as_str()),
            (status, Some(message)),
            "{query}"
        );
    }
    for (query, kind, field) in [
        ("filename=a.pdf".to_string(), "missing", "title"),
        ("title=T".to_string(), "missing", "filename"),
        (
            format!("title={long}&filename=a.pdf"),
            "string_too_long",
            "title",
        ),
        (
            "title=&filename=a.pdf".to_string(),
            "string_too_short",
            "title",
        ),
    ] {
        let (s, _, bytes) = raw(
            &scratch,
            "POST",
            &format!("{base}/assignments/from-template?{query}"),
            pdf.clone(),
        )
        .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
        let issue = &json_of(&bytes)["detail"][0];
        assert_eq!(
            (issue["type"].as_str(), &issue["loc"]),
            (Some(kind), &serde_json::json!(["query", field]))
        );
    }
}

// Local accounts and the signed-in guard.

const SESSION_KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";
const GOOD_PASSWORD: &str = "a long enough password";

/// A server with sign-in on; `boss@school.edu` is an admin.
fn signed_in_scratch() -> Scratch {
    use gradercraft_core::settings::{SecretsFile, SignInFile};
    let dir = tempfile::tempdir().unwrap();
    let registry = Registry::open(&dir.path().join("server")).unwrap();
    let file = SignInFile {
        enabled: true,
        admins: ["boss@school.edu".to_string()].into(),
        ..SignInFile::default()
    };
    let secrets = SecretsFile {
        session_key: SESSION_KEY.into(),
        ..SecretsFile::default()
    };
    let settings = ServerSettings::from_parts(&file, &secrets, |_| None).unwrap();
    let state = AppState::new(
        registry,
        "abcdef0123456789".into(),
        None,
        settings,
        outside(),
    )
    .unwrap();
    Scratch { dir, state }
}

struct Reply {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Value,
}

impl Reply {
    /// The `name=value` of the session cookie this reply sets.
    fn cookie(&self) -> String {
        let set = self.headers["set-cookie"].to_str().unwrap();
        set.split(';').next().unwrap().to_string()
    }
}

async fn request(
    app: axum::Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> Reply {
    let mut builder = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let request = match body {
        Some(body) => builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    Reply {
        status,
        headers,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    }
}

/// From another computer, through a proxy in front of GraderCraft.
async fn remote(
    scratch: &Scratch,
    method: &str,
    uri: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> Reply {
    let mut headers = vec![
        ("host", "grader.example.edu"),
        ("x-forwarded-for", "203.0.113.7"),
        ("x-forwarded-proto", "https"),
    ];
    if let Some(cookie) = cookie {
        headers.push(("cookie", cookie));
    }
    request(scratch.app("127.0.0.1:50001"), method, uri, &headers, body).await
}

/// From the person at the server's own computer.
async fn at_computer(scratch: &Scratch, method: &str, uri: &str, body: Option<Value>) -> Reply {
    request(
        scratch.app("127.0.0.1:50000"),
        method,
        uri,
        &[("host", "127.0.0.1:8100")],
        body,
    )
    .await
}

/// A course made by the owner in `folder` (under the scratch folder).
async fn course_in(scratch: &Scratch, number: &str, folder: &str) -> (String, std::path::PathBuf) {
    let folder = scratch.dir.path().join(folder);
    let reply = at_computer(
        scratch,
        "POST",
        "/api/workspaces",
        Some(serde_json::json!({"number": number, "name": "Course", "folder": folder.to_string_lossy()})),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    (reply.body["id"].as_str().unwrap().to_string(), folder)
}

fn add_staff(folder: &std::path::Path, email: &str, role: &str) {
    gradercraft_core::course::Course::open(folder)
        .unwrap()
        .write(|db| {
            db.execute(
                "INSERT INTO staff (email, role) VALUES (?1, ?2)",
                [email, role],
            )?;
            Ok(())
        })
        .unwrap();
}

/// The owner invites `email`; the invite's token.
async fn invite(scratch: &Scratch, email: &str) -> String {
    let reply = at_computer(
        scratch,
        "POST",
        "/api/invites",
        Some(serde_json::json!({ "email": email })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    let path = reply.body["path"].as_str().unwrap();
    path.strip_prefix("/auth/invite#").unwrap().to_string()
}

/// Invite `email`, set the password from another computer, and return the
/// session cookie.
async fn account(scratch: &Scratch, email: &str) -> String {
    let token = invite(scratch, email).await;
    let reply = remote(
        scratch,
        "POST",
        "/auth/invite",
        None,
        Some(serde_json::json!({ "token": token, "password": GOOD_PASSWORD })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.cookie()
}

#[tokio::test]
async fn an_invited_grader_signs_in_and_reaches_only_their_course() {
    let scratch = signed_in_scratch();
    let (a, folder_a) = course_in(&scratch, "CS 146", "Courses/a").await;
    let (b, _) = course_in(&scratch, "CS 147", "Courses/b").await;
    add_staff(&folder_a, "ta@school.edu", "grader");

    // Not signed in: the API says so, pages go to the sign-in page, and the
    // sign-in pages themselves are open.
    let reply = remote(&scratch, "GET", "/api/workspaces", None, None).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.body["detail"], "Sign in to use this server.");
    let reply = remote(&scratch, "GET", &format!("/courses/{a}/api/me"), None, None).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let reply = remote(
        &scratch,
        "GET",
        &format!("/courses/{a}/grade?x=1"),
        None,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(
        reply.headers["location"],
        format!("/auth/login?next=/courses/{a}/grade%3Fx%3D1").as_str()
    );
    for page in ["/auth/login", "/auth/invite"] {
        let reply = remote(&scratch, "GET", page, None, None).await;
        assert!(
            matches!(
                reply.status,
                StatusCode::OK | StatusCode::SERVICE_UNAVAILABLE
            ),
            "{page}: {}",
            reply.status
        );
    }
    let reply = remote(&scratch, "GET", "/auth/me", None, None).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        (reply.body["enabled"].clone(), reply.body["user"].clone()),
        (Value::Bool(true), Value::Null)
    );

    // The owner invites; the link holds the token after `#` only.
    let made = at_computer(
        &scratch,
        "POST",
        "/api/invites",
        Some(serde_json::json!({"email": " TA@School.edu "})),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED);
    assert_eq!(keys(&made.body), schema_keys("Invite"));
    assert_eq!(made.body["email"], "ta@school.edu");
    assert_eq!(made.headers["cache-control"], "no-store");
    let token = made.body["path"]
        .as_str()
        .unwrap()
        .strip_prefix("/auth/invite#")
        .unwrap()
        .to_string();
    assert_eq!(token.len(), 64);
    assert!(
        made.body["expires_at"]
            .as_str()
            .unwrap()
            .ends_with("+00:00")
    );

    // Setting the password: too short is refused and keeps the invite.
    let short = remote(
        &scratch,
        "POST",
        "/auth/invite",
        None,
        Some(serde_json::json!({"token": token, "password": "short"})),
    )
    .await;
    assert_eq!(short.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        short.body["detail"],
        "Use a password of at least 10 characters."
    );
    let accepted = remote(
        &scratch,
        "POST",
        "/auth/invite",
        None,
        Some(serde_json::json!({"token": token, "password": GOOD_PASSWORD})),
    )
    .await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.body);
    assert_eq!(keys(&accepted.body), schema_keys("SignedIn"));
    assert_eq!(accepted.body["user"]["email"], "ta@school.edu");
    assert_eq!(accepted.body["next"], "/");
    let set = accepted.headers["set-cookie"].to_str().unwrap();
    assert!(set.starts_with("gradercraft_session="), "{set}");
    for flag in [
        "; Path=/",
        "; Max-Age=43200",
        "; HttpOnly",
        "; SameSite=Lax",
    ] {
        assert!(set.contains(flag), "{set}");
    }
    assert!(!set.contains("Secure"), "secure_cookie is off: {set}");
    assert!(!set.contains(GOOD_PASSWORD) && !set.contains(&token));
    let cookie = accepted.cookie();

    // The link works once.
    let again = remote(
        &scratch,
        "POST",
        "/auth/invite",
        None,
        Some(serde_json::json!({"token": token, "password": GOOD_PASSWORD})),
    )
    .await;
    assert_eq!(again.status, StatusCode::GONE);
    assert_eq!(
        again.body["detail"],
        "This invite link has expired or was already used. Ask for a new one."
    );

    // Signed in: who they are, and only their course.
    let me = remote(&scratch, "GET", "/auth/me", Some(&cookie), None).await;
    assert_eq!(keys(&me.body), schema_keys("AuthStatus"));
    assert_eq!(me.body["user"]["email"], "ta@school.edu");
    assert_eq!(
        (me.body["admin"].clone(), me.body["role"].clone()),
        (Value::Bool(false), Value::Null)
    );
    let listed = remote(&scratch, "GET", "/api/workspaces", Some(&cookie), None).await;
    assert_eq!(listed.status, StatusCode::OK);
    let ids: Vec<&str> = listed
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [a.as_str()]);
    let viewer = remote(
        &scratch,
        "GET",
        &format!("/courses/{a}/api/me"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(viewer.status, StatusCode::OK);
    assert_eq!(keys(&viewer.body), schema_keys("Viewer"));
    assert_eq!(viewer.body["login"], "ta@school.edu");
    assert_eq!(viewer.body["role"], "grader");
    assert_eq!(viewer.body["owner"], scratch.state.inner.owner.as_str());
    assert_eq!(viewer.body["may_change_others"], false);
    let in_course = remote(
        &scratch,
        "GET",
        &format!("/courses/{a}/auth/me"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(in_course.body["role"], "grader");
    let reply = remote(
        &scratch,
        "GET",
        &format!("/courses/{a}/api/workspace"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    let other = remote(
        &scratch,
        "GET",
        &format!("/courses/{b}/api/me"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(other.status, StatusCode::FORBIDDEN);
    assert_eq!(
        other.body["detail"],
        "You do not have access to this course."
    );

    // A grader may not manage the roster, the course checks, the course list or invites.
    for (method, path, body, message) in [
        (
            "GET",
            format!("/courses/{a}/api/roster"),
            None,
            "Only instructors can manage the roster.",
        ),
        (
            "POST",
            format!("/courses/{a}/api/roster/students"),
            Some(serde_json::json!({"name": "Ann"})),
            "Only instructors can manage the roster.",
        ),
        (
            "PATCH",
            format!("/courses/{a}/api/course/checks"),
            Some(serde_json::json!({})),
            "Only instructors can change the course checks.",
        ),
        (
            "PATCH",
            format!("/courses/{a}/api/course/points"),
            Some(serde_json::json!({})),
            "Only instructors can change the course checks.",
        ),
        (
            "POST",
            format!("/courses/{a}/api/assignment-styles"),
            Some(serde_json::json!({})),
            "Only instructors can change assignment styles.",
        ),
        (
            "POST",
            "/api/workspaces".to_string(),
            Some(serde_json::json!({"number": "X 1"})),
            "Only admins can add or remove courses.",
        ),
        (
            "DELETE",
            format!("/api/workspaces/{a}"),
            None,
            "Only admins can add or remove courses.",
        ),
        (
            "POST",
            format!("/api/workspaces/{a}/delete"),
            Some(serde_json::json!({"number": "CS 146"})),
            "Only admins can add or remove courses.",
        ),
        (
            "GET",
            format!("/api/workspaces/{a}/freed-space"),
            None,
            "Only admins can add or remove courses.",
        ),
        (
            "PUT",
            format!("/api/workspaces/{a}"),
            Some(serde_json::json!({"number": "CS 999"})),
            "Only this course's instructors can edit it.",
        ),
        (
            "POST",
            format!("/api/workspaces/{a}/move"),
            Some(serde_json::json!({"folder": "/tmp/x"})),
            "Only this course's instructors can edit it.",
        ),
        (
            "POST",
            "/api/invites".to_string(),
            Some(serde_json::json!({"email": "x@school.edu"})),
            "Only admins can invite people.",
        ),
        (
            "POST",
            "/api/server/quit".to_string(),
            None,
            "Only the person at this computer can quit GraderCraft.",
        ),
    ] {
        let reply = remote(&scratch, method, &path, Some(&cookie), body).await;
        assert_eq!(
            reply.status,
            StatusCode::FORBIDDEN,
            "{method} {path}: {}",
            reply.body
        );
        assert_eq!(reply.body["detail"], message, "{method} {path}");
    }
    let server = remote(&scratch, "GET", "/api/server", Some(&cookie), None).await;
    assert_eq!(server.body["can_quit"], false);
    assert_eq!(
        scratch.state.inner.registry.get(&a).unwrap().course.number,
        "CS 146"
    );

    // Signing out ends the session everywhere, and the cookie goes.
    let out = remote(&scratch, "POST", "/auth/logout", Some(&cookie), None).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
    assert!(
        out.headers["set-cookie"]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    let after = remote(&scratch, "GET", "/api/workspaces", Some(&cookie), None).await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED);
    assert!(
        after.headers["set-cookie"]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );

    // Back in with the password, any letter case in the email; `next` is
    // followed only to a page on this server.
    let next = format!("/courses/{a}/grade");
    let back = remote(
        &scratch,
        "POST",
        "/auth/login",
        None,
        Some(
            serde_json::json!({"email": "Ta@School.EDU", "password": GOOD_PASSWORD, "next": next}),
        ),
    )
    .await;
    assert_eq!(back.status, StatusCode::OK, "{}", back.body);
    assert_eq!(back.body["next"], next.as_str());
    assert_eq!(back.headers["cache-control"], "no-store");
    let cookie = back.cookie();
    let viewer = remote(
        &scratch,
        "GET",
        &format!("/courses/{a}/api/me"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(viewer.body["login"], "ta@school.edu");
    let elsewhere = remote(
        &scratch,
        "POST",
        "/auth/login",
        None,
        Some(serde_json::json!({"email": "ta@school.edu", "password": GOOD_PASSWORD, "next": "https://evil.example/"})),
    )
    .await;
    assert_eq!(elsewhere.body["next"], "/");

    // Taken off the staff list: the course is closed to them at once.
    gradercraft_core::course::Course::open(&folder_a)
        .unwrap()
        .write(|db| {
            db.execute("DELETE FROM staff", [])?;
            Ok(())
        })
        .unwrap();
    let gone = remote(
        &scratch,
        "GET",
        &format!("/courses/{a}/api/me"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(gone.status, StatusCode::FORBIDDEN);
    let listed = remote(&scratch, "GET", "/api/workspaces", Some(&cookie), None).await;
    assert_eq!(listed.body, serde_json::json!([]));
}

#[tokio::test]
async fn instructors_and_admins_get_their_rights_and_the_owner_keeps_theirs() {
    let scratch = signed_in_scratch();
    let (a, folder_a) = course_in(&scratch, "CS 146", "Courses/a").await;
    let (b, _) = course_in(&scratch, "CS 147", "Courses/b").await;
    add_staff(&folder_a, "prof@school.edu", "instructor");
    let prof = account(&scratch, "prof@school.edu").await;
    let boss = account(&scratch, "boss@school.edu").await;

    // An instructor on the staff list manages the roster and checks, edits
    // the course, but is not the owner and not an admin.
    let roster = remote(
        &scratch,
        "GET",
        &format!("/courses/{a}/api/roster"),
        Some(&prof),
        None,
    )
    .await;
    assert_eq!(roster.status, StatusCode::OK, "{}", roster.body);
    let checks = remote(
        &scratch,
        "PATCH",
        &format!("/courses/{a}/api/course/checks"),
        Some(&prof),
        Some(serde_json::json!({})),
    )
    .await;
    assert_eq!(checks.status, StatusCode::OK, "{}", checks.body);
    let renamed = remote(
        &scratch,
        "PUT",
        &format!("/api/workspaces/{a}"),
        Some(&prof),
        Some(serde_json::json!({"number": "CS 146A", "name": "Course"})),
    )
    .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    let key = remote(
        &scratch,
        "PUT",
        &format!("/courses/{a}/api/assignments/none/answer-key"),
        Some(&prof),
        Some(serde_json::json!({"qa_markdown": "", "expected_qa_markdown": ""})),
    )
    .await;
    assert_eq!(key.status, StatusCode::FORBIDDEN);
    assert_eq!(
        key.body["detail"],
        format!(
            "Only {}, who owns this course, can replace its answer key.",
            scratch.state.inner.owner
        )
        .as_str()
    );
    let other = remote(
        &scratch,
        "PUT",
        &format!("/api/workspaces/{b}"),
        Some(&prof),
        Some(serde_json::json!({"number": "X"})),
    )
    .await;
    assert_eq!(other.status, StatusCode::FORBIDDEN);
    let unknown = remote(
        &scratch,
        "PUT",
        "/api/workspaces/nope",
        Some(&prof),
        Some(serde_json::json!({"number": "X"})),
    )
    .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);

    // An admin is an instructor everywhere and may invite, but still cannot
    // choose folders on the server's computer.
    let me = remote(&scratch, "GET", "/auth/me", Some(&boss), None).await;
    assert_eq!(
        (me.body["admin"].clone(), me.body["role"].clone()),
        (Value::Bool(true), Value::from("instructor"))
    );
    let listed = remote(&scratch, "GET", "/api/workspaces", Some(&boss), None).await;
    assert_eq!(listed.body.as_array().unwrap().len(), 2);
    let viewer = remote(
        &scratch,
        "GET",
        &format!("/courses/{b}/api/me"),
        Some(&boss),
        None,
    )
    .await;
    assert_eq!(viewer.body["role"], "instructor");
    let invited = remote(
        &scratch,
        "POST",
        "/api/invites",
        Some(&boss),
        Some(serde_json::json!({"email": "new@school.edu"})),
    )
    .await;
    assert_eq!(invited.status, StatusCode::CREATED);
    let folder = remote(
        &scratch,
        "POST",
        "/api/workspaces",
        Some(&boss),
        Some(serde_json::json!({"number": "CS 148", "name": "Course", "folder": "/tmp/anywhere"})),
    )
    .await;
    assert_eq!(folder.status, StatusCode::FORBIDDEN);
    assert_eq!(
        folder.body["detail"],
        "Only the person at the computer running GraderCraft can choose the folder."
    );

    // The person at the server's own computer stays the owner with sign-in on.
    let me = at_computer(&scratch, "GET", "/auth/me", None).await;
    assert_eq!(
        (
            me.body["enabled"].clone(),
            me.body["admin"].clone(),
            me.body["role"].clone(),
            me.body["user"].clone()
        ),
        (
            Value::Bool(true),
            Value::Bool(true),
            Value::from("instructor"),
            Value::Null
        )
    );
    let viewer = at_computer(&scratch, "GET", &format!("/courses/{a}/api/me"), None).await;
    assert_eq!(viewer.body["login"], viewer.body["owner"]);
    let server = at_computer(&scratch, "GET", "/api/server", None).await;
    assert_eq!(server.body["can_quit"], true);
    // Signed in at the server's computer, the session decides, not the place.
    let signed = request(
        scratch.app("127.0.0.1:50000"),
        "GET",
        "/api/server",
        &[("host", "127.0.0.1:8100"), ("cookie", &prof)],
        None,
    )
    .await;
    assert_eq!(signed.body["can_quit"], false);
}

#[tokio::test]
async fn wrong_passwords_are_refused_alike_and_then_slowed_down() {
    let scratch = signed_in_scratch();
    account(&scratch, "ta@school.edu").await;
    for email in ["ta@school.edu", "nobody@school.edu"] {
        let reply = remote(
            &scratch,
            "POST",
            "/auth/login",
            None,
            Some(serde_json::json!({"email": email, "password": "not the password"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        assert_eq!(
            reply.body["detail"],
            "That email and password don't match an account on this server."
        );
        assert!(!reply.headers.contains_key("set-cookie"));
    }
    // Past the free tries each counted failure doubles the wait (1 s, 2 s,
    // 4 s...), but a try refused during a wait is not counted. How far the
    // wait grows therefore depends on how long each password check takes,
    // which is much longer on a slow computer. So keep failing until the
    // server asks for a wait of at least 2 seconds. The throttle counts
    // whole seconds, so a stated wait of 2 leaves at least 1 real second,
    // plenty for the single quick request below.
    let started = std::time::Instant::now();
    loop {
        let reply = remote(
            &scratch,
            "POST",
            "/auth/login",
            None,
            Some(serde_json::json!({"email": "ta@school.edu", "password": "not the password"})),
        )
        .await;
        let retry_after: u64 = reply
            .headers
            .get("retry-after")
            .map_or(0, |value| value.to_str().unwrap().parse().unwrap());
        if retry_after >= 2 {
            break;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "the sign-in wait never reached 2 seconds"
        );
        if retry_after > 0 {
            // Refused during a 1-second wait: let it pass instead of
            // flooding the server.
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }
    // Now even the right password waits.
    let slowed = remote(
        &scratch,
        "POST",
        "/auth/login",
        None,
        Some(serde_json::json!({"email": "TA@school.edu", "password": GOOD_PASSWORD})),
    )
    .await;
    assert_eq!(slowed.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        slowed.body["detail"],
        "Too many sign-in attempts. Try again in 1 minute."
    );
    assert!(slowed.headers.contains_key("retry-after"));
    // Another address from the same client is not slowed yet.
    let other = remote(
        &scratch,
        "POST",
        "/auth/login",
        None,
        Some(serde_json::json!({"email": "else@school.edu", "password": GOOD_PASSWORD})),
    )
    .await;
    assert_eq!(other.status, StatusCode::UNAUTHORIZED);
    // A body without both fields is a 422 that does not echo the password.
    let bad = remote(
        &scratch,
        "POST",
        "/auth/login",
        None,
        Some(serde_json::json!({"email": "x@school.edu", "password": 1234567890})),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(!bad.body.to_string().contains("1234567890"));
}

#[tokio::test]
async fn sign_in_refusals_forged_cookies_and_other_sites() {
    // Sign-in off: the account routes are not there to use.
    let off = Scratch::new(None);
    for path in ["/auth/login", "/auth/invite"] {
        let reply = remote(
            &off,
            "POST",
            path,
            None,
            Some(serde_json::json!({"email": "a@b.co", "password": "x", "token": "t"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(reply.body["detail"], "Sign-in is off on this server.");
    }
    let reply = at_computer(
        &off,
        "POST",
        "/api/invites",
        Some(serde_json::json!({"email": "a@b.co"})),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(
        reply.body["detail"],
        "Turn sign-in on before inviting people."
    );
    let reply = remote(
        &off,
        "POST",
        "/api/invites",
        None,
        Some(serde_json::json!({"email": "a@b.co"})),
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(
        reply.body["detail"],
        "Remote access is disabled for this workspace."
    );

    let scratch = signed_in_scratch();
    // An address that is not an email is refused.
    let reply = at_computer(
        &scratch,
        "POST",
        "/api/invites",
        Some(serde_json::json!({"email": "not an email"})),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.body["detail"],
        "Enter one email address sign-in allows (any domain)."
    );
    // Nobody may make invites without being signed in.
    let reply = remote(
        &scratch,
        "POST",
        "/api/invites",
        None,
        Some(serde_json::json!({"email": "a@b.co"})),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    // An unknown or malformed token.
    let reply = remote(
        &scratch,
        "POST",
        "/auth/invite",
        None,
        Some(serde_json::json!({"token": "ab".repeat(32), "password": GOOD_PASSWORD})),
    )
    .await;
    assert_eq!(reply.status, StatusCode::GONE);

    let cookie = account(&scratch, "ta@school.edu").await;
    let value = cookie.strip_prefix("gradercraft_session=").unwrap();
    let (payload, tag) = value.split_once('.').unwrap();
    // A changed signature, a payload claiming another account, or junk: not signed in.
    let forged_payload: String = format!("1|boss@school.edu|1|{}", u64::MAX / 2)
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect();
    for forged in [
        format!("gradercraft_session={payload}.{}", "0".repeat(tag.len())),
        format!("gradercraft_session={forged_payload}.{tag}"),
        "gradercraft_session=junk".to_string(),
    ] {
        let reply = remote(&scratch, "GET", "/api/workspaces", Some(&forged), None).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{forged}");
        assert!(
            reply.headers["set-cookie"]
                .to_str()
                .unwrap()
                .contains("Max-Age=0")
        );
    }
    // The real cookie still works.
    let reply = remote(&scratch, "GET", "/api/workspaces", Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK);

    // Another site cannot sign someone in, out, or invite (CSRF).
    for (path, body) in [
        (
            "/auth/login",
            serde_json::json!({"email": "ta@school.edu", "password": GOOD_PASSWORD}),
        ),
        ("/auth/logout", serde_json::json!({})),
        (
            "/auth/invite",
            serde_json::json!({"token": "t", "password": GOOD_PASSWORD}),
        ),
        ("/api/invites", serde_json::json!({"email": "x@school.edu"})),
    ] {
        let reply = request(
            scratch.app("127.0.0.1:50001"),
            "POST",
            path,
            &[
                ("host", "grader.example.edu"),
                ("x-forwarded-for", "203.0.113.7"),
                ("sec-fetch-site", "cross-site"),
                ("origin", "https://evil.example"),
                ("cookie", &cookie),
            ],
            Some(body),
        )
        .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}");
        assert!(!reply.headers.contains_key("set-cookie"), "{path}");
    }
    // The cross-site logout did not end the session.
    let reply = remote(&scratch, "GET", "/api/workspaces", Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::OK);
}

// Tries are counted before the
// password is checked, and a forwarded address is believed only from a
// proxy on this computer.

#[tokio::test]
async fn guesses_sent_at_once_are_slowed_like_guesses_sent_one_by_one() {
    let scratch = signed_in_scratch();
    account(&scratch, "ta@school.edu").await;
    let free = gradercraft_core::accounts::ACCOUNT_FREE_TRIES as usize;
    let tries = free + 15;
    let burst = (0..tries).map(|_| {
        remote(
            &scratch,
            "POST",
            "/auth/login",
            None,
            Some(serde_json::json!({"email": "ta@school.edu", "password": "not the password"})),
        )
    });
    let replies = futures_util::future::join_all(burst).await;
    let checked = replies
        .iter()
        .filter(|r| r.status == StatusCode::UNAUTHORIZED)
        .count();
    let slowed = replies
        .iter()
        .filter(|r| r.status == StatusCode::TOO_MANY_REQUESTS)
        .count();
    assert_eq!(checked + slowed, tries);
    // Counted only after checking, all of them would be checked. Counted
    // first, only the free tries are, plus one per wait (1 s, 2 s, 4 s)
    // that passes while a busy test machine works through the burst.
    assert!(
        checked <= free + 3,
        "{checked} of {tries} guesses were checked"
    );
}

#[tokio::test]
async fn a_made_up_forwarded_address_does_not_buy_fresh_tries() {
    let scratch = signed_in_scratch();
    let free = gradercraft_core::accounts::CLIENT_FREE_TRIES;
    // Straight from another computer, a new X-Forwarded-For and a new
    // account each time: still one client, slowed after its free tries.
    // Waits are whole seconds from the last try (1, 2, 4, 8), so a try may
    // slip past a short one on a busy machine; never past all four.
    let mut slowed_at = None;
    for i in 0..free + 4 {
        let fake = format!("198.51.100.{i}");
        let reply = request(
            scratch.app("10.0.0.9:40000"),
            "POST",
            "/auth/login",
            &[("host", "grader.example.edu"), ("x-forwarded-for", &fake)],
            Some(serde_json::json!({"email": format!("u{i}@school.edu"), "password": "not the password"})),
        )
        .await;
        if reply.status == StatusCode::TOO_MANY_REQUESTS {
            slowed_at = Some(i);
            break;
        }
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    }
    assert!(slowed_at.is_some_and(|i| i >= free), "{slowed_at:?}");
}

// Who may use the routes that came alongside sign-in.
#[tokio::test]
async fn a_grader_may_not_add_question_pictures_or_blank_assignment_pages() {
    let scratch = signed_in_scratch();
    let (course, folder) = course_in(&scratch, "CS 1", "cs1").await;
    add_staff(&folder, "ta@school.edu", "grader");
    let cookie = account(&scratch, "ta@school.edu").await;
    for (path, message) in [
        (
            format!("/courses/{course}/api/question-images?filename=a.png"),
            "Only instructors can change answer keys.",
        ),
        (
            format!("/courses/{course}/api/formula-sheets?filename=a.pdf"),
            "Only instructors can change answer keys.",
        ),
        (
            format!("/courses/{course}/api/assignment-styles/pages"),
            "Only instructors can change assignment styles.",
        ),
    ] {
        let reply = remote(&scratch, "POST", &path, Some(&cookie), None).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(reply.body["detail"], message, "{path}");
    }
}

#[tokio::test]
async fn a_graded_key_is_saved_by_every_route_and_its_grades_follow() {
    let scratch = Scratch::new(None);
    let (_, one, papers) = two_papers(&scratch).await;
    let url = format!("{one}/submissions/{}/answers/q1", papers[0]);
    let (_, answer) = call(&scratch, "GET", &url, None).await;
    let grade = serde_json::json!({
        "request_id": uuid(), "expected_context_revision": answer["context_revision"],
        "expected_revision": answer["revision"], "rubric_labels": ["Correct"], "analysis": "",
    });
    let (status, body) = call(&scratch, "PUT", &url, Some(grade)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let points = async || {
        let (_, answer) = call(&scratch, "GET", &url, None).await;
        answer["points_awarded"].clone()
    };
    let stored = async || {
        let (_, source) = call(&scratch, "GET", &format!("{one}/source"), None).await;
        source["qa_markdown"].as_str().unwrap().to_string()
    };

    // The whole key, from the editor and from an importer.
    for (path, shape, from, to, expected) in [
        (
            one.clone(),
            "AssignmentSaved",
            "(2 points) What",
            "(3 points) What",
            3.0,
        ),
        (
            format!("{one}/answer-key"),
            "AnswerKeyReplaced",
            "(3 points) What",
            "(5 points) What",
            5.0,
        ),
    ] {
        let source = stored().await;
        let body = serde_json::json!({
            "qa_markdown": source.replace(from, to), "expected_qa_markdown": source,
        });
        let (status, saved) = call(&scratch, "PUT", &path, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        assert_eq!(keys(&saved), schema_keys(shape));
        assert_eq!(
            (&saved["refreshed"], &saved["regraded"]),
            (&2.into(), &1.into())
        );
        assert_eq!(points().await, expected);
    }

    // One question's rubric.
    let rubric = serde_json::json!([
        { "label": "Correct", "points_delta": 0 },
        { "label": "Partially Correct", "points_delta": -2 },
        { "label": "Incorrect", "points_delta": -5 },
    ]);
    let body = serde_json::json!({ "rubric": rubric, "expected_rubric": [] });
    let path = format!("{one}/questions/q1/rubric");
    let (status, saved) = call(&scratch, "PUT", &path, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["changed"], true);
    // An editor that opened the question before that is refused.
    let body = serde_json::json!({ "rubric": [], "expected_rubric": [] });
    let (status, _) = call(&scratch, "PUT", &path, Some(body)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(points().await, 5.0);

    // Questions cannot come or go under papers.
    let source = stored().await;
    let body = serde_json::json!({
        "qa_markdown": format!("{source}\n- (1 point) More?\n"), "expected_qa_markdown": source,
    });
    let (status, refused) = call(&scratch, "PUT", &one, Some(body)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let message = refused["detail"].as_str().unwrap();
    assert!(message.contains("different questions"), "{message}");
}

#[tokio::test]
async fn a_grader_may_not_change_the_key_of_an_assignment_with_papers() {
    let scratch = signed_in_scratch();
    let (course, folder) = course_in(&scratch, "CS 1", "cs1").await;
    add_staff(&folder, "ta@school.edu", "grader");
    let cookie = account(&scratch, "ta@school.edu").await;
    let made = gradercraft_core::assignments::create(
        &gradercraft_core::course::Course::open(&folder).unwrap(),
        QUIZ,
    )
    .unwrap();
    add_paper(&folder, &made.id, 1, &[]);
    let path = format!("/courses/{course}/api/assignments/{}", made.id);
    let body = serde_json::json!({
        "qa_markdown": QUIZ.replace("Quiz 1", "Quiz 2"), "expected_qa_markdown": QUIZ,
    });
    let reply = remote(&scratch, "PUT", &path, Some(&cookie), Some(body)).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
    assert_eq!(
        reply.body["detail"],
        "Only instructors can change the answer key."
    );
}

#[tokio::test]
async fn a_grader_suggests_another_student_and_an_instructor_decides() {
    let scratch = signed_in_scratch();
    let (course, folder) = course_in(&scratch, "CS 1", "cs1").await;
    add_staff(&folder, "ta@school.edu", "grader");
    add_staff(&folder, "prof@school.edu", "instructor");
    let ta = account(&scratch, "ta@school.edu").await;
    let prof = account(&scratch, "prof@school.edu").await;
    let made = gradercraft_core::assignments::create(
        &gradercraft_core::course::Course::open(&folder).unwrap(),
        QUIZ,
    )
    .unwrap();
    // Paper 1 is Ann's; paper 2 has nobody.
    add_paper(&folder, &made.id, 1, &[]);
    add_paper(&folder, &made.id, 2, &[]);
    exec_sql(
        &folder,
        "UPDATE submissions SET original='{\"student_name\": \"\"}' WHERE id=?1",
        &["2".to_string()],
    );
    let one = format!("/courses/{course}/api/assignments/{}", made.id);
    let named = |name: &str| serde_json::json!({ "student_name": name, "student_id": "" });
    let set = async |cookie: &str, paper: i64, name: &str| {
        let url = format!("{one}/submissions/{paper}/student");
        remote(&scratch, "PUT", &url, Some(cookie), Some(named(name))).await
    };
    let suggest = async |paper: i64, name: &str| {
        let url = format!("{one}/submissions/{paper}/student-suggestions");
        let mut body = named(name);
        body["reason"] = "The name is on page 2.".into();
        remote(&scratch, "POST", &url, Some(&ta), Some(body)).await
    };
    let waiting = async |cookie: &str| {
        let url = format!("{one}/student-suggestions");
        remote(&scratch, "GET", &url, Some(cookie), None).await.body
    };
    let decide = async |cookie: &str, id: &Value, what: &str| {
        let url = format!("{one}/student-suggestions/{id}/{what}");
        remote(&scratch, "POST", &url, Some(cookie), None).await
    };

    // A grader names a paper nobody has, and confirms the student of another.
    assert_eq!(set(&ta, 2, "Bo").await.status, StatusCode::OK);
    assert_eq!(set(&ta, 1, "Ann").await.status, StatusCode::OK);
    let refused = set(&ta, 1, "Cy").await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert!(refused.body["detail"].is_string());

    let made = suggest(1, "Cy").await;
    assert_eq!(made.status, StatusCode::OK, "{}", made.body);
    assert_eq!(keys(&made.body), schema_keys("StudentSuggestion"));
    assert_eq!(made.body["suggested_by"], "ta@school.edu");
    assert_eq!(made.body["current_name"], "Ann");
    assert_eq!(waiting(&ta).await, serde_json::json!([made.body]));
    assert_eq!(waiting(&prof).await, serde_json::json!([made.body]));

    let id = &made.body["id"];
    let forbidden = decide(&ta, id, "approve").await;
    assert_eq!(forbidden.status, StatusCode::FORBIDDEN);
    let unknown = decide(&prof, id, "maybe").await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    let approved = decide(&prof, id, "approve").await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.body);
    assert_eq!(approved.body["decided_by"], "prof@school.edu");
    assert_eq!(approved.body["current_name"], "Cy");
    assert_eq!(waiting(&prof).await, serde_json::json!([]));

    // An instructor and the owner still choose anyone directly.
    assert_eq!(set(&prof, 1, "Di").await.status, StatusCode::OK);
    let url = format!("{one}/submissions/1/student");
    let owner = at_computer(&scratch, "PUT", &url, Some(named("Ed"))).await;
    assert_eq!(owner.status, StatusCode::OK, "{}", owner.body);
}

#[tokio::test]
async fn a_grader_may_not_change_what_papers_are_graded_against() {
    let scratch = signed_in_scratch();
    let (course, folder) = course_in(&scratch, "CS 1", "cs1").await;
    add_staff(&folder, "ta@school.edu", "grader");
    let cookie = account(&scratch, "ta@school.edu").await;
    let opened = gradercraft_core::course::Course::open(&folder).unwrap();
    let made = gradercraft_core::assignments::create(&opened, QUIZ).unwrap();
    let one = format!("/courses/{course}/api/assignments/{}", made.id);
    let rubric = serde_json::json!({
        "rubric": [], "expected_rubric": [], "expected_answers": [],
    });
    let saved_key = serde_json::json!({
        "qa_markdown": QUIZ.replace("Quiz 1", "Quiz 2"), "expected_qa_markdown": QUIZ,
    });
    let label = serde_json::json!({ "label": "B" });
    let nothing = serde_json::json!({});
    // Every route that changes the key, with or without papers: refused alike.
    for (method, path, body) in [
        ("PUT", one.clone(), saved_key.clone()),
        ("PUT", format!("{one}/questions/q1/rubric"), rubric),
        ("POST", format!("{one}/versions"), label),
        ("PUT", format!("{one}/outline"), nothing.clone()),
        ("POST", format!("{one}/outline/recut"), nothing.clone()),
        ("POST", format!("{one}/outline/find-areas"), nothing.clone()),
        ("POST", format!("{one}/outline/area-check"), nothing.clone()),
        ("PUT", format!("{one}/template?filename=t.pdf"), nothing),
        (
            "POST",
            format!("{one}/template/generate"),
            serde_json::json!({}),
        ),
    ] {
        let reply = remote(&scratch, method, &path, Some(&cookie), Some(body)).await;
        assert_eq!(
            reply.status,
            StatusCode::FORBIDDEN,
            "{method} {path}: {}",
            reply.body
        );
        assert_eq!(
            reply.body["detail"], "Only instructors can change the answer key.",
            "{method} {path}"
        );
    }
    // Nothing changed: the key and the versions are as they were.
    let (_, source) = call(&scratch, "GET", &format!("{one}/source"), None).await;
    assert_eq!(source["qa_markdown"], QUIZ);
    let (_, outline) = call(&scratch, "GET", &format!("{one}/outline"), None).await;
    assert_eq!(outline["versions"], serde_json::json!([""]));

    // An instructor on the staff list still can.
    add_staff(&folder, "prof@school.edu", "instructor");
    let prof = account(&scratch, "prof@school.edu").await;
    let reply = remote(&scratch, "PUT", &one, Some(&prof), Some(saved_key)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let reply = remote(
        &scratch,
        "POST",
        &format!("{one}/versions"),
        Some(&prof),
        Some(serde_json::json!({ "label": "B" })),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
}

#[tokio::test]
async fn a_grader_may_not_delete_an_assignment() {
    let scratch = signed_in_scratch();
    let (course, folder) = course_in(&scratch, "CS 1", "cs1").await;
    add_staff(&folder, "ta@school.edu", "grader");
    let cookie = account(&scratch, "ta@school.edu").await;
    let made = gradercraft_core::assignments::create(
        &gradercraft_core::course::Course::open(&folder).unwrap(),
        QUIZ,
    )
    .unwrap();
    add_paper(&folder, &made.id, 1, &[]);
    let path = format!("/courses/{course}/api/assignments/{}", made.id);
    let reply = remote(&scratch, "DELETE", &path, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
    assert_eq!(
        reply.body["detail"],
        "Only instructors can delete an assignment."
    );
    // Nothing was deleted: the assignment is still listed for its owner.
    let list = format!("/courses/{course}/api/assignments");
    let (status, listed) = call(&scratch, "GET", &list, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert!(listed.to_string().contains(&made.id), "{listed}");
    // An instructor on the staff list may delete it.
    add_staff(&folder, "prof@school.edu", "instructor");
    let prof = account(&scratch, "prof@school.edu").await;
    let reply = remote(&scratch, "DELETE", &path, Some(&prof), None).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

#[tokio::test]
async fn a_grader_may_not_create_an_assignment() {
    let scratch = signed_in_scratch();
    let (course, folder) = course_in(&scratch, "CS 1", "cs1").await;
    add_staff(&folder, "ta@school.edu", "grader");
    let cookie = account(&scratch, "ta@school.edu").await;
    let made = gradercraft_core::assignments::create(
        &gradercraft_core::course::Course::open(&folder).unwrap(),
        QUIZ,
    )
    .unwrap();
    let base = format!("/courses/{course}/api");
    let list = format!("{base}/assignments");
    let (_, before) = call(&scratch, "GET", &list, None).await;
    // Every way of making an assignment, and the drafts only used to write one.
    let attempts = [
        (
            list.clone(),
            serde_json::json!({ "qa_markdown": QUIZ }),
            "assignments",
        ),
        (
            format!("{list}/{}/duplicate", made.id),
            serde_json::json!({ "title": "Copy" }),
            "assignments",
        ),
        (
            format!("{list}/from-template?title=T&filename=t.pdf"),
            serde_json::json!(null),
            "assignments",
        ),
        (
            format!("{list}/from-folder-key"),
            serde_json::json!({ "path": "/tmp", "name": "key.md" }),
            "assignments",
        ),
        (
            format!("{base}/drafts/preview"),
            serde_json::json!({ "qa_markdown": QUIZ }),
            "answer key",
        ),
        (
            format!("{base}/drafts/edit"),
            serde_json::json!({ "qa_markdown": QUIZ, "edits": [] }),
            "answer key",
        ),
        (
            format!("{base}/drafts/balance-points"),
            serde_json::json!({}),
            "answer key",
        ),
        (
            format!("{base}/drafts/layout"),
            serde_json::json!({ "qa_markdown": QUIZ }),
            "answer key",
        ),
        (
            format!("{base}/drafts/pdf"),
            serde_json::json!({ "qa_markdown": QUIZ }),
            "answer key",
        ),
    ];
    for (path, body, what) in attempts {
        let body = (!body.is_null()).then_some(body);
        let reply = remote(&scratch, "POST", &path, Some(&cookie), body).await;
        assert_eq!(
            reply.status,
            StatusCode::FORBIDDEN,
            "{path}: {}",
            reply.body
        );
        let expected = if what == "assignments" {
            "Only instructors can create assignments."
        } else {
            "Only instructors can change the answer key."
        };
        assert_eq!(reply.body["detail"], expected, "{path}");
    }
    // Nothing was made: the list is what it was.
    let (_, after) = call(&scratch, "GET", &list, None).await;
    assert_eq!(before, after);
    // An instructor on the staff list still may.
    add_staff(&folder, "prof@school.edu", "instructor");
    let prof = account(&scratch, "prof@school.edu").await;
    let body = serde_json::json!({ "qa_markdown": QUIZ });
    let reply = remote(&scratch, "POST", &list, Some(&prof), Some(body)).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    let copy = format!("{list}/{}/duplicate", made.id);
    let body = serde_json::json!({ "title": "Copy" });
    let reply = remote(&scratch, "POST", &copy, Some(&prof), Some(body)).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    let body = serde_json::json!({ "qa_markdown": QUIZ });
    let drafts = format!("{base}/drafts/preview");
    let reply = remote(&scratch, "POST", &drafts, Some(&prof), Some(body)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

#[tokio::test]
async fn a_grader_may_not_remove_a_version() {
    let scratch = signed_in_scratch();
    let (course, folder) = course_in(&scratch, "CS 1", "cs1").await;
    add_staff(&folder, "ta@school.edu", "grader");
    let cookie = account(&scratch, "ta@school.edu").await;
    let opened = gradercraft_core::course::Course::open(&folder).unwrap();
    let made = gradercraft_core::assignments::create(&opened, QUIZ).unwrap();
    gradercraft_core::answer_key::create_version(&opened, &made.id, "B", Some("A")).unwrap();
    let one = format!("/courses/{course}/api/assignments/{}", made.id);
    let path = format!("{one}/versions/B");
    let reply = remote(&scratch, "DELETE", &path, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
    assert_eq!(
        reply.body["detail"],
        "Only instructors can remove a version."
    );
    // Nothing was removed: both versions are still there for the owner.
    let (status, outline) = call(&scratch, "GET", &format!("{one}/outline"), None).await;
    assert_eq!(status, StatusCode::OK, "{outline}");
    assert_eq!(outline["versions"], serde_json::json!(["A", "B"]));
    // An instructor on the staff list may remove it.
    add_staff(&folder, "prof@school.edu", "instructor");
    let prof = account(&scratch, "prof@school.edu").await;
    let reply = remote(&scratch, "DELETE", &path, Some(&prof), None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["versions"], serde_json::json!(["A"]));
}

#[tokio::test]
async fn a_grader_may_not_delete_a_scan() {
    let scratch = signed_in_scratch();
    let (course, folder) = course_in(&scratch, "CS 1", "cs1").await;
    add_staff(&folder, "ta@school.edu", "grader");
    let cookie = account(&scratch, "ta@school.edu").await;
    let made = gradercraft_core::assignments::create(
        &gradercraft_core::course::Course::open(&folder).unwrap(),
        PRINT_KEY,
    )
    .unwrap();
    let one = format!("/courses/{course}/api/assignments/{}", made.id);
    // Without pages per student the scan waits, so it can be deleted at once.
    without_outline(&folder, &one);
    let (status, batch) = upload_scan(&scratch, &one, "filename=s.pdf", scan_pdf(2)).await;
    assert_eq!(status, StatusCode::OK, "{batch}");
    let url = format!(
        "{one}/scans/{}?expected_revision={}",
        batch["id"].as_str().unwrap(),
        batch["revision"]
    );
    let reply = remote(&scratch, "DELETE", &url, Some(&cookie), None).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
    assert_eq!(reply.body["detail"], "Only instructors can delete a scan.");
    // Nothing was deleted: the scan is still listed.
    let (status, list) = call(&scratch, "GET", &format!("{one}/scans"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["batches"].as_array().unwrap().len(), 1);
    // An instructor on the staff list may delete it.
    add_staff(&folder, "prof@school.edu", "instructor");
    let prof = account(&scratch, "prof@school.edu").await;
    let reply = remote(&scratch, "DELETE", &url, Some(&prof), None).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

// GET and PATCH /api/assignments/{id}/scan-setup.

#[tokio::test]
async fn how_scans_split_is_read_and_changed_a_field_at_a_time() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    without_outline(&folder, &one);
    let path = format!("{one}/scan-setup");

    let (status, setup) = call(&scratch, "GET", &path, None).await;
    assert_eq!(status, StatusCode::OK, "{setup}");
    assert_eq!(keys(&setup), schema_keys("ScanSetup"));
    assert_eq!(keys(&setup["versions"][0]), schema_keys("VersionPages"));
    assert_eq!(setup["split_automatically"], true);
    assert_eq!(setup["course_check_splits"], "always");
    assert_eq!(setup["check_splits"], Value::Null);
    assert_eq!(setup["pages"], Value::Null);
    assert_eq!(
        setup["reason"],
        "Add a template so GraderCraft knows the pages per student."
    );

    // Making the template tells GraderCraft its pages exactly.
    let (status, made) = call(&scratch, "POST", &format!("{one}/template/generate"), None).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    let (_, setup) = call(&scratch, "GET", &path, None).await;
    assert_eq!(setup["versions"][0]["generated"], true, "{setup}");
    assert_eq!(setup["pages"], 1);
    assert_eq!(setup["reason"], "");

    let (status, setup) = call(
        &scratch,
        "PATCH",
        &path,
        Some(serde_json::json!({
            "split_automatically": false,
            "check_splits": "skip_when_clean",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{setup}");
    assert_eq!(keys(&setup), schema_keys("ScanSetup"));
    assert_eq!(setup["split_automatically"], false);
    assert_eq!(setup["check_splits"], "skip_when_clean");
    assert_eq!(
        setup["reason"],
        "Splitting on its own is turned off for this assignment."
    );

    // A field left out stays; null follows the course again.
    let (status, setup) = call(
        &scratch,
        "PATCH",
        &path,
        Some(serde_json::json!({ "check_splits": null })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{setup}");
    assert_eq!(setup["check_splits"], Value::Null);
    assert_eq!(setup["split_automatically"], false);
    let (_, again) = call(&scratch, "GET", &path, None).await;
    assert_eq!(again, setup);
}

#[tokio::test]
async fn a_bad_scan_setup_change_says_what_is_wrong() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, QUIZ).await;
    without_outline(&folder, &one);
    let path = format!("{one}/scan-setup");
    for (body, message) in [
        (
            serde_json::json!({ "split_automatically": null }),
            "Choose whether new scans split on their own.",
        ),
        (
            serde_json::json!({ "pages_per_student": null }),
            "Give the pages per student for each version.",
        ),
        (
            serde_json::json!({ "pages_per_student": { "Z": 2 } }),
            "This assignment has no version 'Z'.",
        ),
        (
            serde_json::json!({ "pages_per_student": { "": 0 } }),
            "Enter 1 to 100 pages per student.",
        ),
        (
            serde_json::json!({ "pages_per_student": { "": 101 } }),
            "Enter 1 to 100 pages per student.",
        ),
    ] {
        let (status, error) = call(&scratch, "PATCH", &path, Some(body.clone())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(error["detail"], message, "{body}");
    }
    // Clearing a number nobody set is fine.
    let (status, setup) = call(
        &scratch,
        "PATCH",
        &path,
        Some(serde_json::json!({ "pages_per_student": { "": null } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{setup}");

    // Shapes the request model refuses.
    for (body, kind, place) in [
        (
            serde_json::json!({ "split_automatically": "maybe" }),
            "bool_type",
            "split_automatically",
        ),
        (
            serde_json::json!({ "check_splits": "never" }),
            "literal_error",
            "check_splits",
        ),
        (
            serde_json::json!({ "pages_per_student": { "": "two" } }),
            "int_type",
            "pages_per_student",
        ),
        (
            serde_json::json!({ "pages_per_student": 3 }),
            "dict_type",
            "pages_per_student",
        ),
    ] {
        let (status, error) = call(&scratch, "PATCH", &path, Some(body.clone())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(error["detail"][0]["type"], kind, "{body}");
        assert_eq!(error["detail"][0]["loc"][1], place, "{body}");
    }
    let (status, error) = call(&scratch, "PATCH", &path, Some(serde_json::json!([1]))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["detail"][0]["type"], "model_attributes_type");
    let (status, error) =
        call_raw(&scratch, "PATCH", &path, "application/json", b"{".to_vec()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["detail"][0]["type"], "json_invalid");

    // An unknown assignment is not found, for reading and changing.
    let other = path.replace(one.rsplit('/').next().unwrap(), "nope");
    for method in ["GET", "PATCH"] {
        let body = (method == "PATCH").then(|| serde_json::json!({}));
        let (status, error) = call(&scratch, method, &other, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method}");
        assert_eq!(error["detail"], "Assignment not found.");
    }
}

#[tokio::test]
async fn a_grader_may_read_but_not_change_how_scans_split() {
    let scratch = signed_in_scratch();
    let (course, folder) = course_in(&scratch, "CS 1", "cs1").await;
    add_staff(&folder, "ta@school.edu", "grader");
    let cookie = account(&scratch, "ta@school.edu").await;
    let reply = remote(
        &scratch,
        "PATCH",
        &format!("/courses/{course}/api/assignments/any/scan-setup"),
        Some(&cookie),
        Some(serde_json::json!({})),
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(
        reply.body["detail"],
        "Only instructors can change how this assignment's scans split."
    );
}

// ---- Where each question sits on its template -----------------

/// Run `sql` against the course folder's database (a scratch course).
fn exec_sql(folder: &std::path::Path, sql: &str, params: &[String]) {
    let course = gradercraft_core::course::Course::open(folder).unwrap();
    course
        .write(|db| {
            match params {
                [a] => db.execute(sql, [a])?,
                [a, b, c] => db.execute(sql, [a, b, c])?,
                _ => panic!("one or three parameters"),
            };
            Ok(())
        })
        .unwrap();
}

/// The outline `before` as the browser sends it back to save.
/// Ask `path` again until `ready`: for work done in the background.
async fn until(scratch: &Scratch, path: &str, ready: impl Fn(&Value) -> bool) -> Value {
    let started = std::time::Instant::now();
    loop {
        let (status, found) = call(scratch, "GET", path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        if ready(&found) {
            return found;
        }
        assert!(started.elapsed().as_secs() < 120, "still waiting: {found}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

fn outline_body(before: &Value, change: impl FnOnce(&mut Value)) -> Value {
    let mut outline = before["outline"].clone();
    change(&mut outline);
    serde_json::json!({ "version": "", "revision": before["revision"], "outline": outline })
}

#[tokio::test]
async fn an_outline_is_read_saved_and_refused_when_stale_or_wrong() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, PRINT_KEY).await;
    without_outline(&folder, &one);
    let outline = format!("{one}/outline");

    // Without a template there is nothing to draw on.
    let (status, before) = call(&scratch, "GET", &outline, None).await;
    assert_eq!(status, StatusCode::OK, "{before}");
    assert_eq!(keys(&before), schema_keys("AssignmentOutline"));
    assert_eq!(before["template"], Value::Null);
    assert_eq!(before["can_find_areas"], false);
    let (status, refused) = call(
        &scratch,
        "PUT",
        &outline,
        Some(outline_body(&before, |_| {})),
    )
    .await;
    assert_eq!(
        (status, refused["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("Upload a template before drawing the outline.")
        )
    );

    let (status, printed) = call(&scratch, "POST", &format!("{one}/template/generate"), None).await;
    assert_eq!(status, StatusCode::OK, "{printed}");
    assert_eq!(printed["can_find_areas"], true);
    let (_, before) = call(&scratch, "GET", &outline, None).await;
    assert_eq!(keys(&before["outline"]), schema_keys("Outline"));

    // Retitle and re-point the first question, and move its box.
    let (status, saved) = call(
        &scratch,
        "PUT",
        &outline,
        Some(outline_body(&before, |o| {
            o["questions"][0]["title"] = "What is 2 + 2?".into();
            o["questions"][0]["points"] = 3.into();
            o["questions"][0]["boxes"][0]["bbox"][1] = 0.3.into();
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(keys(&saved), schema_keys("AssignmentOutline"));
    assert_ne!(saved["revision"], before["revision"]);
    let first = &saved["outline"]["questions"][0];
    assert_eq!(first["title"], "What is 2 + 2?");
    assert_eq!(first["points"], 3);
    assert_eq!(first["boxes"][0]["bbox"][1], 0.3);
    assert_eq!(
        saved["outline"]["questions"][1]["parts"][1]["boxes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // The answer key says so too, and still has its answer.
    let (_, qa) = call(&scratch, "GET", &format!("{one}/qa"), None).await;
    assert_eq!(qa["document"]["questions"][0]["prompt"], "What is 2 + 2?");
    assert_eq!(qa["document"]["questions"][0]["answers"][0], "2");

    // The old revision is stale now.
    let (status, stale) = call(
        &scratch,
        "PUT",
        &outline,
        Some(outline_body(&before, |_| {})),
    )
    .await;
    assert_eq!(
        (status, stale["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("This outline changed. Reload it before saving.")
        )
    );

    // Boxes that cannot be cut out, points that are not halves, a version
    // that is not there, and a body that is not an outline.
    let current = saved;
    for (change, message) in [
        (
            Box::new(|o: &mut Value| o["questions"][0]["boxes"][0]["page"] = 4.into())
                as Box<dyn FnOnce(&mut Value)>,
            "Question 1 is on page 4, but the template has 1.",
        ),
        (
            Box::new(|o: &mut Value| o["questions"][0]["boxes"][0]["bbox"][2] = 0.0.into()),
            "Question 1 has a box too small to cut out.",
        ),
        (
            Box::new(|o: &mut Value| o["name_box"]["bbox"][0] = 0.9.into()),
            "The name box has a box outside its page.",
        ),
        (
            Box::new(|o: &mut Value| {
                let boxes = o["questions"][1]["parts"][0]["boxes"].clone();
                o["questions"][1]["boxes"] = boxes;
            }),
            "Question 2 has subquestions, so draw its boxes on the subquestions.",
        ),
        (
            Box::new(|o: &mut Value| o["questions"][0]["points"] = (-1).into()),
            "Points cannot be negative.",
        ),
    ] {
        let (status, refused) = call(
            &scratch,
            "PUT",
            &outline,
            Some(outline_body(&current, change)),
        )
        .await;
        assert_eq!(
            (status, refused["detail"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some(message))
        );
    }
    let mut wrong_version = outline_body(&current, |_| {});
    wrong_version["version"] = "Z".into();
    let (status, refused) = call(&scratch, "PUT", &outline, Some(wrong_version)).await;
    assert_eq!(
        (status, refused["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("Choose an available assignment version.")
        )
    );
    let (status, refused) = call(
        &scratch,
        "PUT",
        &outline,
        Some(serde_json::json!({ "outline": {} })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    let (status, gone) = call(
        &scratch,
        "GET",
        &outline.replace(outline.rsplit('/').nth(1).unwrap(), "nope"),
        None,
    )
    .await;
    assert_eq!(
        (status, gone["detail"].as_str()),
        (StatusCode::NOT_FOUND, Some("Assignment not found."))
    );
}

/// Each graded question's boxes on the outline page, by question id.
async fn boxes_of(scratch: &Scratch, one: &str) -> std::collections::BTreeMap<String, Value> {
    let (status, view) = call(scratch, "GET", &format!("{one}/outline"), None).await;
    assert_eq!(status, StatusCode::OK, "{view}");
    let mut found = std::collections::BTreeMap::new();
    for question in view["outline"]["questions"].as_array().unwrap() {
        let parts = question["parts"].as_array().unwrap();
        let leaves = if parts.is_empty() {
            std::slice::from_ref(question)
        } else {
            parts
        };
        for leaf in leaves {
            found.insert(leaf["id"].as_str().unwrap().into(), leaf["boxes"].clone());
        }
    }
    found
}

#[tokio::test]
async fn answer_boxes_move_with_the_questions_the_editor_changes() {
    const KEY: &str = "---\ntitle: Quiz\n---\n\n- (2 points) Alpha\n- (2 points) Bravo\n  - (1 points) Bravo one\n  - (1 points) Bravo two\n- (2 points) Charlie\n";
    let scratch = Scratch::new(None);
    let (base, one, _) = assignment_with(&scratch, KEY).await;
    // On the teacher's own PDF: GraderCraft's own is printed again instead.
    // This one is the same file, so its boxes fit and stay.
    let template = format!("{one}/template");
    let (_, _, pdf) = raw(&scratch, "GET", &template, vec![]).await;
    let mine = format!("{template}?filename=mine.pdf");
    let (status, _, _) = raw(&scratch, "PUT", &mine, pdf).await;
    assert_eq!(status, StatusCode::OK);
    let before = boxes_of(&scratch, &one).await;
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        ["q1", "q2a", "q2b", "q3"]
    );
    assert!(before.values().all(|b| !b.as_array().unwrap().is_empty()));
    let save = |source: String, edits: Value| {
        let body = serde_json::json!({
            "qa_markdown": source, "expected_qa_markdown": KEY, "question_edits": edits,
        });
        call(&scratch, "PUT", &one, Some(body))
    };

    // The Markdown view sends no edits: a swap or a new question is refused.
    let swapped = KEY
        .replace("Alpha", "@@")
        .replace("Charlie", "Alpha")
        .replace("@@", "Charlie");
    let (status, refused) = save(swapped.clone(), Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let message = refused["detail"].as_str().unwrap();
    assert!(
        message.starts_with("Question 1, Question 3 moved"),
        "{message}"
    );
    let (status, _) = save(format!("{KEY}- (1 points) Delta\n"), Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // So is the whole-key route.
    let (status, _) = call(
        &scratch,
        "PUT",
        &format!("{one}/answer-key"),
        Some(serde_json::json!({ "qa_markdown": swapped, "expected_qa_markdown": KEY })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Edits that do not make the key being saved are refused, and so are
    // edits that cannot be read.
    let edits = serde_json::json!({ "edits": [
        { "source_line": 5, "prompt": "Alpha", "points": 2, "answers": [], "rubric": [], "remove": true },
        { "source_line": -1, "prompt": "Delta", "points": 3, "answers": [], "rubric": [] },
    ]});
    let (status, _) = save(format!("{KEY}- (1 points) Echo\n"), edits.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = save(KEY.into(), serde_json::json!({ "edits": 3 })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(boxes_of(&scratch, &one).await, before);

    // Remove Alpha and add Delta, as the question editor does.
    let mut draft = edits.clone();
    draft["qa_markdown"] = KEY.into();
    let (status, made) = call(
        &scratch,
        "POST",
        &format!("{base}/drafts/edit"),
        Some(draft),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{made}");
    let source = made["qa_markdown"].as_str().unwrap().to_string();
    let (status, saved) = save(source, edits).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let after = boxes_of(&scratch, &one).await;
    assert_eq!(after["q1a"], before["q2a"]);
    assert_eq!(after["q1b"], before["q2b"]);
    assert_eq!(after["q2"], before["q3"]);
    assert_eq!(after["q3"], serde_json::json!([]));
    assert_eq!(after.len(), 4);
}

#[tokio::test]
async fn answer_areas_are_found_and_checked() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, PRINT_KEY).await;
    without_outline(&folder, &one);
    let assignment_id = one.rsplit('/').next().unwrap().to_string();
    let outline = format!("{one}/outline");
    let check = format!("{outline}/area-check");
    let decide = |decision: &str| serde_json::json!({ "version": "", "decision": decision });

    // No template: nothing to find; and nothing is waiting to be checked.
    let (status, refused) = call(&scratch, "POST", &format!("{outline}/find-areas"), None).await;
    assert_eq!(
        (status, refused["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("Upload a template before finding the answer areas.")
        )
    );
    let (status, refused) = call(&scratch, "POST", &check, Some(decide("confirm"))).await;
    assert_eq!(
        (status, refused["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("There are no found answer areas waiting to be checked for this version.")
        )
    );

    let (status, _) = call(&scratch, "POST", &format!("{one}/template/generate"), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, finding) = call(&scratch, "POST", &format!("{outline}/find-areas"), None).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{finding}");
    assert_eq!(keys(&finding), schema_keys("AssignmentOutline"));
    assert_eq!(finding["area_check"]["status"], "finding");
    let done = until(&scratch, &outline, |outline| {
        outline["area_check"]["status"] != "finding"
    })
    .await;
    assert_eq!(done["area_check"]["status"], "unchecked", "{done}");
    assert_eq!(done["area_check"]["reasons"], serde_json::json!([]));

    let found = |status: &'static str, reasons: &'static str| {
        let sql: &'static str = "INSERT INTO area_checks VALUES (?1, '', ?2, ?3, NULL)
             ON CONFLICT (assignment_id, version) DO UPDATE SET
             status=excluded.status, reasons=excluded.reasons";
        exec_sql(
            &folder,
            sql,
            &[assignment_id.clone(), status.into(), reasons.into()],
        );
    };
    // Areas still being found hold the outline.
    found("finding", "[]");
    let (_, listed) = call(&scratch, "GET", &outline, None).await;
    assert_eq!(listed["area_check"]["status"], "finding");
    assert_eq!(listed["unchecked_versions"], serde_json::json!([""]));
    let (status, refused) = call(
        &scratch,
        "PUT",
        &outline,
        Some(outline_body(&listed, |_| {})),
    )
    .await;
    assert_eq!(
        (status, refused["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some(
                "GraderCraft is finding the answer areas. Wait for it to finish, then change them."
            )
        )
    );
    let (status, _) = call(&scratch, "POST", &check, Some(decide("confirm"))).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Areas GraderCraft flagged cannot be skipped, only confirmed.
    found("unchecked", "[\"Check Question 1.\"]");
    let (status, refused) = call(&scratch, "POST", &check, Some(decide("skip"))).await;
    assert_eq!(
        (status, refused["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some(
                "Check these answer areas before going on: GraderCraft flagged something to look at."
            )
        )
    );
    let (status, checked) = call(&scratch, "POST", &check, Some(decide("confirm"))).await;
    assert_eq!(status, StatusCode::OK, "{checked}");
    assert_eq!(keys(&checked), schema_keys("AssignmentOutline"));
    assert_eq!(keys(&checked["area_check"]), schema_keys("AreaCheck"));
    assert_eq!(checked["area_check"]["status"], "checked");
    assert_eq!(
        checked["area_check"]["reasons"],
        serde_json::json!(["Check Question 1."])
    );
    assert_eq!(checked["unchecked_versions"], serde_json::json!([]));
    let (status, _) = call(&scratch, "POST", &check, Some(decide("confirm"))).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // A clean find may be skipped.
    found("unchecked", "[]");
    let (status, skipped) = call(&scratch, "POST", &check, Some(decide("skip"))).await;
    assert_eq!(status, StatusCode::OK, "{skipped}");
    assert_eq!(skipped["area_check"]["status"], "skipped");

    let (status, refused) = call(&scratch, "POST", &check, Some(decide("maybe"))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    let (status, _) = call(
        &scratch,
        "POST",
        &check,
        Some(serde_json::json!({ "decision": "skip" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn papers_fix_the_questions_and_a_moved_box_cuts_them_again() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, PRINT_KEY).await;
    let assignment_id = one.rsplit('/').next().unwrap().to_string();
    let outline = format!("{one}/outline");
    let overlay = format!("{outline}/overlay");
    let (status, _) = call(&scratch, "POST", &format!("{one}/template/generate"), None).await;
    assert_eq!(status, StatusCode::OK);

    // Nothing to cut again; no papers to show writing of.
    let (status, same) = call(&scratch, "POST", &format!("{outline}/recut"), None).await;
    assert_eq!(status, StatusCode::OK, "{same}");
    assert_eq!(keys(&same), schema_keys("AssignmentOutline"));
    assert_eq!(
        (same["recut"].clone(), same["writing"].clone()),
        (Value::Null, Value::Null)
    );
    let (status, _) = call(
        &scratch,
        "POST",
        &format!("{outline}/recut?version=Z"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, none) = call(&scratch, "GET", &format!("{overlay}?page=1"), None).await;
    assert_eq!(
        (status, none["detail"].as_str()),
        (
            StatusCode::NOT_FOUND,
            Some("No submissions use this version yet.")
        )
    );
    let (status, none) = call(&scratch, "GET", &format!("{overlay}?page=2"), None).await;
    assert_eq!(
        (status, none["detail"].as_str()),
        (
            StatusCode::NOT_FOUND,
            Some("This template has no such page.")
        )
    );
    for (query, kind) in [
        ("", "missing"),
        ("?page=0", "greater_than_equal"),
        ("?page=x", "int_parsing"),
    ] {
        let (status, refused) = call(&scratch, "GET", &format!("{overlay}{query}"), None).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["detail"][0]["type"], kind);
        assert_eq!(
            refused["detail"][0]["loc"],
            serde_json::json!(["query", "page"])
        );
    }

    // A scanned paper: questions are fixed, boxes can move.
    add_paper(&folder, &assignment_id, 1, &[("q1", 2.0)]);
    exec_sql(
        &folder,
        "UPDATE submissions SET original = json_set(original, '$.source_pdf', 'assets/x.pdf')
         WHERE assignment_id=?1",
        std::slice::from_ref(&assignment_id),
    );
    let (_, locked) = call(&scratch, "GET", &outline, None).await;
    assert_eq!(locked["lock"]["scope"], "questions");
    assert_eq!(
        keys(&locked["submissions"]),
        schema_keys("VersionSubmissions")
    );
    assert_eq!(locked["submissions"]["count"], 1);
    assert_eq!(
        locked["submissions"]["graded"],
        serde_json::json!({ "q1": 1 })
    );
    assert_eq!(keys(&locked["writing"]), schema_keys("WritingOverlay"));
    assert_eq!(locked["writing"]["submissions"], 1);
    assert_eq!(locked["can_find_areas"], false);

    let (status, refused) = call(
        &scratch,
        "PUT",
        &outline,
        Some(outline_body(&locked, |o| {
            o["questions"][0]["title"] = "Retitled".into();
        })),
    )
    .await;
    assert_eq!(
        (status, refused["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some(
                "This assignment has submissions, so you can move its boxes but not change its questions."
            )
        )
    );
    // Saving the boxes as they are changes nothing.
    let (status, same) = call(
        &scratch,
        "PUT",
        &outline,
        Some(outline_body(&locked, |_| {})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{same}");
    assert_eq!(same["revision"], locked["revision"]);
    // The paper's PDF is not there: nothing to draw.
    let (status, refused) = call(&scratch, "GET", &format!("{overlay}?page=1"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");

    // A moved box saves at once, and the paper is cut again in the
    // background; here that fails, and says so.
    let (status, moved) = call(
        &scratch,
        "PUT",
        &outline,
        Some(outline_body(&locked, |o| {
            o["questions"][0]["boxes"][0]["bbox"][1] = 0.4.into();
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_ne!(moved["revision"], locked["revision"]);
    let cut = |o: &Value| {
        o["recut"]["remaining"] == 0
            && o["recut"]["failures"]
                .as_array()
                .is_some_and(|failures| !failures.is_empty())
    };
    let failed = until(&scratch, &outline, cut).await;
    assert_eq!(keys(&failed["recut"]), schema_keys("RecutStatus"));
    assert_eq!(failed["recut"]["failures"][0]["student_name"], "Ann");
    assert_eq!(
        failed["recut"]["failures"][0]["error"],
        "This submission has no scanned PDF."
    );
    assert_eq!(
        keys(&failed["recut"]["failures"][0]),
        schema_keys("RecutFailure")
    );
    let (status, retried) = call(&scratch, "POST", &format!("{outline}/recut"), None).await;
    assert_eq!(status, StatusCode::OK, "{retried}");
    assert_eq!(retried["recut"]["remaining"], 1);
    until(&scratch, &outline, cut).await;

    // Pending crops hold the whole outline.
    exec_sql(
        &folder,
        "UPDATE recuts SET status='pending', error=NULL WHERE assignment_id=?1",
        std::slice::from_ref(&assignment_id),
    );
    let (_, waiting) = call(&scratch, "GET", &outline, None).await;
    assert_eq!(waiting["lock"]["scope"], "outline");
    assert_eq!(waiting["recut"]["remaining"], 1);
    let (status, refused) = call(
        &scratch,
        "PUT",
        &outline,
        Some(outline_body(&waiting, |_| {})),
    )
    .await;
    assert_eq!(
        (status, refused["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("Wait for answers to be cropped from the new boxes before changing the outline.")
        )
    );
    let (status, refused) = call(&scratch, "POST", &format!("{outline}/find-areas"), None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
}

// Create assignment → From a folder, and Browse….

/// A folder with a roster, and a file beside it that is not in it.
fn assignment_folder(scratch: &Scratch) -> String {
    let folder = scratch.dir.path().join("Quiz 3");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(
        folder.join("roster.csv"),
        "Name,Student ID\nAda Lovelace,1\n",
    )
    .unwrap();
    std::fs::write(scratch.dir.path().join("secret.txt"), "outside").unwrap();
    folder.to_string_lossy().into_owned()
}

#[tokio::test]
async fn the_person_at_this_computer_can_look_in_a_folder_and_read_its_files() {
    // Sign-in on, as in a new server home: the owner never signs in.
    let scratch = signed_in_scratch();
    let path = assignment_folder(&scratch);
    let found = at_computer(
        &scratch,
        "POST",
        "/api/folder-intake/scan",
        Some(serde_json::json!({ "path": path })),
    )
    .await;
    assert_eq!(found.status, StatusCode::OK, "{}", found.body);
    assert_eq!(found.body["name"], "Quiz 3");
    assert_eq!(found.body["truncated"], false);
    assert_eq!(
        found.body["files"],
        serde_json::json!([{
            "name": "roster.csv", "size": 31, "kind": "roster", "detail": "1 student", "pages": null,
        }])
    );
    let (status, bytes) = send_json(
        scratch.app("127.0.0.1:50000"),
        "POST",
        "/api/folder-intake/file",
        "127.0.0.1:8100",
        Some(serde_json::json!({ "path": path, "name": "roster.csv" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(bytes.starts_with(b"Name,"));
}

#[tokio::test]
async fn an_answer_key_in_a_folder_becomes_an_assignment_with_its_pictures() {
    let scratch = Scratch::new(None);
    let (id, _) = new_course(&scratch).await;
    let folder = scratch.dir.path().join("Quiz 3");
    std::fs::create_dir_all(folder.join("assets")).unwrap();
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/Answer Key/assets/blank-axes.png"),
        folder.join("assets/graph.png"),
    )
    .unwrap();
    std::fs::write(
        folder.join("qa.md"),
        "---\ntitle: Quiz 3\n---\n\n- (2 points) Q\n  - **Image**\n    - ![G](assets/graph.png)\n  - **Answer**\n    - 2\n",
    )
    .unwrap();
    let uri = format!("/courses/{id}/api/assignments/from-folder-key");
    let body = serde_json::json!({ "path": folder.to_string_lossy(), "name": "qa.md" });
    let made = at_computer(&scratch, "POST", &uri, Some(body.clone())).await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.body);
    assert_eq!(made.body["title"], "Quiz 3");
    assert_eq!(made.body["picture_problems"], serde_json::json!([]));
    // The PDF is refused when a picture is not in the course.
    let (status, pdf) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        &format!(
            "/courses/{id}/api/assignments/{}/pdf",
            made.body["id"].as_str().unwrap()
        ),
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&pdf));

    // From another computer, a path on this one is refused.
    let refused = request(
        scratch.app("192.168.1.20:50000"),
        "POST",
        &uri,
        &[("host", "127.0.0.1:8100")],
        Some(body),
    )
    .await;
    assert_ne!(refused.status, StatusCode::CREATED);
}

#[tokio::test]
async fn a_folder_request_that_makes_no_sense_is_refused() {
    let scratch = Scratch::new(None);
    let path = assignment_folder(&scratch);
    for (route, body, status) in [
        ("scan", serde_json::json!({ "path": "Quiz 3" }), 422),
        ("scan", serde_json::json!({ "path": "" }), 422),
        ("scan", serde_json::json!({}), 422),
        (
            "file",
            serde_json::json!({ "path": path, "name": "../secret.txt" }),
            404,
        ),
        (
            "browse",
            serde_json::json!({ "path": "", "purpose": "x" }),
            422,
        ),
    ] {
        let reply = at_computer(
            &scratch,
            "POST",
            &format!("/api/folder-intake/{route}"),
            Some(body.clone()),
        )
        .await;
        assert_eq!(reply.status.as_u16(), status, "{route} {body}");
        assert!(!reply.body["detail"].is_null());
    }
}

#[tokio::test]
async fn browse_gives_the_folder_chosen_in_the_window() {
    let scratch = Scratch::new(None);
    scratch
        .state
        .inner
        .folder_window
        .set(|start, prompt| match start {
            Some(start) => {
                assert_eq!(prompt, "Choose the folder for this course");
                Ok(Some(start.join("chosen")))
            }
            None if prompt.contains("new courses") => Err("No window here.".into()),
            None => Ok(None),
        });
    let browse = |body| at_computer(&scratch, "POST", "/api/folder-intake/browse", body);
    let start = scratch.dir.path().to_string_lossy().into_owned();
    let chosen = browse(Some(
        serde_json::json!({ "path": start, "purpose": "course" }),
    ))
    .await;
    assert_eq!(chosen.status, StatusCode::OK);
    assert_eq!(
        chosen.body["path"],
        scratch.dir.path().join("chosen").to_str().unwrap()
    );
    // Closed without choosing.
    for body in [None, Some(serde_json::json!({ "path": "" }))] {
        let closed = browse(body).await;
        assert_eq!(closed.status, StatusCode::OK);
        assert_eq!(closed.body, serde_json::json!({ "path": null }));
    }
    let failed = browse(Some(
        serde_json::json!({ "path": "", "purpose": "courses" }),
    ))
    .await;
    assert_eq!(failed.status, StatusCode::CONFLICT);
    assert_eq!(failed.body["detail"], "No window here.");
}

#[tokio::test]
async fn only_the_person_at_this_computer_can_open_folders() {
    let scratch = signed_in_scratch();
    scratch
        .state
        .inner
        .folder_window
        .set(|_, _| panic!("no window may open for anyone else"));
    let path = assignment_folder(&scratch);
    let body = serde_json::json!({ "path": path, "name": "roster.csv" });
    let invited = at_computer(
        &scratch,
        "POST",
        "/api/invites",
        Some(serde_json::json!({ "email": "boss@school.edu" })),
    )
    .await;
    let link = invited.body["path"]
        .as_str()
        .or(invited.body["link"].as_str())
        .unwrap_or_else(|| panic!("{}", invited.body));
    let token = link.split('#').nth(1).unwrap();
    let admin = remote(
        &scratch,
        "POST",
        "/auth/invite",
        None,
        Some(serde_json::json!({ "token": token, "password": GOOD_PASSWORD })),
    )
    .await
    .cookie();
    for route in ["browse", "scan", "file"] {
        let uri = format!("/api/folder-intake/{route}");
        let nobody = remote(&scratch, "POST", &uri, None, Some(body.clone())).await;
        assert_eq!(nobody.status, StatusCode::UNAUTHORIZED, "{route}");
        // Even a signed-in admin: it is not their disk.
        let boss = remote(&scratch, "POST", &uri, Some(&admin), Some(body.clone())).await;
        assert_eq!(boss.status, StatusCode::FORBIDDEN, "{route}");
        let other_site = request(
            scratch.app("127.0.0.1:50000"),
            "POST",
            &uri,
            &[
                ("host", "127.0.0.1:8100"),
                ("sec-fetch-site", "cross-site"),
                ("origin", "https://evil.example"),
            ],
            Some(body.clone()),
        )
        .await;
        assert_eq!(other_site.status, StatusCode::FORBIDDEN, "{route}");
    }
}

// Keeping an assignment as a folder.

/// A key with a picture in the course, which an upload of `graph.png` gives.
async fn key_with_picture(scratch: &Scratch, course: &str) -> String {
    let png = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/Answer Key/assets/blank-axes.png"),
    )
    .unwrap();
    let sent = Request::builder()
        .method("POST")
        .uri(format!(
            "/courses/{course}/api/question-images?filename=graph.png"
        ))
        .header("host", "127.0.0.1:8100")
        .body(Body::from(png))
        .unwrap();
    let response = scratch.app("127.0.0.1:50000").oneshot(sent).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let image: Value = serde_json::from_slice(&bytes).unwrap();
    let src = image["src"].as_str().unwrap();
    format!(
        "---\ntitle: Quiz 3\n---\n\n- (2 points) Q\n  - **Image**\n    - ![G]({src}){{width=60%}}\n  - **Answer**\n    - 2\n"
    )
}

#[tokio::test]
async fn a_downloaded_folder_comes_back_as_the_same_assignment() {
    let scratch = Scratch::new(None);
    let (first, _) = course_in(&scratch, "CS 146", "Courses/a").await;
    let (second, _) = course_in(&scratch, "CS 147", "Courses/b").await;
    let key = key_with_picture(&scratch, &first).await;
    let base = format!("/courses/{first}/api/assignments");
    let (_, made) = call(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "qa_markdown": key })),
    )
    .await;
    let one = format!("{base}/{}", made["id"].as_str().unwrap());
    let (status, _) = call(&scratch, "POST", &format!("{one}/template/generate"), None).await;
    assert_eq!(status, StatusCode::OK);

    // The window is closed: nothing is written and nothing is said.
    let chosen = scratch.dir.path().join("Documents");
    std::fs::create_dir(&chosen).unwrap();
    let answer: Arc<std::sync::Mutex<Option<std::path::PathBuf>>> = Arc::default();
    let asked = answer.clone();
    scratch
        .state
        .inner
        .folder_window
        .set(move |_, _| Ok(asked.lock().unwrap().clone()));
    let save = format!("{one}/folder");
    let closed = at_computer(&scratch, "POST", &save, Some(serde_json::json!({}))).await;
    assert_eq!(closed.status, StatusCode::OK, "{}", closed.body);
    assert_eq!(closed.body["path"], Value::Null);

    *answer.lock().unwrap() = Some(chosen.clone());
    let saved = at_computer(&scratch, "POST", &save, Some(serde_json::json!({}))).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    assert_eq!(keys(&saved.body), schema_keys("FolderDownloadModel"));
    assert_eq!(saved.body["problems"], serde_json::json!([]));
    let folder = chosen.join("Quiz 3");
    assert!(saved.body["name"].as_str().unwrap().ends_with("Quiz 3"));
    for name in ["answer-key.md", "assignment.pdf", "README.txt"] {
        assert!(folder.join(name).is_file(), "{name}");
    }
    // A typed path saves too, beside the first copy.
    let again = at_computer(
        &scratch,
        "POST",
        &save,
        Some(serde_json::json!({ "path": chosen.to_string_lossy() })),
    )
    .await;
    assert!(again.body["path"].as_str().unwrap().ends_with("Quiz 3 2"));

    // Create assignment → From a folder, in another course.
    let other = format!("/courses/{second}/api");
    let body = serde_json::json!({ "path": folder.to_string_lossy(), "name": "answer-key.md" });
    let created = at_computer(
        &scratch,
        "POST",
        &format!("{other}/assignments/from-folder-key"),
        Some(body),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    assert_eq!(created.body["picture_problems"], serde_json::json!([]));
    let copy = format!(
        "{other}/assignments/{}",
        created.body["id"].as_str().unwrap()
    );
    let (_, source) = call(&scratch, "GET", &format!("{copy}/source"), None).await;
    assert_eq!(source["qa_markdown"], key);
    let (status, pdf) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        &format!("{copy}/pdf"),
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&pdf));

    // Import answers, into an assignment without questions.
    let (_, empty) = call(
        &scratch,
        "POST",
        &format!("{other}/assignments"),
        Some(serde_json::json!({ "qa_markdown": "---\ntitle: New\n---\n\n- (1 point) Old\n" })),
    )
    .await;
    let preview = format!(
        "{other}/assignments/{}/answer-import/folder/preview",
        empty["id"].as_str().unwrap()
    );
    let body = serde_json::json!({ "path": folder.to_string_lossy() });
    let review = at_computer(&scratch, "POST", &preview, Some(body.clone())).await;
    assert_eq!(review.status, StatusCode::OK, "{}", review.body);
    assert_eq!(review.body["source"], "key");
    assert_eq!(
        review.body["rows"][0]["after_answers"],
        serde_json::json!(["2"])
    );
    let none = at_computer(
        &scratch,
        "POST",
        &preview,
        Some(serde_json::json!({ "path": scratch.dir.path().join("Courses").to_string_lossy() })),
    )
    .await;
    assert_eq!(
        none.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        none.body
    );

    // The same files as a download.
    let (status, bytes) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        &format!("{one}/folder.zip"),
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut names: Vec<String> = zip
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    names.sort();
    assert_eq!(names.len(), 4, "{names:?}");
    assert!(names.iter().all(|name| name.starts_with("Quiz 3/")));
    let mut packed = String::new();
    std::io::Read::read_to_string(
        &mut zip.by_name("Quiz 3/answer-key.md").unwrap(),
        &mut packed,
    )
    .unwrap();
    assert_eq!(packed, key);

    // The PDF to look at first is the very file the folder holds.
    let mut in_folder = Vec::new();
    std::io::Read::read_to_end(
        &mut zip.by_name("Quiz 3/assignment.pdf").unwrap(),
        &mut in_folder,
    )
    .unwrap();
    let (status, shown) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        &format!("{one}/blank-pdf"),
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown, in_folder);

    // The PDF can be left out of both.
    let (status, bytes) = send(
        scratch.app("127.0.0.1:50000"),
        "GET",
        &format!("{one}/folder.zip?include_pdf=false"),
        "127.0.0.1:8100",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), 3);
    let path = chosen.to_string_lossy();
    let plain = at_computer(
        &scratch,
        "POST",
        &save,
        Some(serde_json::json!({ "path": path, "include_pdf": false })),
    )
    .await;
    assert_eq!(plain.status, StatusCode::OK, "{}", plain.body);
    let plain = std::path::PathBuf::from(plain.body["path"].as_str().unwrap());
    assert!(plain.join("answer-key.md").is_file() && !plain.join("assignment.pdf").exists());
    let wrong = at_computer(
        &scratch,
        "POST",
        &save,
        Some(serde_json::json!({ "path": path, "include_pdf": "no" })),
    )
    .await;
    assert_eq!(wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn only_an_instructor_downloads_and_only_here_writes_a_folder() {
    let scratch = signed_in_scratch();
    scratch
        .state
        .inner
        .folder_window
        .set(|_, _| panic!("no window may open for them"));
    let (id, folder) = course_in(&scratch, "CS 146", "Courses/a").await;
    add_staff(&folder, "ta@school.edu", "grader");
    let base = format!("/courses/{id}/api/assignments");
    let made = at_computer(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "qa_markdown": QUIZ })),
    )
    .await;
    let one = format!("{base}/{}", made.body["id"].as_str().unwrap());
    let grader = account(&scratch, "ta@school.edu").await;
    let admin = account(&scratch, "boss@school.edu").await;
    let here = serde_json::json!({ "path": scratch.dir.path().to_string_lossy() });
    let save = format!("{one}/folder");
    let preview = format!("{one}/answer-import/folder/preview");
    let zip = format!("{one}/folder.zip");

    for uri in [&save, &preview] {
        for cookie in [&grader, &admin] {
            let refused = remote(&scratch, "POST", uri, Some(cookie), Some(here.clone())).await;
            assert_eq!(refused.status, StatusCode::FORBIDDEN, "{uri}");
        }
    }
    let refused = remote(&scratch, "GET", &zip, Some(&grader), None).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    // An instructor on another computer may take the zip.
    let taken = remote(&scratch, "GET", &zip, Some(&admin), None).await;
    assert_eq!(taken.status, StatusCode::OK);
    assert_eq!(taken.headers["content-type"], "application/zip");
    assert_eq!(taken.headers["x-download-problems"], "%5B%5D");
    assert!(!scratch.dir.path().join("Quiz 1").exists());
}

// Splitting a scan and making its submissions.

#[tokio::test]
async fn a_scan_is_split_reviewed_processed_and_rearranged() {
    let scratch = Scratch::new(None);
    let (_, one, _) = assignment_with(&scratch, PRINT_KEY).await;
    let (status, _) = call(&scratch, "POST", &format!("{one}/template/generate"), None).await;
    assert_eq!(status, StatusCode::OK);
    let body = serde_json::json!({ "split_automatically": false });
    let (status, _) = call(&scratch, "PATCH", &format!("{one}/scan-setup"), Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, batch) = upload_scan(&scratch, &one, "filename=s.pdf", scan_pdf(2)).await;
    assert_eq!(status, StatusCode::OK, "{batch}");
    let scans = format!("{one}/scans");
    let url = format!("{scans}/{}", batch["id"].as_str().unwrap());
    let settled = |list: &Value| {
        !matches!(
            list["batches"][0]["status"].as_str(),
            Some("checking" | "queued" | "processing")
        )
    };

    for (route, method) in [
        ("analyze", "POST"),
        ("groups", "PUT"),
        ("process", "POST"),
        ("arrange", "POST"),
        ("arrange/undo", "POST"),
    ] {
        let path = format!("{url}/{route}");
        let (status, body) = call(&scratch, method, &path, Some(serde_json::json!({}))).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{route}: {body}");
        let stale = serde_json::json!({ "expected_revision": 99, "groups": [] });
        let (status, body) = call(&scratch, method, &path, Some(stale)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{route}: {body}");
        assert!(
            body["detail"]
                .as_str()
                .unwrap()
                .starts_with("This scan changed.")
        );
    }

    let analyze = serde_json::json!({
        "expected_revision": batch["revision"], "mode": "fixed", "pages_per_submission": 1,
    });
    let (status, checking) = call(&scratch, "POST", &format!("{url}/analyze"), Some(analyze)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{checking}");
    assert_eq!(keys(&checking), schema_keys("ScanBatch"));
    assert_eq!(checking["status"], "checking");
    let list = until(&scratch, &scans, settled).await;
    let split = &list["batches"][0];
    assert_eq!(split["status"], "review", "{split}");
    assert_eq!(split["groups"].as_array().unwrap().len(), 2);

    let groups = serde_json::json!({
        "expected_revision": split["revision"],
        "groups": [[{ "number": 1, "rotation": 0 }], [{ "number": 2, "rotation": 180 }]],
    });
    let (status, saved) = call(&scratch, "PUT", &format!("{url}/groups"), Some(groups)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["groups"][1]["pages"][0]["rotation"], 180);
    let process = serde_json::json!({
        "expected_revision": saved["revision"], "acknowledge_findings": true,
    });
    let (status, queued) = call(&scratch, "POST", &format!("{url}/process"), Some(process)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{queued}");
    let list = until(&scratch, &scans, settled).await;
    let ready = &list["batches"][0];
    assert_eq!(ready["status"], "ready", "{ready}");
    assert_eq!(ready["message"], "2 submissions ready.");

    let key = |index: usize| ready["groups"][index]["key"].clone();
    let arrange = serde_json::json!({
        "expected_revision": ready["revision"],
        "groups": [
            { "key": key(0), "pages": [{ "number": 2, "rotation": 0 }] },
            { "key": key(1), "pages": [{ "number": 1, "rotation": 0 }] },
        ],
    });
    let (status, moved) = call(&scratch, "POST", &format!("{url}/arrange"), Some(arrange)).await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["groups"][0]["pages"][0]["number"], 2);
    let undo = serde_json::json!({ "expected_revision": moved["revision"] });
    let (status, back) = call(&scratch, "POST", &format!("{url}/arrange/undo"), Some(undo)).await;
    assert_eq!(status, StatusCode::OK, "{back}");
    assert_eq!(back["groups"], ready["groups"]);
    until(&scratch, &format!("{one}/outline"), |o| {
        o["recut"].is_null()
    })
    .await;

    let (status, refused) = upload_scan(
        &scratch,
        &one,
        "filename=ann.pdf&student_id=77",
        scan_pdf(1),
    )
    .await;
    assert_eq!(
        (status, refused["detail"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("No student on the roster has SID 77.")
        )
    );
}

// Submissions, grading and feedback PDFs.

/// An assignment with two one-page papers made from a scan: its address and
/// the papers' numbers.
async fn two_papers(scratch: &Scratch) -> (String, String, Vec<i64>) {
    let (base, one, _) = assignment_with(scratch, PRINT_KEY).await;
    let (status, _) = call(scratch, "POST", &format!("{one}/template/generate"), None).await;
    assert_eq!(status, StatusCode::OK);
    let (_, batch) = upload_scan(scratch, &one, "filename=s.pdf", scan_pdf(2)).await;
    let scans = format!("{one}/scans");
    let url = format!("{scans}/{}", batch["id"].as_str().unwrap());
    let settled = |list: &Value| {
        !matches!(
            list["batches"][0]["status"].as_str(),
            Some("checking" | "queued" | "processing")
        )
    };
    // The template has one page, so the scan is split on its own.
    let list = until(scratch, &scans, settled).await;
    let process = serde_json::json!({
        "expected_revision": list["batches"][0]["revision"], "acknowledge_findings": true,
    });
    let (status, body) = call(scratch, "POST", &format!("{url}/process"), Some(process)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let list = until(scratch, &scans, settled).await;
    let papers = list["batches"][0]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| group["submission_id"].as_i64().unwrap())
        .collect();
    (base, one, papers)
}

#[tokio::test]
async fn an_uploaded_gradercraft_pdf_is_read_and_papers_are_matched() {
    let scratch = Scratch::new(None);
    let (base, one, papers) = two_papers(&scratch).await;
    // The template GraderCraft made, uploaded for a new assignment.
    let (_, _, pdf) = raw(&scratch, "GET", &format!("{one}/template"), vec![]).await;
    let url = format!("{base}/assignments/from-template?title=Again&filename=again.pdf");
    let (status, _, made) = raw(&scratch, "POST", &url, pdf).await;
    assert_eq!(status, StatusCode::CREATED);
    let made: Value = serde_json::from_slice(&made).unwrap();
    let outline = format!(
        "{base}/assignments/{}/outline",
        made["id"].as_str().unwrap()
    );
    let read = until(&scratch, &outline, |outline| {
        outline["area_check"]["status"] != "finding"
    })
    .await;
    assert_eq!(read["area_check"]["status"], "unchecked", "{read}");
    assert_eq!(read["outline"]["questions"].as_array().unwrap().len(), 2);

    let matching = format!("{one}/submissions/match");
    let (status, refused) = call(&scratch, "POST", &matching, None).await;
    assert_eq!(
        (status, refused["detail"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("Add students to the roster on the People page first.")
        )
    );
    let student = serde_json::json!({ "first_name": "Ann", "last_name": "Li", "sid": "7" });
    let (status, _) = call(
        &scratch,
        "POST",
        &format!("{base}/roster/students"),
        Some(student),
    )
    .await;
    assert!(status.is_success());
    let (status, counts) = call(&scratch, "POST", &matching, None).await;
    assert_eq!(status, StatusCode::OK, "{counts}");
    assert_eq!(keys(&counts), schema_keys("RosterMatches"));
    // Nothing is written on these papers.
    assert_eq!(counts["unmatched"], papers.len());
    let (status, _) = call(
        &scratch,
        "POST",
        &format!("{base}/assignments/none/submissions/match"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn papers_are_read_graded_named_and_fed_back() {
    let scratch = Scratch::new(None);
    let (base, one, papers) = two_papers(&scratch).await;
    let (_, list) = call(&scratch, "GET", &format!("{one}/submissions"), None).await;
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert_eq!(keys(&list[0]), schema_keys("Submission"));
    let paper = format!("{one}/submissions/{}", papers[0]);
    let (_, answers) = call(&scratch, "GET", &format!("{paper}/answers"), None).await;
    assert_eq!(answers.as_array().unwrap().len(), 3);
    assert_eq!(keys(&answers[0]), schema_keys("Answer"));
    let (_, questions) = call(&scratch, "GET", &format!("{paper}/questions"), None).await;
    assert_eq!(questions[0], answers[0]["question"]);
    assert_eq!(keys(&questions[0]), schema_keys("Question"));
    let (status, document) = call(&scratch, "GET", &format!("{paper}/document"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(document["questions"].as_array().unwrap().len(), 3);
    let (status, head, pdf) = raw(&scratch, "GET", &format!("{paper}/pdf"), vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(head["content-type"], "application/pdf");
    assert!(pdf.starts_with(b"%PDF"));

    let question = answers[0]["question"]["id"].as_str().unwrap();
    let url = format!("{paper}/answers/{question}");
    let (_, answer) = call(&scratch, "GET", &url, None).await;
    assert_eq!(answer, answers[0]);
    let edit = |labels: Value, answer: &Value| {
        serde_json::json!({
            "request_id": uuid(), "expected_context_revision": answer["context_revision"],
            "expected_revision": answer["revision"], "rubric_labels": labels, "analysis": "Nice.",
        })
    };
    let (status, body) = call(&scratch, "PUT", &url, Some(serde_json::json!({}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, saved) = call(
        &scratch,
        "PUT",
        &url,
        Some(edit(serde_json::json!(["Correct"]), &answer)),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(keys(&saved), schema_keys("GradeSaveResult"));
    assert_eq!(saved["answer"]["points_awarded"], 2.0);
    let (status, stale) = call(
        &scratch,
        "PUT",
        &url,
        Some(edit(serde_json::json!([]), &answer)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(stale["current"], saved["answer"]);

    let student = serde_json::json!({ "student_name": " Ann  Li ", "student_id": "7" });
    let (status, named) = call(&scratch, "PUT", &format!("{paper}/student"), Some(student)).await;
    assert_eq!(status, StatusCode::OK, "{named}");
    assert_eq!(keys(&named), schema_keys("Submission"));
    assert_eq!(named["student_name"], "Ann Li");

    let regrade = format!("{url}/regrade-requests");
    let reason = || Some(serde_json::json!({ "reason": "Please look again." }));
    let (status, request) = call(&scratch, "POST", &regrade, reason()).await;
    assert_eq!(status, StatusCode::OK, "{request}");
    assert_eq!(keys(&request), schema_keys("RegradeRequest"));
    let (status, _) = call(&scratch, "POST", &regrade, reason()).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // The grade's PDF is made in the background.
    until(&scratch, &format!("{base}/jobs"), |jobs| {
        jobs[0]["status"] == "ready"
    })
    .await;
    let (status, head, pdf) = raw(&scratch, "GET", &format!("{paper}/feedback"), vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        head["content-disposition"],
        "attachment; filename=\"Li_Ann_7.pdf\""
    );
    assert!(pdf.starts_with(b"%PDF"));
    let zip = format!("{one}/feedback?submission={}", papers[0]);
    let (status, head, body) = raw(&scratch, "GET", &zip, vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(head["content-type"], "application/zip");
    assert!(body.starts_with(b"PK"));
    let (status, refused) = call(
        &scratch,
        "GET",
        &format!("{zip}&submission={}", papers[1]),
        None,
    )
    .await;
    assert_eq!(
        (status, refused["detail"].clone()),
        (
            StatusCode::CONFLICT,
            format!(
                "The feedback PDF for submission {} is not ready yet.",
                papers[1]
            )
            .into()
        )
    );
    let (status, _) = call(&scratch, "GET", &format!("{one}/feedback"), None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let jobs = format!("{base}/jobs/{}", one.rsplit('/').next().unwrap());
    let again = format!("{jobs}/{}/retry", papers[0]);
    let (status, _) = call(&scratch, "POST", &again, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&scratch, "POST", &format!("{jobs}/99/retry"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for path in ["document", "pdf", "answers/q1", "feedback"] {
        let missing = format!("{one}/submissions/99/{path}");
        let (status, body) = call(&scratch, "GET", &missing, None).await;
        let expected = if path == "feedback" {
            StatusCode::CONFLICT
        } else {
            StatusCode::NOT_FOUND
        };
        assert_eq!(status, expected, "{path}: {body}");
    }
    let (status, _) = call(
        &scratch,
        "GET",
        &format!("{one}/submissions/x/answers"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

fn uuid() -> String {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("00000000-0000-4000-8000-{next:012}")
}

#[tokio::test]
async fn a_paper_is_taken_off_and_put_back() {
    let scratch = Scratch::new(None);
    let (_, one, papers) = two_papers(&scratch).await;
    let paper = format!("{one}/submissions/{}", papers[0]);
    let (status, info) = call(&scratch, "GET", &format!("{paper}/removal"), None).await;
    assert_eq!(status, StatusCode::OK, "{info}");
    assert_eq!(keys(&info), schema_keys("RemovalInfo"));
    assert_eq!(info["from_scan"], true);
    let (status, gone) = call(&scratch, "POST", &format!("{paper}/remove"), None).await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    assert_eq!(keys(&gone), schema_keys("RemovedInfo"));
    assert_eq!(gone["can_undo"], true);
    let (status, _) = call(&scratch, "GET", &format!("{paper}/removal"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let removed = format!("{one}/removed-submissions");
    let (_, list) = call(&scratch, "GET", &removed, None).await;
    assert_eq!(list, serde_json::json!([gone]));
    let restore = format!("{removed}/{}/restore", papers[0]);
    let (status, back) = call(&scratch, "POST", &restore, None).await;
    assert_eq!(status, StatusCode::OK, "{back}");
    let (status, _) = call(&scratch, "POST", &restore, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, list) = call(&scratch, "GET", &format!("{one}/submissions"), None).await;
    assert_eq!(list.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn a_grader_is_asked_before_grading_anothers_question_and_cannot_remove_papers() {
    let scratch = signed_in_scratch();
    let (id, folder) = course_in(&scratch, "CS 1", "cs1").await;
    add_staff(&folder, "ta@school.edu", "grader");
    let ta = account(&scratch, "ta@school.edu").await;
    let base = format!("/courses/{id}/api/assignments");
    let made = at_computer(
        &scratch,
        "POST",
        &base,
        Some(serde_json::json!({ "qa_markdown": QUIZ })),
    )
    .await;
    let assignment = made.body["id"].as_str().unwrap().to_string();
    let course = gradercraft_core::course::Course::open(&folder).unwrap();
    let paper = gradercraft_core::submissions::publish(
        &course,
        &assignment,
        Default::default(),
        &Default::default(),
        "k",
    )
    .unwrap();
    exec_sql(
        &folder,
        "INSERT INTO question_assignments VALUES (?1, 'q1', 'other@school.edu')",
        std::slice::from_ref(&assignment),
    );
    let paper = format!("{base}/{assignment}/submissions/{paper}");
    let url = format!("{paper}/answers/q1");
    let answer = remote(&scratch, "GET", &url, Some(&ta), None).await.body;
    let edit = |confirm: bool| {
        serde_json::json!({
            "request_id": uuid(), "expected_context_revision": answer["context_revision"],
            "expected_revision": "0", "rubric_labels": ["Correct"], "analysis": "",
            "confirm_assigned": confirm,
        })
    };
    let asked = remote(&scratch, "PUT", &url, Some(&ta), Some(edit(false))).await;
    assert_eq!(asked.status, StatusCode::CONFLICT);
    assert_eq!(asked.body["assigned_to"], "other@school.edu");
    let saved = remote(&scratch, "PUT", &url, Some(&ta), Some(edit(true))).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let actor: String = course
        .read(|db| Ok(db.query_row("SELECT actor FROM history", [], |row| row.get(0))?))
        .unwrap();
    assert_eq!(actor, "ta@school.edu");
    for (method, path) in [
        ("GET", format!("{paper}/removal")),
        ("POST", format!("{paper}/remove")),
        ("GET", format!("{base}/{assignment}/removed-submissions")),
    ] {
        let refused = remote(&scratch, method, &path, Some(&ta), None).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{path}");
    }
}

/// `uri` answered for the signed-in person with `cookie`.
async fn as_user(
    scratch: &Scratch,
    cookie: &str,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let reply = remote(scratch, method, uri, Some(cookie), body).await;
    (reply.status, reply.body)
}

#[tokio::test]
async fn staff_are_managed_by_instructors_with_sign_in_on() {
    let scratch = signed_in_scratch();
    let (id, _) = course_in(&scratch, "CS 146", "Courses/a").await;
    let base = format!("/courses/{id}/api");
    let staff = format!("{base}/staff");
    let member = |email: &str, role: &str| Some(serde_json::json!({"email": email, "role": role}));

    let empty = at_computer(&scratch, "GET", &staff, None).await;
    assert_eq!(empty.status, StatusCode::OK, "{}", empty.body);
    assert_eq!(keys(&empty.body), schema_keys("Staff"));
    assert_eq!(
        empty.body,
        serde_json::json!({"domains": [], "admins": ["boss@school.edu"], "staff": []})
    );
    for (email, role) in [
        ("ta@school.edu", "grader"),
        ("prof@school.edu", "instructor"),
    ] {
        let added = at_computer(&scratch, "POST", &staff, member(email, role)).await;
        assert_eq!(added.status, StatusCode::OK, "{}", added.body);
    }
    let twice = at_computer(&scratch, "POST", &staff, member("TA@school.edu", "grader")).await;
    assert_eq!(twice.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        twice.body["detail"],
        "ta@school.edu is already on the staff."
    );
    let wrong = at_computer(&scratch, "POST", &staff, member("x@school.edu", "king")).await;
    assert_eq!(wrong.status, StatusCode::UNPROCESSABLE_ENTITY);

    let ta = account(&scratch, "ta@school.edu").await;
    let prof = account(&scratch, "prof@school.edu").await;
    let role = format!("{staff}/role");
    let remove = format!("{staff}/remove");
    for (method, uri, body) in [
        ("GET", &staff, None),
        ("POST", &staff, member("me@school.edu", "instructor")),
        ("PUT", &role, member("ta@school.edu", "instructor")),
        ("POST", &remove, member("prof@school.edu", "grader")),
    ] {
        let (status, body) = as_user(&scratch, &ta, method, uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(body["detail"], "Only instructors can manage staff.");
    }
    // An instructor manages others, not themselves.
    let own = member("prof@school.edu", "grader");
    let (status, _) = as_user(&scratch, &prof, "PUT", &role, own).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let promote = member("ta@school.edu", "instructor");
    let (status, _) = as_user(&scratch, &prof, "PUT", &role, promote).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = as_user(&scratch, &ta, "GET", &staff, None).await;
    assert_eq!(status, StatusCode::OK);

    // Removed from the course, and out at once.
    let who = Some(serde_json::json!({"email": "ta@school.edu"}));
    let (status, left) = as_user(&scratch, &prof, "POST", &remove, who).await;
    assert_eq!(status, StatusCode::OK, "{left}");
    assert_eq!(left["staff"].as_array().unwrap().len(), 1);
    let (status, _) = as_user(&scratch, &ta, "GET", &format!("{base}/assignments"), None).await;
    assert_ne!(status, StatusCode::OK);

    let off = Scratch::new(None);
    let (id, _) = new_course(&off).await;
    let (status, body) = call(&off, "GET", &format!("/courses/{id}/api/staff"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        body["detail"],
        "Staff is managed within a course when sign-in is on."
    );
}

#[tokio::test]
async fn questions_are_divided_among_the_staff() {
    let scratch = signed_in_scratch();
    let (_, one, folder) = assignment_with(&scratch, PRINT_KEY).await;
    for email in ["ta@school.edu", "tb@school.edu"] {
        add_staff(&folder, email, "grader");
    }
    let url = format!("{one}/question-assignments");
    let body = |pairs: Value| Some(serde_json::json!({ "assignments": pairs }));
    let (status, none) = call(&scratch, "GET", &url, None).await;
    assert_eq!(status, StatusCode::OK, "{none}");
    assert_eq!(keys(&none), schema_keys("QuestionAssignments"));
    assert_eq!(none["people"].as_array().unwrap().len(), 3);
    let wanted = serde_json::json!({"q1": "ta@school.edu"});
    let (status, saved) = call(&scratch, "PUT", &url, body(wanted.clone())).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["assignments"], wanted);
    for (bad, why) in [
        (
            serde_json::json!({"q9": "ta@school.edu"}),
            "This assignment has no question q9.",
        ),
        (
            serde_json::json!({"q1": "no@school.edu"}),
            "no@school.edu is not on the staff, so cannot be assigned questions.",
        ),
    ] {
        let (status, refused) = call(&scratch, "PUT", &url, body(bad)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["detail"], why);
    }
    let tb = account(&scratch, "tb@school.edu").await;
    let (status, seen) = as_user(&scratch, &tb, "GET", &url, None).await;
    assert_eq!((status, &seen["assignments"]), (StatusCode::OK, &wanted));
    let (status, refused) = as_user(&scratch, &tb, "PUT", &url, body(serde_json::json!({}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["detail"], "Only instructors can assign graders.");
    let missing = url.replace("question-assignments", "x/question-assignments");
    let (status, _) = call(&scratch, "GET", &missing, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn what_needs_a_look_is_listed_with_the_contract_fields() {
    let scratch = Scratch::new(None);
    let (_, one, papers) = two_papers(&scratch).await;
    let url = format!("{one}/needs-look");
    let (status, list) = call(&scratch, "GET", &url, None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    // The scanned pages are another assignment's, so they are taken for the
    // students' own paper and no name or ID is read from them.
    let own: Vec<&Value> = list
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["reason"] == "own-paper")
        .collect();
    assert_eq!(own.len(), 2, "{list}");
    let no_id: Vec<&Value> = list
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["reason"] == "no-student-id")
        .collect();
    assert_eq!(no_id.len(), 2, "{list}");
    assert_eq!(keys(no_id[0]), schema_keys("NeedsLook"));
    assert_eq!(no_id[0]["severity"], "high");
    assert_eq!(no_id[0]["submission_id"], papers[0]);

    let missing = url.replace("needs-look", "x/needs-look");
    let (status, _) = call(&scratch, "GET", &missing, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn whether_to_hand_back_is_checked_with_the_contract_fields() {
    let scratch = Scratch::new(None);
    let (_, one, papers) = two_papers(&scratch).await;
    let url = format!("{one}/hand-back-check");
    let (status, check) = call(&scratch, "GET", &url, None).await;
    assert_eq!(status, StatusCode::OK, "{check}");
    assert_eq!(keys(&check), schema_keys("HandBackCheck"));
    assert_eq!(check["papers"], 2);
    // No student ID was read from either page, which blocks.
    assert_eq!(check["ready"], false, "{check}");
    let problems = check["problems"].as_array().unwrap();
    let no_id = problems
        .iter()
        .find(|problem| problem["reason"] == "no-student-id")
        .unwrap_or_else(|| panic!("{check}"));
    assert_eq!(keys(no_id), schema_keys("HandBackProblem"));
    assert_eq!(no_id["kind"], "blocking");
    assert_eq!(keys(&no_id["examples"][0]), schema_keys("HandBackExample"));
    assert_eq!(no_id["examples"][0]["submission_id"], papers[0]);

    let missing = url.replace("hand-back-check", "x/hand-back-check");
    let (status, refused) = call(&scratch, "GET", &missing, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(refused["detail"].is_string());
}

#[tokio::test]
async fn regrade_and_change_requests_are_listed_and_closed() {
    let scratch = Scratch::new(None);
    let (base, one, papers) = two_papers(&scratch).await;
    let answer = format!("{one}/submissions/{}/answers/q1", papers[0]);
    let reason = Some(serde_json::json!({ "reason": "Please look again." }));
    let (_, asked) = call(
        &scratch,
        "POST",
        &format!("{answer}/regrade-requests"),
        reason,
    )
    .await;
    let requests = format!("{one}/regrade-requests");
    let (status, listed) = call(&scratch, "GET", &requests, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed, serde_json::json!([asked]));
    let reply = |text: &str| Some(serde_json::json!({ "reply": text }));
    let deny = format!("{requests}/{}/deny", asked["id"]);
    let (status, refused) = call(&scratch, "POST", &deny, reply(" ")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused["detail"],
        "Write a reply to the student before denying the request."
    );
    let resolve = format!("{requests}/{}/resolve", asked["id"]);
    let (status, closed) = call(&scratch, "POST", &resolve, reply("Fixed.")).await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    assert_eq!(keys(&closed), schema_keys("RegradeRequest"));
    assert_eq!(
        (&closed["status"], &closed["reply"]),
        (&"resolved".into(), &"Fixed.".into())
    );
    let (status, _) = call(&scratch, "POST", &deny, reply("No.")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let missing = format!("{requests}/99/resolve");
    let (status, _) = call(&scratch, "POST", &missing, reply("")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let course = base.split('/').nth(2).unwrap();
    let folder = scratch.state.inner.registry.get(course).unwrap().path;
    let assignment = one.rsplit('/').next().unwrap().to_string();
    exec_sql(
        &folder,
        "INSERT INTO change_requests (assignment_id, submission_id, question_id, edit,
         requested_by, graded_by, created, status)
         VALUES (?1, ?2, 'q1', ?3, 'helper', 'me', '2026-01-01T00:00:00Z', 'pending')",
        &[
            assignment,
            papers[0].to_string(),
            r#"{"rubric_labels": ["Correct"]}"#.into(),
        ],
    );
    let changes = format!("{one}/change-requests");
    let (status, waiting) = call(&scratch, "GET", &changes, None).await;
    assert_eq!(status, StatusCode::OK, "{waiting}");
    assert_eq!(keys(&waiting[0]), schema_keys("ChangeRequest"));
    let decide = |what: &str| format!("{changes}/{}/{what}", waiting[0]["id"]);
    let (status, _) = call(&scratch, "POST", &decide("maybe"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, done) = call(&scratch, "POST", &decide("approve"), None).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["status"], "approved");
    assert_eq!(done["current_points"], 2.0);
    let (status, _) = call(&scratch, "POST", &decide("dismiss"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, none) = call(&scratch, "GET", &changes, None).await;
    assert_eq!(none, serde_json::json!([]));
}

#[tokio::test]
async fn an_answer_file_is_reviewed_and_nothing_is_saved() {
    let scratch = Scratch::new(None);
    let (_, one, _) = assignment_with(&scratch, PRINT_KEY).await;
    let (_, before) = call(&scratch, "GET", &format!("{one}/source"), None).await;
    let import = format!("{one}/answer-import/preview");
    let send = async |name: &str, data: &[u8]| {
        let url = format!("{import}?filename={name}");
        let kind = "application/octet-stream";
        call_raw(&scratch, "POST", &url, kind, data.to_vec()).await
    };
    let (status, review) = send("key.csv", b"question,answer,points\n1,two,3\n9,x,\n").await;
    assert_eq!(status, StatusCode::OK, "{review}");
    assert_eq!(keys(&review), schema_keys("ImportReview"));
    assert_eq!(keys(&review["rows"][0]), schema_keys("ReviewRow"));
    assert_eq!(keys(&review["unmatched"][0]), schema_keys("UnmatchedRow"));
    assert_eq!(review["source"], "table");
    assert_eq!(review["rows"][0]["status"], "changed");
    assert_eq!(
        review["rows"][0]["after_answers"],
        serde_json::json!(["two"])
    );
    let (_, after) = call(&scratch, "GET", &format!("{one}/source"), None).await;
    assert_eq!(after, before);

    let scan = gradercraft_core::pdf::split_pages(&scan_pdf(1), &[0]).unwrap();
    let (status, refused) = send("scan.pdf", &scan).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["code"], "no_text_pdf");
    let (status, refused) = send("key.xlsx", b"x").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(refused["detail"].as_str().unwrap().contains(".xlsx"));
    let (status, _) = send("key.txt", &vec![b'a'; 10 * 1024 * 1024 + 1]).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, _) = call_raw(&scratch, "POST", &import, "text/plain", b"1: x".to_vec()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let missing = import.replace("/answer-import", "x/answer-import") + "?filename=a.txt";
    let (status, _) = call_raw(&scratch, "POST", &missing, "text/plain", b"1: x".to_vec()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_papers_own_boxes_are_shown_and_saved_with_the_contract_fields() {
    let scratch = Scratch::new(None);
    let (_, one, papers) = two_papers(&scratch).await;
    let url = format!("{one}/submissions/{}/boxes", papers[0]);
    let (status, shown) = call(&scratch, "GET", &url, None).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(keys(&shown), schema_keys("PaperBoxes"));
    assert_eq!(keys(&shown["questions"][0]), schema_keys("QuestionBoxes"));
    assert_eq!(shown["unchecked"], true, "{shown}");

    let body = serde_json::json!({
        "revision": shown["revision"], "own_paper": true, "no_name": true,
        "questions": [{
            "question_id": "q1",
            "boxes": [{ "page": 1, "bbox": [0.1, 0.1, 0.5, 0.2] }],
        }],
    });
    let (status, saved) = call(&scratch, "PUT", &url, Some(body.clone())).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(keys(&saved), schema_keys("PaperBoxes"));
    assert_eq!(saved["unchecked"], false);
    let (status, stale) = call(&scratch, "PUT", &url, Some(body)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{stale}");
    assert!(stale["detail"].is_string());

    let outside = serde_json::json!({
        "revision": saved["revision"], "own_paper": true,
        "name_box": { "page": 9, "bbox": [0.1, 0.1, 0.5, 0.2] },
    });
    let (status, refused) = call(&scratch, "PUT", &url, Some(outside)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    let missing = format!("{one}/submissions/99999/boxes");
    let (status, _) = call(&scratch, "GET", &missing, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_papers_places_are_shown_with_the_contract_fields() {
    let scratch = Scratch::new(None);
    let (_, one, papers) = two_papers(&scratch).await;
    let url = format!("{one}/submissions/{}/places", papers[0]);
    let (status, shown) = call(&scratch, "GET", &url, None).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(keys(&shown), schema_keys("PaperPlaces"));
    assert_eq!(keys(&shown["questions"][0]), schema_keys("QuestionBoxes"));
    // Nobody has checked this paper yet, so its name may be anywhere.
    assert_eq!(shown["identity_known"], false, "{shown}");
    let missing = format!("{one}/submissions/99999/places");
    let (status, refused) = call(&scratch, "GET", &missing, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(refused["detail"].is_string());
}

// Late papers.

#[tokio::test]
async fn only_instructors_mark_a_paper_late_or_add_a_second_one() {
    let scratch = signed_in_scratch();
    let (course, folder) = course_in(&scratch, "CS 1", "cs1").await;
    add_staff(&folder, "ta@school.edu", "grader");
    add_staff(&folder, "prof@school.edu", "instructor");
    let ta = account(&scratch, "ta@school.edu").await;
    let prof = account(&scratch, "prof@school.edu").await;
    let made = gradercraft_core::assignments::create(
        &gradercraft_core::course::Course::open(&folder).unwrap(),
        QUIZ,
    )
    .unwrap();
    add_paper(&folder, &made.id, 1, &[("q1", 1.0)]);
    let one = format!("/courses/{course}/api/assignments/{}", made.id);
    let list = async || {
        let url = format!("{one}/submissions");
        remote(&scratch, "GET", &url, Some(&ta), None).await.body
    };
    let mark = async |cookie: &str, paper: i64, late: bool| {
        let url = format!("{one}/submissions/{paper}/late");
        let body = serde_json::json!({ "late": late });
        remote(&scratch, "PUT", &url, Some(cookie), Some(body)).await
    };

    let before = list().await;
    assert_eq!(before[0]["late"], false);
    let refused = mark(&ta, 1, true).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(
        refused.body["detail"],
        "Only instructors can mark a submission late."
    );
    assert_eq!(list().await, before);

    let marked = mark(&prof, 1, true).await;
    assert_eq!(marked.status, StatusCode::OK, "{}", marked.body);
    assert_eq!(keys(&marked.body), schema_keys("Submission"));
    assert_eq!(marked.body["late"], true);
    assert_eq!(marked.body["question_scores"], before[0]["question_scores"]);
    // A grader sees the mark.
    assert_eq!(list().await[0]["late"], true);
    assert_eq!(mark(&prof, 1, false).await.body["late"], false);
    assert_eq!(mark(&prof, 9, true).await.status, StatusCode::NOT_FOUND);

    // The same rule for a paper added with either mark.
    for query in ["late=true", "allow_duplicate=true"] {
        let url = format!("{one}/scans?filename=a.pdf&{query}");
        let reply = remote(&scratch, "POST", &url, Some(&ta), None).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
    }
}

#[tokio::test]
async fn a_late_paper_without_a_student_is_one_submission() {
    let scratch = Scratch::new(None);
    let (_, one, folder) = assignment_with(&scratch, PRINT_KEY).await;
    without_outline(&folder, &one);
    let assignment = one.rsplit('/').next().unwrap().to_string();

    // With no outline there is nothing to cut it with.
    let (status, refused) = upload_scan(
        &scratch,
        &one,
        "filename=a.pdf&whole_paper=true",
        scan_pdf(2),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(
        refused["detail"],
        "Draw the outline before creating submissions."
    );
    let (status, wrong) = upload_scan(&scratch, &one, "filename=a.pdf&late=yes", scan_pdf(2)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{wrong}");

    let course = gradercraft_core::course::Course::open(&folder).unwrap();
    let template = gradercraft_core::template::add_asset(&course, &scan_pdf(2), "pdf").unwrap();
    let regions = serde_json::json!({
        "source": { "file": "t.pdf", "pages": 2, "page_size": [612.0, 792.0] },
        "fields": { "name": null, "student_id": null },
        "questions": [{
            "id": "q1", "number": 1, "page": 1,
            "bbox": [0.1, 0.2, 0.8, 0.25], "continuations": [],
        }],
    });
    exec_sql(
        &folder,
        "INSERT INTO outlines (assignment_id, version, template, regions) VALUES (?1, '', ?2, ?3)",
        &[assignment, template, regions.to_string()],
    );
    // Two pages, one paper: not split, and marked late.
    let (status, batch) =
        upload_scan(&scratch, &one, "filename=a.pdf&late=true", scan_pdf(2)).await;
    assert_eq!(status, StatusCode::OK, "{batch}");
    assert_eq!(batch["mode"], "individual");
    assert_eq!(batch["groups"].as_array().unwrap().len(), 1);
    assert_eq!(batch["groups"][0]["pages"].as_array().unwrap().len(), 2);
    assert_eq!(batch["groups"][0]["late"], true);
}
