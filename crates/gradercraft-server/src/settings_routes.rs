//! A course's settings and assignment styles under `/courses/{id}/api/`
//!: `course/checks`, `course/points` and `assignment-styles`.
//! Rules live in `gradercraft_core::course_checks` and `styles`; these
//! routes only translate HTTP.
//!
//! `POST /api/assignment-styles/pages` keeps the first page of an uploaded
//! blank assignment; `.../preview` draws a style that is not saved yet.
//!
//! Everyone who can open the course reads; only instructors change.

use crate::AppState;
use crate::assignment_routes;
use crate::course_routes::{CourseCaller, OpenCourse, course_error};
use crate::server_routes::detail;
use crate::workspace_routes::validation;
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use gradercraft_core::course::{self, CourseError};
use gradercraft_core::course_checks as settings;
use gradercraft_core::course_checks::{
    ANSWER_AREAS, CHECK_ANSWER_AREAS, CHECK_SPLITS, ChecksUpdate, PointsUpdate, SettingsError,
    choices_text,
};
use gradercraft_core::styles::{
    self, ANSWER_SPACES, AnswerBoxes, BuiltHeader, FONT_FAMILIES, HeaderRow, LABEL_FORMATS,
    MAX_STYLE_FILE_BYTES, NAME_ID_LAYOUTS, NUMBER_FORMATS, NewStyle, POSITIONS, PageFooter,
    ROW_KINDS, StoredStyle, StyleBox, StyleError, StyleUpdate,
};
use serde_json::{Map, Value, json};
use std::sync::Arc;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/course/checks", get(get_checks).patch(patch_checks))
        .route("/api/course/points", get(get_points).patch(patch_points))
        .route(
            "/api/assignment-styles",
            get(list_styles).post(create_style),
        )
        .route("/api/assignment-styles/starter-header", get(starter_header))
        .route(
            "/api/assignment-styles/pages",
            post(upload_page).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/api/assignment-styles/preview",
            post(preview_style).layer(DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route(
            "/api/assignment-styles/import",
            post(import_style).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/api/assignment-styles/{style_id}",
            put(update_style).delete(delete_style),
        )
        .route(
            "/api/assignment-styles/{style_id}/export",
            get(export_style),
        )
}

// Who may change

const CHECKS_FORBIDDEN: &str = "Only instructors can change the course checks.";
const STYLES_FORBIDDEN: &str = "Only instructors can change assignment styles.";

// Request bodies, checked field by field, with the 422 body the web app
// reads.

/// Collects what is wrong with a request body, as FastAPI would list it.
#[derive(Default)]
struct Issues(Vec<Value>);

type Loc = Vec<Value>;

fn at(loc: &[Value], key: &str) -> Loc {
    let mut next = loc.to_vec();
    next.push(json!(key));
    next
}

impl Issues {
    fn add(
        &mut self,
        kind: &str,
        loc: Loc,
        msg: impl Into<String>,
        input: &Value,
        ctx: Option<Value>,
    ) {
        let mut issue = json!({"type": kind, "loc": loc, "msg": msg.into(), "input": input});
        if let Some(ctx) = ctx {
            issue["ctx"] = ctx;
        }
        self.0.push(issue);
    }

    fn missing(&mut self, loc: Loc, parent: &Value) {
        self.add("missing", loc, "Field required", parent, None);
    }

    fn not_object(&mut self, loc: Loc, input: &Value) {
        self.add(
            "model_attributes_type",
            loc,
            "Input should be a valid dictionary or object to extract fields from",
            input,
            None,
        );
    }

    /// A string field. `None` when missing (required) or wrong.
    fn string(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        loc: &[Value],
        max: Option<usize>,
    ) -> Option<String> {
        let place = at(loc, key);
        match obj.get(key) {
            Some(Value::String(text)) => {
                if let Some(max) = max
                    && text.chars().count() > max
                {
                    self.add(
                        "string_too_long",
                        place,
                        format!("String should have at most {max} characters"),
                        &obj[key],
                        Some(json!({"max_length": max})),
                    );
                    return None;
                }
                Some(text.clone())
            }
            Some(other) => {
                self.add(
                    "string_type",
                    place,
                    "Input should be a valid string",
                    other,
                    None,
                );
                None
            }
            None => {
                self.missing(place, &Value::Object(obj.clone()));
                None
            }
        }
    }

    fn string_or(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        loc: &[Value],
        max: usize,
        default: &str,
    ) -> String {
        if obj.contains_key(key) {
            self.string(obj, key, loc, Some(max)).unwrap_or_default()
        } else {
            default.to_string()
        }
    }

    /// One of `allowed`; `None` when left out or wrong. A wrong value is
    /// reported.
    fn choice(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        loc: &[Value],
        allowed: &[&str],
    ) -> Option<String> {
        let value = obj.get(key)?;
        match value.as_str() {
            Some(text) if allowed.contains(&text) => Some(text.to_string()),
            _ => {
                let expected = choices_text(allowed);
                self.add(
                    "literal_error",
                    at(loc, key),
                    format!("Input should be {expected}"),
                    value,
                    Some(json!({"expected": expected})),
                );
                None
            }
        }
    }

    fn choice_or(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        loc: &[Value],
        allowed: &[&str],
        default: &str,
    ) -> String {
        self.choice(obj, key, loc, allowed)
            .unwrap_or_else(|| default.to_string())
    }

    fn number(&mut self, value: &Value, loc: Loc) -> Option<f64> {
        match value {
            Value::Number(n) => n.as_f64(),
            other => {
                self.add(
                    "float_type",
                    loc,
                    "Input should be a valid number",
                    other,
                    None,
                );
                None
            }
        }
    }

    fn boolean_or(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        loc: &[Value],
        default: bool,
    ) -> bool {
        match obj.get(key) {
            None => default,
            Some(Value::Bool(b)) => *b,
            Some(other) => {
                self.add(
                    "bool_type",
                    at(loc, key),
                    "Input should be a valid boolean",
                    other,
                    None,
                );
                default
            }
        }
    }

    fn style_box(&mut self, value: &Value, loc: Loc) -> Option<StyleBox> {
        let Some(obj) = value.as_object() else {
            self.not_object(loc, value);
            return None;
        };
        let mut get = |key: &str| match obj.get(key) {
            Some(v) => self.number(v, at(&loc, key)),
            None => {
                self.missing(at(&loc, key), value);
                None
            }
        };
        let (x, y, width, height) = (get("x"), get("y"), get("width"), get("height"));
        Some(StyleBox {
            x: x?,
            y: y?,
            width: width?,
            height: height?,
        })
    }

    /// A box that may be left out or `null`.
    fn optional_box(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        loc: &[Value],
    ) -> Option<StyleBox> {
        match obj.get(key) {
            None | Some(Value::Null) => None,
            Some(value) => self.style_box(value, at(loc, key)),
        }
    }

    fn answer_boxes(&mut self, value: &Value, loc: Loc) -> AnswerBoxes {
        let Some(obj) = value.as_object() else {
            self.not_object(loc, value);
            return AnswerBoxes::default();
        };
        AnswerBoxes {
            label: self.choice_or(obj, "label", &loc, LABEL_FORMATS, "standard"),
            space: self.choice_or(obj, "space", &loc, ANSWER_SPACES, "blank"),
            border: self.boolean_or(obj, "border", &loc, false),
        }
    }

    fn header_row(&mut self, value: &Value, loc: Loc) -> HeaderRow {
        let defaults = HeaderRow::default();
        let Some(obj) = value.as_object() else {
            self.not_object(loc, value);
            return defaults;
        };
        let size = match obj.get("size") {
            None => defaults.size,
            Some(v) => self.number(v, at(&loc, "size")).unwrap_or(defaults.size),
        };
        HeaderRow {
            kind: self.choice_or(obj, "kind", &loc, ROW_KINDS, "text"),
            left: self.string_or(obj, "left", &loc, 400, ""),
            center: self.string_or(obj, "center", &loc, 400, ""),
            right: self.string_or(obj, "right", &loc, 400, ""),
            size,
            layout: self.choice_or(obj, "layout", &loc, NAME_ID_LAYOUTS, "stacked"),
            name_label: self.string_or(obj, "name_label", &loc, 60, "Name"),
            id_label: self.string_or(obj, "id_label", &loc, 60, "Student ID"),
            student_id: self.boolean_or(obj, "student_id", &loc, true),
        }
    }

    fn built_header(&mut self, value: &Value, loc: Loc) -> Option<BuiltHeader> {
        let Some(obj) = value.as_object() else {
            self.not_object(loc, value);
            return None;
        };
        let rows_loc = at(&loc, "rows");
        let rows = match obj.get("rows") {
            None => {
                self.missing(rows_loc, value);
                Vec::new()
            }
            Some(Value::Array(items)) => {
                if items.len() > 40 {
                    self.add(
                        "too_long",
                        rows_loc,
                        format!("List should have at most 40 items after validation, not {}", items.len()),
                        &obj["rows"],
                        Some(json!({"field_type": "List", "max_length": 40, "actual_length": items.len()})),
                    );
                    Vec::new()
                } else {
                    items
                        .iter()
                        .enumerate()
                        .map(|(i, row)| {
                            let mut place = rows_loc.clone();
                            place.push(json!(i));
                            self.header_row(row, place)
                        })
                        .collect()
                }
            }
            Some(other) => {
                self.add(
                    "list_type",
                    rows_loc,
                    "Input should be a valid list",
                    other,
                    None,
                );
                Vec::new()
            }
        };
        let footer = match obj.get("footer") {
            None => PageFooter::default(),
            Some(footer) => self.footer(footer, at(&loc, "footer")),
        };
        Some(BuiltHeader { rows, footer })
    }

    fn footer(&mut self, value: &Value, loc: Loc) -> PageFooter {
        let Some(obj) = value.as_object() else {
            self.not_object(loc, value);
            return PageFooter::default();
        };
        PageFooter {
            numbers: self.choice_or(obj, "numbers", &loc, NUMBER_FORMATS, "page_of"),
            position: self.choice_or(obj, "position", &loc, POSITIONS, "center"),
            text: self.string_or(obj, "text", &loc, 200, ""),
        }
    }

    /// `built_header`, which may be left out (`None`) or `null`
    /// (`Some(None)`).
    fn optional_built_header(
        &mut self,
        obj: &Map<String, Value>,
        loc: &[Value],
    ) -> Option<Option<BuiltHeader>> {
        match obj.get("built_header") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(value) => Some(self.built_header(value, at(loc, "built_header"))),
        }
    }

    fn finish<T>(self, value: T) -> Result<T, Response> {
        if self.0.is_empty() {
            Ok(value)
        } else {
            Err(validation(self.0))
        }
    }
}

