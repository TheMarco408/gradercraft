//! Course copies in the web app: save one (a job, then a download), and open
//! one (an upload, then opening it). Rules live in
//! `gradercraft_core::course_copy`.
//!
//! Files wait in the server's own folder, for an hour at most. A passphrase
//! is used once and never written to a file or a log; "Remember on this
//! computer" keeps it in the system's password store, and only for the
//! person at this computer.

use crate::server_routes::detail;
use crate::session::{self, Caller};
use crate::settings_routes::quote;
use crate::workspace_routes::{
    ADMINS_ONLY, WorkspaceSummary, blocking, course_instructor, unavailable, validation,
};
use crate::{AppState, Inner};
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gradercraft_core::access::may_configure_computer;
use gradercraft_core::course_copy::{self, CopyError, SUFFIX};
use gradercraft_core::encryption;
use gradercraft_core::registry::{RegisteredCourse, RegistryError};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The largest file taken as a course copy.
const LARGEST_COPY: u64 = 10 * 1024 * 1024 * 1024;
/// How long a saved copy waits for its download, and an upload to be opened.
const KEPT: Duration = Duration::from_secs(60 * 60);
const PASSPHRASE_LIMIT: usize = 1024;

const COPY_GONE: &str = "This course copy is no longer here. Save it again.";
const UPLOAD_GONE: &str = "This upload is no longer here. Choose the file again.";

/// The contract's `CopyJob`.
#[derive(Clone, Default, Serialize)]
struct CopyJob {
    id: String,
    workspace_id: String,
    /// `saving`, `ready` or `failed`.
    status: &'static str,
    message: String,
    filename: String,
    size: u64,
    encrypted: bool,
    /// Files the course names that were already gone.
    missing: usize,
    /// Why the passphrase could not be remembered, when that was asked.
    remember_error: String,
}

struct Job {
    state: CopyJob,
    folder: PathBuf,
    finished: Option<Instant>,
}

/// The contract's `UploadedCopy`.
#[derive(Clone, Serialize)]
struct UploadedCopy {
    id: String,
    filename: String,
    locked: bool,
    /// This computer remembers the passphrase: open without asking.
    remembered: bool,
}

struct Upload {
    state: UploadedCopy,
    path: PathBuf,
    arrived: Instant,
    opening: bool,
}

/// The copies this server is making or has been given.
pub struct CourseCopies {
    folder: PathBuf,
    jobs: Mutex<HashMap<String, Job>>,
    uploads: Mutex<HashMap<String, Upload>>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

fn new_id() -> String {
    let mut bytes = [0u8; 16];
    // Without randomness nothing else here would work either.
    getrandom::fill(&mut bytes).expect("the system's random numbers");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl CourseCopies {
    /// Start empty: what an earlier server left can no longer be downloaded
    /// or opened.
    pub fn new(home: &std::path::Path) -> std::io::Result<Self> {
        let folder = home.join("course-copies");
        match std::fs::remove_dir_all(&folder) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        // Inside the server's own folder, which only this account may read.
        std::fs::create_dir_all(&folder)?;
        Ok(Self {
            folder,
            jobs: Mutex::default(),
            uploads: Mutex::default(),
        })
    }

    /// Remove what has waited long enough.
    fn prune(&self) {
        held(&self.jobs).retain(|_, job| {
            let keep = job.finished.is_none_or(|at| at.elapsed() < KEPT);
            if !keep {
                let _ = std::fs::remove_dir_all(&job.folder);
            }
            keep
        });
        held(&self.uploads).retain(|_, upload| {
            let keep = upload.opening || upload.arrived.elapsed() < KEPT;
            if !keep {
                let _ = std::fs::remove_file(&upload.path);
            }
            keep
        });
    }

    fn job(&self, id: &str) -> Option<CopyJob> {
        held(&self.jobs).get(id).map(|job| job.state.clone())
    }

    fn update(&self, id: &str, change: impl FnOnce(&mut CopyJob)) {
        if let Some(job) = held(&self.jobs).get_mut(id) {
            change(&mut job.state);
            if job.state.status != "saving" {
                job.finished = Some(Instant::now());
            }
        }
    }
}

/// Where a copy's passphrase is kept: under the copy's own id, so it opens
/// that file and no other.
fn account(file: &std::path::Path) -> Option<String> {
    let id = encryption::file_id(file).ok()?;
    Some(format!("course-copy|{id}"))
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/workspaces/{workspace_id}/copies", post(save))
        .route("/api/course-copies/{job_id}", get(status))
        .route("/api/course-copies/{job_id}/file", get(file))
        .route("/api/course-copies/uploads", post(upload))
        .route("/api/course-copies/uploads/{upload_id}/open", post(open))
}

/// A body with an optional `passphrase`.
fn parse(body: &[u8]) -> Result<(Option<String>, Value), Response> {
    let value: Value = serde_json::from_slice(body).map_err(|_| {
        validation(vec![json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })])
    })?;
    let refuse = |message: &str| {
        Err(validation(vec![json!({
            "type": "value_error", "loc": ["body", "passphrase"], "msg": message,
        })]))
    };
    let passphrase = match value.get("passphrase") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if text.is_empty() => return refuse("Enter a passphrase."),
        Some(Value::String(text)) if text.chars().count() > PASSPHRASE_LIMIT => {
            return refuse("Use a shorter passphrase.");
        }
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => return refuse("The passphrase must be text."),
    };
    Ok((passphrase, value))
}

