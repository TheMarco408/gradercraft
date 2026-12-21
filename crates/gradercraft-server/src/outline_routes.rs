//! An assignment's outline under `/courses/{id}/api`: where each question
//! sits on its template. Rules live in
//! `gradercraft_core::{outline, outline_edit}`; these routes only translate
//! HTTP.

use crate::answer_key_routes::parse_body;
use crate::assignment_routes::{failed, run};
use crate::course_routes::{CourseCaller, KEY_FORBIDDEN, OpenCourse};
use crate::template_routes::{template_failed, work};
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{Path, Query},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gradercraft_core::answer_areas;
use gradercraft_core::outline::{self, AssignmentOutline};
use gradercraft_core::outline_edit::{self, AreaDecision, OutlineUpdate};
use gradercraft_core::scans::jobs::ScanJob;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

pub fn routes() -> Router<crate::AppState> {
    Router::new()
        .route(
            "/api/assignments/{assignment_id}/outline",
            get(get_outline).put(save_outline),
        )
        .route(
            "/api/assignments/{assignment_id}/outline/recut",
            post(recut),
        )
        .route(
            "/api/assignments/{assignment_id}/outline/find-areas",
            post(find_areas),
        )
        .route(
            "/api/assignments/{assignment_id}/outline/area-check",
            post(area_check),
        )
        .route(
            "/api/assignments/{assignment_id}/outline/overlay",
            get(overlay),
        )
}

/// What the outline routes answer with: the outline, or why not. A change
/// that left answers to cut again starts cutting them.
fn outline_response(
    opened: &Arc<OpenCourse>,
    assignment_id: &str,
    made: Result<AssignmentOutline, gradercraft_core::assignments::AssignmentError>,
    status: StatusCode,
    changed: bool,
) -> Response {
    match made {
        Ok(outline) => {
            if changed {
                opened.changed();
                if outline.recut.as_ref().is_some_and(|r| r.remaining > 0) {
                    opened.start(ScanJob::recut(assignment_id));
                }
            }
            (status, Json(outline)).into_response()
        }
        Err(e) => failed(e),
    }
}

/// `GET .../outline?version=`
async fn get_outline(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let version = query.get("version").cloned();
    let (course, id) = (opened.clone(), assignment_id.clone());
    let made =
        run(move || outline::assignment_outline(&course.course, &id, version.as_deref())).await;
    outline_response(&opened, &assignment_id, made, StatusCode::OK, false)
}

/// `PUT .../outline`: save the boxes and questions the teacher drew.
async fn save_outline(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let update: OutlineUpdate = match parse_body(&body) {
        Ok(update) => update,
        Err(response) => return response,
    };
    let (course, id) = (opened.clone(), assignment_id.clone());
    let made = run(move || outline_edit::save_outline(&course.course, &id, &update)).await;
    outline_response(&opened, &assignment_id, made, StatusCode::OK, true)
}

/// `POST .../outline/recut?version=`
async fn recut(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let version = query.get("version").cloned();
    let (course, id) = (opened.clone(), assignment_id.clone());
    let made =
        run(move || outline_edit::retry_recut(&course.course, &id, version.as_deref())).await;
    outline_response(&opened, &assignment_id, made, StatusCode::OK, true)
}

/// `POST .../outline/find-areas?version=`: answers 202 once started.
async fn find_areas(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let version = query.get("version").cloned();
    let (course, id) = (opened.clone(), assignment_id.clone());
    let started = run(move || answer_areas::start(&course.course, &id, version.as_deref())).await;
    let made = started.map(|(outline, job)| {
        if let Some(job) = job {
            opened.start(job);
        }
        outline
    });
    outline_response(&opened, &assignment_id, made, StatusCode::ACCEPTED, true)
}

/// `POST .../outline/area-check`: confirm or skip checking found areas.
async fn area_check(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, assignment_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(KEY_FORBIDDEN) {
        return refusal;
    }
    let decision: AreaDecision = match parse_body(&body) {
        Ok(decision) => decision,
        Err(response) => return response,
    };
    let (course, id) = (opened.clone(), assignment_id.clone());
    let made = run(move || outline_edit::decide_area_check(&course.course, &id, &decision)).await;
    outline_response(&opened, &assignment_id, made, StatusCode::OK, true)
}

/// `GET .../outline/overlay?page=&version=`: a PNG of where students wrote.
async fn overlay(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, assignment_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let page = match query.get("page") {
        None => {
            return validation(vec![json!({
                "type": "missing", "loc": ["query", "page"], "msg": "Field required", "input": null,
            })]);
        }
        Some(text) => match text.trim().parse::<i64>() {
            Err(_) => {
                return validation(vec![json!({
                    "type": "int_parsing", "loc": ["query", "page"],
                    "msg": "Input should be a valid integer, unable to parse string as an integer",
                    "input": text,
                })]);
            }
            Ok(page) if page < 1 => {
                return validation(vec![json!({
                    "type": "greater_than_equal", "loc": ["query", "page"],
                    "msg": "Input should be greater than or equal to 1",
                    "input": text, "ctx": { "ge": 1 },
                })]);
            }
            Ok(page) => page,
        },
    };
    let version = query.get("version").cloned();
    let course = opened.clone();
    let made = work(move || {
        outline_edit::writing_overlay(&course.course, &assignment_id, page, version.as_deref())
    })
    .await;
    match made {
        Ok(png) => {
            let mut response = png.into_response();
            response
                .headers_mut()
                .insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
            response
        }
        Err(e) => template_failed(e),
    }
}