/// The JSON object a request body holds, or the 422 for a body that is not.
fn object_body(body: &[u8]) -> Result<Map<String, Value>, Response> {
    let value: Value = serde_json::from_slice(body).map_err(|_| {
        validation(vec![json!({
            "type": "json_invalid", "loc": ["body", 0], "msg": "JSON decode error",
        })])
    })?;
    match value {
        Value::Object(map) => Ok(map),
        other => {
            let mut issues = Issues::default();
            issues.not_object(vec![json!("body")], &other);
            Err(validation(issues.0))
        }
    }
}

fn body_loc() -> Loc {
    vec![json!("body")]
}

// Course checks and points

async fn get_checks(Extension(opened): Extension<Arc<OpenCourse>>) -> Response {
    match run(move || settings::checks(&opened.course)).await {
        Ok(checks) => Json(checks).into_response(),
        Err(e) => settings_failed(e),
    }
}

async fn patch_checks(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(CHECKS_FORBIDDEN) {
        return refusal;
    }
    let update = match checks_update(&body) {
        Ok(update) => update,
        Err(response) => return response,
    };
    let course = opened.clone();
    match run(move || settings::set_checks(&course.course, &update)).await {
        Ok(checks) => {
            opened.changed();
            Json(checks).into_response()
        }
        Err(e) => settings_failed(e),
    }
}