async fn save(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(workspace_id): Path<String>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = course_instructor(&state, &caller, &workspace_id).await {
        return refusal;
    }
    let (passphrase, value) = match parse(&body) {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let remember =
        value["remember"].as_bool().unwrap_or(false) && may_configure_computer(&caller.facts);
    let found = {
        let id = workspace_id.clone();
        blocking(state.clone(), move |s| s.registry.get(&id)).await
    };
    let item = match found {
        Ok(item) => item,
        Err(e @ RegistryError::NotRegistered) => {
            return detail(StatusCode::NOT_FOUND, &e.to_string());
        }
        Err(e) => return unavailable(e),
    };
    if let Some(why) = state.inner.courses.busy(&item.id) {
        return detail(StatusCode::CONFLICT, why.message());
    }
    let copies = &state.inner.copies;
    copies.prune();
    let id = new_id();
    let folder = copies.folder.join(&id);
    let job = {
        let mut jobs = held(&copies.jobs);
        if jobs.values().any(|job| job.state.status == "saving") {
            return detail(
                StatusCode::CONFLICT,
                "Another course copy is being saved. Try again when it finishes.",
            );
        }
        let job = CopyJob {
            id: id.clone(),
            workspace_id: item.id.clone(),
            status: "saving",
            message: "Starting…".into(),
            ..CopyJob::default()
        };
        jobs.insert(
            id.clone(),
            Job {
                state: job.clone(),
                folder: folder.clone(),
                finished: None,
            },
        );
        job
    };
    // A thread of its own, so quitting does not wait for a large course; what
    // it leaves is removed at the next start.
    let doing = state.inner.activities.begin("A course copy is being saved");
    std::thread::spawn(move || {
        let _doing = doing;
        let inner = &state.inner;
        let work = std::panic::AssertUnwindSafe(|| {
            save_now(inner, &id, &item, &folder, passphrase.as_deref(), remember)
        });
        let done = std::panic::catch_unwind(work)
            .unwrap_or_else(|_| Err("The server stopped this work.".into()));
        inner.copies.update(&id, |job| match done {
            Ok(ready) => *job = ready,
            Err(message) => {
                job.status = "failed";
                job.message = message;
            }
        });
    });
    (StatusCode::ACCEPTED, Json(job)).into_response()
}

fn save_now(
    inner: &Inner,
    id: &str,
    item: &RegisteredCourse,
    folder: &std::path::Path,
    passphrase: Option<&str>,
    remember: bool,
) -> Result<CopyJob, String> {
    std::fs::create_dir(folder).map_err(|e| format!("The course copy could not be saved: {e}."))?;
    let step = |message: &str| inner.copies.update(id, |job| job.message = message.into());
    let saved = course_copy::save(&item.path, folder, passphrase, &step).map_err(|e| {
        let _ = std::fs::remove_dir_all(folder);
        e.to_string()
    })?;
    // Files taken away meanwhile would be missing from the copy.
    let same = inner
        .registry
        .get(&item.id)
        .is_ok_and(|now| now.path == item.path && now.available());
    if !same || inner.courses.busy(&item.id).is_some() {
        let _ = std::fs::remove_dir_all(folder);
        return Err(
            "The course was moved or deleted while it was being copied. Save the copy again."
                .into(),
        );
    }
    let mut remember_error = String::new();
    if let (true, Some(passphrase), Some(account)) = (remember, passphrase, account(&saved.path))
        && let Err(e) = inner
            .keys
            .set(&account, "GraderCraft course copy", passphrase)
    {
        remember_error = format!("The passphrase was not remembered: {e}");
    }
    Ok(CopyJob {
        id: id.into(),
        workspace_id: item.id.clone(),
        status: "ready",
        message: "Ready to download.".into(),
        filename: saved
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        size: saved.size,
        encrypted: saved.encrypted,
        missing: saved.missing.len(),
        remember_error,
    })
}

/// A job, for an instructor of its course.
async fn job_for(state: &AppState, caller: &Caller, id: &str) -> Result<CopyJob, Response> {
    let gone = || detail(StatusCode::NOT_FOUND, COPY_GONE);
    let job = state.inner.copies.job(id).ok_or_else(gone)?;
    course_instructor(state, caller, &job.workspace_id).await?;
    Ok(job)
}

async fn status(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(job_id): Path<String>,
) -> Response {
    match job_for(&state, &caller, &job_id).await {
        Ok(job) => Json(job).into_response(),
        Err(refusal) => refusal,
    }
}

async fn file(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(job_id): Path<String>,
) -> Response {
    let job = match job_for(&state, &caller, &job_id).await {
        Ok(job) => job,
        Err(refusal) => return refusal,
    };
    if job.status != "ready" {
        return detail(StatusCode::CONFLICT, "This course copy is not ready yet.");
    }
    let path = state.inner.copies.folder.join(&job.id).join(&job.filename);
    let Ok(file) = tokio::fs::File::open(path).await else {
        return detail(StatusCode::NOT_FOUND, COPY_GONE);
    };
    // Sent as it is read: a copy may be larger than the memory.
    let stream = futures_util::stream::unfold(Some(file), |file| async move {
        let mut file = file?;
        let mut chunk = vec![0u8; 256 * 1024];
        match file.read(&mut chunk).await {
            Ok(0) => None,
            Ok(read) => {
                chunk.truncate(read);
                Some((Ok(Bytes::from(chunk)), Some(file)))
            }
            Err(e) => Some((Err(e), None)),
        }
    });
    (
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (header::CONTENT_LENGTH, job.size.to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename*=utf-8''{}",
                    quote(&job.filename).replace('/', "%2F")
                ),
            ),
        ],
        Body::from_stream(stream),
    )
        .into_response()
}

