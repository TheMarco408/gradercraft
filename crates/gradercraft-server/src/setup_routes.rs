//! The Setup page, under `/courses/{workspace_id}/`: what works on this
//! computer, and which AI may be used. Rules live in
//! `gradercraft_core::{ai_setup, health}`.
//!
//! A course's instructors can look. Only the person at the computer the
//! server runs on can change anything: the choice decides where student work
//! goes. A key is in a request once and never in an answer.

use crate::AppState;
use crate::course_routes::CourseCaller;
use crate::server_routes::detail;
use crate::session::Caller;
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use gradercraft_core::access::may_configure_computer;
use gradercraft_core::ai_setup::{AiError, AiSetup};
use gradercraft_core::health;
use serde_json::{Value, json};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/setup/health", get(report))
        .route("/api/setup/ai", get(info))
        .route("/api/setup/ai/provider", put(choose))
        .route("/api/setup/ai/handwriting", put(handwriting))
        .route("/api/setup/ai/consent", delete(withdraw))
        .route("/api/setup/ai/services", post(add))
        .route("/api/setup/ai/providers/{name}/test", post(test))
        .route("/api/setup/ai/providers/{name}/key", delete(forget_key))
        .route("/api/setup/ai/providers/{name}", delete(remove))
}

const INSTRUCTORS_ONLY: &str = "Only instructors can open Setup.";
const KEY_LIMIT: usize = 2000;

/// Refuse anyone but an instructor at this computer.
fn configurer(caller: &Caller, course: &CourseCaller) -> Result<(), Response> {
    course.require_instructor(INSTRUCTORS_ONLY)?;
    if may_configure_computer(&caller.facts) {
        Ok(())
    } else {
        Err(detail(
            StatusCode::FORBIDDEN,
            "Change Setup from the computer GraderCraft runs on.",
        ))
    }
}

/// The request's JSON, from someone who may change the setup.
fn asked(caller: &Caller, course: &CourseCaller, body: &[u8]) -> Result<Value, Response> {
    configurer(caller, course)?;
    serde_json::from_slice(body).map_err(|_| {
        validation(vec![json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })])
    })
}

fn missing(field: &str) -> Response {
    validation(vec![json!({
        "type": "missing", "loc": ["body", field], "msg": "Field required",
    })])
}

/// Run AI-setup work off the async threads: it reads files, asks the
/// password store and may wait for a service.
async fn run<T: Send + 'static>(
    state: AppState,
    work: impl FnOnce(&AiSetup) -> Result<T, AiError> + Send + 'static,
) -> Result<T, Response> {
    match tokio::task::spawn_blocking(move || work(&state.inner.ai)).await {
        Ok(Ok(done)) => Ok(done),
        Ok(Err(e @ AiError::NotFound(_))) => Err(detail(StatusCode::NOT_FOUND, &e.to_string())),
        Ok(Err(e @ AiError::Refused(_))) => Err(detail(StatusCode::CONFLICT, &e.to_string())),
        Err(_) => Err(detail(
            StatusCode::SERVICE_UNAVAILABLE,
            "The server stopped this work.",
        )),
    }
}

fn answer<T: serde::Serialize>(done: Result<T, Response>) -> Response {
    done.map_or_else(|refusal| refusal, |value| Json(value).into_response())
}

fn no_content(done: Result<(), Response>) -> Response {
    done.map_or_else(
        |refusal| refusal,
        |()| StatusCode::NO_CONTENT.into_response(),
    )
}

async fn report(
    State(state): State<AppState>,
    Extension(course): Extension<CourseCaller>,
) -> Response {
    if let Err(refusal) = course.require_instructor(INSTRUCTORS_ONLY) {
        return refusal;
    }
    health_report(state).await
}

/// Check this computer and answer with the contract's `HealthReport`. Shared
/// with the Help routes, which serve it outside a course. It checks nobody's
/// role: the caller of this function must do that first.
pub(crate) async fn health_report(state: AppState) -> Response {
    let found = tokio::task::spawn_blocking(move || {
        let inner = &state.inner;
        health::report(&inner.registry, inner.keys.as_ref(), &inner.ai)
    })
    .await;
    match found {
        Ok(found) => Json(found).into_response(),
        Err(_) => detail(
            StatusCode::SERVICE_UNAVAILABLE,
            "The checks stopped before they finished. Check again.",
        ),
    }
}

async fn info(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Extension(course): Extension<CourseCaller>,
) -> Response {
    if let Err(refusal) = course.require_instructor(INSTRUCTORS_ONLY) {
        return refusal;
    }
    let can_configure = may_configure_computer(&caller.facts);
    answer(run(state, move |ai| ai.info(can_configure)).await)
}

async fn choose(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Extension(course): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    let value = match asked(&caller, &course, &body) {
        Ok(value) => value,
        Err(refusal) => return refusal,
    };
    let Some(name) = value["provider"].as_str().map(str::to_string) else {
        return missing("provider");
    };
    let accepted = value["accept_cloud"].as_bool().unwrap_or(false);
    answer(
        run(state, move |ai| {
            ai.choose(&name, accepted)?;
            ai.info(true)
        })
        .await,
    )
}

async fn handwriting(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Extension(course): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    let value = match asked(&caller, &course, &body) {
        Ok(value) => value,
        Err(refusal) => return refusal,
    };
    let Some(local_model) = value["local_model_for_handwriting"].as_bool() else {
        return missing("local_model_for_handwriting");
    };
    answer(
        run(state, move |ai| {
            ai.choose_handwriting(local_model)?;
            ai.info(true)
        })
        .await,
    )
}

async fn withdraw(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Extension(course): Extension<CourseCaller>,
) -> Response {
    if let Err(refusal) = configurer(&caller, &course) {
        return refusal;
    }
    no_content(run(state, AiSetup::withdraw_consent).await)
}

async fn add(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Extension(course): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    let value = match asked(&caller, &course, &body) {
        Ok(value) => value,
        Err(refusal) => return refusal,
    };
    let Some(name) = value["name"].as_str().map(str::to_string) else {
        return missing("name");
    };
    let key = value["key"].as_str().unwrap_or_default().to_string();
    if key.len() > KEY_LIMIT {
        return validation(vec![json!({
            "type": "string_too_long", "loc": ["body", "key"],
            "msg": "This is longer than a key can be.",
        })]);
    }
    answer(run(state, move |ai| ai.add(&name, &key)).await)
}

async fn test(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Extension(course): Extension<CourseCaller>,
    Path((_, name)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let value = match asked(&caller, &course, &body) {
        Ok(value) => value,
        Err(refusal) => return refusal,
    };
    let confirmed = value["confirm_send"].as_bool().unwrap_or(false);
    answer(run(state, move |ai| ai.test(&name, confirmed)).await)
}

async fn forget_key(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Extension(course): Extension<CourseCaller>,
    Path((_, name)): Path<(String, String)>,
) -> Response {
    if let Err(refusal) = configurer(&caller, &course) {
        return refusal;
    }
    no_content(run(state, move |ai| ai.forget_key(&name)).await)
}

async fn remove(
    State(state): State<AppState>,
    Extension(caller): Extension<Caller>,
    Extension(course): Extension<CourseCaller>,
    Path((_, name)): Path<(String, String)>,
) -> Response {
    if let Err(refusal) = configurer(&caller, &course) {
        return refusal;
    }
    no_content(run(state, move |ai| ai.remove(&name)).await)
}