/// Only the fields given change; `null` counts as not given.
fn checks_update(body: &[u8]) -> Result<ChecksUpdate, Response> {
    let obj = object_body(body)?;
    let mut issues = Issues::default();
    let loc = body_loc();
    let mut pick = |key: &str, allowed: &[&str]| match obj.get(key) {
        None | Some(Value::Null) => None,
        Some(_) => issues.choice(&obj, key, &loc, allowed),
    };
    let update = ChecksUpdate {
        answer_areas: pick("answer_areas", ANSWER_AREAS),
        check_answer_areas: pick("check_answer_areas", CHECK_ANSWER_AREAS),
        check_splits: pick("check_splits", CHECK_SPLITS),
    };
    issues.finish(update)
}

async fn get_points(Extension(opened): Extension<Arc<OpenCourse>>) -> Response {
    match run(move || settings::points(&opened.course)).await {
        Ok(points) => Json(points).into_response(),
        Err(e) => settings_failed(e),
    }
}

async fn patch_points(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(CHECKS_FORBIDDEN) {
        return refusal;
    }
    let update = match points_update(&body) {
        Ok(update) => update,
        Err(response) => return response,
    };
    let course = opened.clone();
    match run(move || settings::set_points(&course.course, &update)).await {
        Ok(points) => {
            opened.changed();
            Json(points).into_response()
        }
        Err(e) => settings_failed(e),
    }
}