/// `POST /api/course-copies/uploads?filename=...`: the body is the file
/// itself, written to disk as it arrives.
async fn upload(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Query(query): Query<HashMap<String, String>>,
    body: Body,
) -> Response {
    if !caller.who.is_admin() {
        return session::not_admin(ADMINS_ONLY);
    }
    let name = query
        .get("filename")
        .map(|name| name.replace('\\', "/"))
        .and_then(|name| name.rsplit('/').next().map(str::to_string))
        .unwrap_or_default();
    if !name.ends_with(SUFFIX) || name.chars().count() > 255 {
        return detail(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!("Choose a {SUFFIX} file."),
        );
    }
    let copies = &state.inner.copies;
    copies.prune();
    let id = new_id();
    let path = copies.folder.join(format!("upload-{id}"));
    let mut partial = Partial(Some(path.clone()));
    if let Err((status, message)) = receive(body, &path).await {
        return detail(status, &message);
    }
    let may_remember = may_configure_computer(&caller.facts);
    let looked = {
        let (path, keys) = (path.clone(), state.inner.keys.clone());
        tokio::task::spawn_blocking(move || {
            let locked = encryption::is_encrypted(&path).unwrap_or(false);
            let remembered = locked
                && may_remember
                && account(&path).is_some_and(|a| matches!(keys.get(&a), Ok(Some(_))));
            (locked, remembered)
        })
        .await
    };
    let (locked, remembered) = looked.unwrap_or_default();
    let uploaded = UploadedCopy {
        id: id.clone(),
        filename: name,
        locked,
        remembered,
    };
    held(&copies.uploads).insert(
        id,
        Upload {
            state: uploaded.clone(),
            path,
            arrived: Instant::now(),
            opening: false,
        },
    );
    partial.0 = None;
    Json(uploaded).into_response()
}