/// Only the fields sent change; `null` is sent (and clears the usual total).
fn points_update(body: &[u8]) -> Result<PointsUpdate, Response> {
    let obj = object_body(body)?;
    let mut issues = Issues::default();
    let mut field = |key: &str| -> Option<Option<f64>> {
        match obj.get(key)? {
            Value::Null => Some(None),
            other => issues
                .number(other, vec![json!("body"), json!(key)])
                .map(Some),
        }
    };
    let update = PointsUpdate {
        default_points: field("default_points"),
        partial_fraction: field("partial_fraction"),
        target_total: field("target_total"),
    };
    issues.finish(update)
}

fn settings_failed(e: SettingsError) -> Response {
    match e {
        SettingsError::Invalid(message) => detail(StatusCode::UNPROCESSABLE_ENTITY, &message),
        SettingsError::Course(e) => course_error(e),
    }
}

// Assignment styles

fn style_box_json(area: Option<StyleBox>) -> Value {
    area.map_or(
        Value::Null,
        |b| json!({"x": b.x, "y": b.y, "width": b.width, "height": b.height}),
    )
}

fn built_header_json(header: &BuiltHeader) -> Value {
    let rows: Vec<Value> = header
        .rows
        .iter()
        .map(|r| {
            json!({
                "kind": r.kind, "left": r.left, "center": r.center, "right": r.right,
                "size": r.size, "layout": r.layout, "name_label": r.name_label,
                "id_label": r.id_label, "student_id": r.student_id,
            })
        })
        .collect();
    json!({
        "rows": rows,
        "footer": {
            "numbers": header.footer.numbers, "position": header.footer.position,
            "text": header.footer.text,
        },
    })
}

/// The contract's `AssignmentStyleInfo`.
fn style_info(stored: &StoredStyle) -> Value {
    let style = &stored.style;
    json!({
        "id": stored.id,
        "name": style.name,
        "page_size": [style.page_size.0, style.page_size.1],
        "page_url": course::asset_url(Some(&stored.source)),
        "header": style_box_json(style.header),
        "name_field": style_box_json(style.name_field),
        "student_id_field": style_box_json(style.student_id_field),
        "title": style_box_json(style.title),
        "boxes": {
            "label": style.boxes.label, "space": style.boxes.space, "border": style.boxes.border,
        },
        "built_header": style.built.as_ref().map(built_header_json),
        "font": style.font,
    })
}

/// A style error in the shape the web app reads.
fn style_failed(e: StyleError) -> Response {
    match e {
        StyleError::Invalid(message) => detail(StatusCode::UNPROCESSABLE_ENTITY, &message),
        StyleError::NotFound(message) => detail(StatusCode::NOT_FOUND, &message),
        StyleError::Conflict(message) => detail(StatusCode::CONFLICT, &message),
        StyleError::Parse(error) => {
            assignment_routes::failed(gradercraft_core::assignments::AssignmentError::Parse(error))
        }
        StyleError::Failed(message) => detail(StatusCode::INTERNAL_SERVER_ERROR, &message),
        StyleError::Course(e) => course_error(e),
        StyleError::Io(_) => detail(
            StatusCode::SERVICE_UNAVAILABLE,
            "The GraderCraft server is not allowed to write the course folder, so this change did not go through. The account that started it needs write access to the whole course folder.",
        ),
    }
}

/// Run course work off the async threads: it reads and writes files.
async fn run<T: Send + 'static, E: From<CourseError> + Send + 'static>(
    work: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> Result<T, E> {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        Err(e) => Err(CourseError::Corrupt(format!("The server stopped this work: {e}")).into()),
    }
}

async fn list_styles(Extension(opened): Extension<Arc<OpenCourse>>) -> Response {
    match run(move || styles::list(&opened.course)).await {
        Ok(found) => Json(found.iter().map(style_info).collect::<Vec<_>>()).into_response(),
        Err(e) => style_failed(e),
    }
}

async fn starter_header() -> Response {
    Json(built_header_json(&BuiltHeader::starter())).into_response()
}

/// `POST .../assignment-styles`: save a style, with or without its own
/// blank assignment's header.
async fn create_style(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(STYLES_FORBIDDEN) {
        return refusal;
    }
    let request = match new_style(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let course = opened.clone();
    match run(move || styles::create(&course.course, request)).await {
        Ok(stored) => {
            opened.changed();
            (StatusCode::CREATED, Json(style_info(&stored))).into_response()
        }
        Err(e) => style_failed(e),
    }
}

/// The contract's `NewAssignmentStyle`.
fn new_style(body: &[u8]) -> Result<NewStyle, Response> {
    let obj = object_body(body)?;
    let mut issues = Issues::default();
    let name = issues.string(&obj, "name", &body_loc(), Some(200));
    let request = style_fields(&obj, name, &mut issues);
    issues.finish(request)
}

/// Everything of a new style but its name.
fn style_fields(obj: &Map<String, Value>, name: Option<String>, issues: &mut Issues) -> NewStyle {
    let loc = body_loc();
    let page = match obj.get("page") {
        None | Some(Value::Null) => None,
        Some(_) => issues.string(obj, "page", &loc, None),
    };
    let boxes = match obj.get("boxes") {
        None => AnswerBoxes::default(),
        Some(v) => issues.answer_boxes(v, at(&loc, "boxes")),
    };
    NewStyle {
        name: name.unwrap_or_default(),
        page,
        header: issues.optional_box(obj, "header", &loc),
        name_field: issues.optional_box(obj, "name_field", &loc),
        student_id_field: issues.optional_box(obj, "student_id_field", &loc),
        title: issues.optional_box(obj, "title", &loc),
        boxes,
        built: issues.optional_built_header(obj, &loc).flatten(),
        font: issues.choice_or(obj, "font", &loc, FONT_FAMILIES, "serif"),
    }
}

/// `PUT .../assignment-styles/{id}`: rename a style and change its answer
/// boxes, font and built header; a header copied from a blank assignment
/// stays.
async fn update_style(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, style_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refusal) = caller.require_instructor(STYLES_FORBIDDEN) {
        return refusal;
    }
    let change = match style_update(&body) {
        Ok(change) => change,
        Err(response) => return response,
    };
    let course = opened.clone();
    match run(move || styles::update(&course.course, &style_id, change)).await {
        Ok(stored) => {
            opened.changed();
            Json(style_info(&stored)).into_response()
        }
        Err(e) => style_failed(e),
    }
}

/// The contract's `AssignmentStyleUpdate`.
fn style_update(body: &[u8]) -> Result<StyleUpdate, Response> {
    let obj = object_body(body)?;
    let mut issues = Issues::default();
    let loc = body_loc();
    let name = issues.string(&obj, "name", &loc, Some(200));
    let boxes = match obj.get("boxes") {
        Some(v) => issues.answer_boxes(v, at(&loc, "boxes")),
        None => {
            issues.missing(at(&loc, "boxes"), &Value::Object(obj.clone()));
            AnswerBoxes::default()
        }
    };
    let font = match obj.get("font") {
        None | Some(Value::Null) => None,
        Some(_) => issues.choice(&obj, "font", &loc, FONT_FAMILIES),
    };
    let change = StyleUpdate {
        name: name.unwrap_or_default(),
        boxes,
        built: issues.optional_built_header(&obj, &loc),
        font,
    };
    issues.finish(change)
}

async fn delete_style(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    Path((_, style_id)): Path<(String, String)>,
) -> Response {
    if let Err(refusal) = caller.require_instructor(STYLES_FORBIDDEN) {
        return refusal;
    }
    let course = opened.clone();
    match run(move || styles::delete(&course.course, &style_id)).await {
        Ok(()) => {
            opened.changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => style_failed(e),
    }
}

/// `GET .../{id}/export`: the style as a file to import into another course.
async fn export_style(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Path((_, style_id)): Path<(String, String)>,
) -> Response {
    let made = run(move || {
        let stored = styles::get(&opened.course, &style_id)?;
        let content = styles::export(&opened.course, &stored)?;
        Ok::<_, StyleError>((styles::download_name(&stored.style.name), content))
    })
    .await;
    match made {
        Ok((filename, content)) => {
            let disposition = format!("attachment; filename*=UTF-8''{}", quote(&filename));
            let mut response = (StatusCode::OK, content).into_response();
            let headers = response.headers_mut();
            headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );
            if let Ok(value) = HeaderValue::from_str(&disposition) {
                headers.insert(header::CONTENT_DISPOSITION, value);
            }
            response
        }
        Err(e) => style_failed(e),
    }
}