/// A file still arriving: removed unless it is kept, also when the browser
/// goes away and this request is dropped halfway.
struct Partial(Option<PathBuf>);

impl Drop for Partial {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

async fn receive(body: Body, path: &std::path::Path) -> Result<(), (StatusCode, String)> {
    let failed = |e: std::io::Error| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            format!("The file could not be kept: {e}. Check that there is free space."),
        )
    };
    let mut file = tokio::fs::File::create_new(path).await.map_err(failed)?;
    let mut stream = body.into_data_stream();
    let mut size = 0;
    while let Some(chunk) = futures_util::StreamExt::next(&mut stream).await {
        let chunk = chunk.map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "The upload was interrupted. Choose the file again.".to_string(),
            )
        })?;
        size += chunk.len() as u64;
        if size > LARGEST_COPY {
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "This file is larger than any course copy can be.".into(),
            ));
        }
        file.write_all(&chunk).await.map_err(failed)?;
    }
    file.flush().await.map_err(failed)
}

async fn open(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(upload_id): Path<String>,
    body: Bytes,
) -> Response {
    if !caller.who.is_admin() {
        return session::not_admin(ADMINS_ONLY);
    }
    let (passphrase, _) = match parse(&body) {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let (path, name, locked) = {
        let mut uploads = held(&state.inner.copies.uploads);
        let Some(upload) = uploads.get_mut(&upload_id) else {
            return detail(StatusCode::NOT_FOUND, UPLOAD_GONE);
        };
        if upload.opening {
            return detail(
                StatusCode::CONFLICT,
                "This course copy is already being opened.",
            );
        }
        upload.opening = true;
        (
            upload.path.clone(),
            upload.state.filename.clone(),
            upload.state.locked,
        )
    };
    let may_remember = may_configure_computer(&caller.facts);
    // Finished even when the browser goes away, so the upload is never left
    // marked as being opened.
    let done = tokio::task::spawn_blocking(move || {
        let inner = &state.inner;
        let passphrase = passphrase.or_else(|| {
            let account = (locked && may_remember).then(|| account(&path))??;
            inner.keys.get(&account).ok()?
        });
        let opened =
            course_copy::open_as_course(&inner.registry, &path, &name, passphrase.as_deref());
        let mut uploads = held(&inner.copies.uploads);
        if opened.is_ok() {
            uploads.remove(&upload_id);
            let _ = std::fs::remove_file(&path);
        } else if let Some(upload) = uploads.get_mut(&upload_id) {
            // Kept, so a mistyped passphrase does not need a new upload.
            upload.opening = false;
        }
        opened
    })
    .await;
    match done {
        Ok(Ok(item)) => (StatusCode::CREATED, Json(WorkspaceSummary::from(item))).into_response(),
        Ok(Err(e @ (CopyError::Io(_) | CopyError::Registry(_)))) => {
            detail(StatusCode::SERVICE_UNAVAILABLE, &e.to_string())
        }
        Ok(Err(e)) => detail(StatusCode::UNPROCESSABLE_ENTITY, &e.to_string()),
        Err(_) => detail(
            StatusCode::SERVICE_UNAVAILABLE,
            "The server stopped this work.",
        ),
    }
}