/// `text` percent-encoded for a URL or header: everything but letters, digits and
/// `_.-~/` is written as `%XX`.
pub(crate) fn quote(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"_.-~/".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `POST .../import`: the body is a style file exported from a course.
async fn import_style(
    Extension(opened): Extension<Arc<OpenCourse>>,
    Extension(caller): Extension<CourseCaller>,
    body: Body,
) -> Response {
    if let Err(refusal) = caller.require_instructor(STYLES_FORBIDDEN) {
        return refusal;
    }
    let content = match axum::body::to_bytes(body, MAX_STYLE_FILE_BYTES).await {
        Ok(content) => content,
        Err(_) => {
            return detail(
                StatusCode::PAYLOAD_TOO_LARGE,
                "This assignment style file is too large.",
            );
        }
    };
    let course = opened.clone();
    match run(move || styles::import(&course.course, &content)).await {
        Ok(stored) => {
            opened.changed();
            (StatusCode::CREATED, Json(style_info(&stored))).into_response()
        }
        Err(e) => style_failed(e),
    }
}

// Blank assignments and previews

/// The most a blank assignment upload may be (`MAX_TEMPLATE_BYTES`).
const MAX_TEMPLATE_BYTES: usize = 50 * 1024 * 1024;
/// The most characters of answer key a preview may bring.
const MAX_PREVIEW_KEY: usize = 2_000_000;

/// `POST .../assignment-styles/pages`: the body is the teacher's blank
/// assignment as a PDF. Its first page is kept as a course asset and shown
/// for marking the header, title, name and ID.
async fn upload_page(
    Extension(caller): Extension<CourseCaller>,
    Extension(opened): Extension<Arc<OpenCourse>>,
    body: Body,
) -> Response {
    if let Err(refusal) = caller.require_instructor(STYLES_FORBIDDEN) {
        return refusal;
    }
    let content = match axum::body::to_bytes(body, MAX_TEMPLATE_BYTES).await {
        Ok(content) => content,
        Err(_) => {
            return detail(
                StatusCode::PAYLOAD_TOO_LARGE,
                "The blank assignment can be at most 50 MB.",
            );
        }
    };
    let course = opened.clone();
    let kept = run(move || {
        let (page, size) = styles::extract_style_page(&content)?;
        let stored = styles::add_pdf_asset(&course.course, &page)?;
        Ok::<_, StyleError>((stored, size))
    })
    .await;
    match kept {
        Ok((stored, size)) => {
            opened.changed();
            let name = stored.rsplit('/').next().unwrap_or(&stored);
            (
                StatusCode::CREATED,
                Json(json!({
                    "page": name,
                    "page_size": [size.0, size.1],
                    "page_url": course::asset_url(Some(&stored)).unwrap_or_default(),
                })),
            )
                .into_response()
        }
        Err(e) => style_failed(e),
    }
}

/// `POST .../assignment-styles/preview`: draw a style that is not saved yet,
/// on a sample or the given answer key (the contract's `StylePreview`).
async fn preview_style(Extension(opened): Extension<Arc<OpenCourse>>, body: Bytes) -> Response {
    let (request, markdown, version) = match style_preview(&body) {
        Ok(parts) => parts,
        Err(response) => return response,
    };
    let course = opened.clone();
    let drawn = run(move || {
        styles::preview(
            &course.course,
            request,
            markdown.as_deref(),
            version.as_deref(),
        )
    })
    .await;
    match drawn {
        Ok(pdf) => {
            let mut response = (StatusCode::OK, pdf).into_response();
            let headers = response.headers_mut();
            headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/pdf"),
            );
            headers.insert(
                header::CONTENT_DISPOSITION,
                HeaderValue::from_static("inline; filename=\"assignment.pdf\""),
            );
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response
        }
        Err(e) => style_failed(e),
    }
}

type PreviewRequest = (NewStyle, Option<String>, Option<String>);

fn style_preview(body: &[u8]) -> Result<PreviewRequest, Response> {
    let obj = object_body(body)?;
    let mut issues = Issues::default();
    let loc = body_loc();
    let name = issues.string_or(&obj, "name", &loc, 200, "Preview");
    let request = style_fields(&obj, Some(name), &mut issues);
    let mut optional = |key: &str, max: Option<usize>| match obj.get(key) {
        None | Some(Value::Null) => None,
        Some(_) => issues.string(&obj, key, &loc, max),
    };
    let markdown = optional("qa_markdown", Some(MAX_PREVIEW_KEY));
    let version = optional("version", None);
    issues.finish((request, markdown, version))
}
