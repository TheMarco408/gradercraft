//! The built web app, embedded in the executable at build time.
//!
//! Paths under `/api`, `/auth` and `/assets` belong to the server: an unknown
//! one is a 404, never the app page. Any other path gets `index.html`, so
//! the app's own router can show the page.

use crate::{AppState, server_routes::detail};
use axum::{
    Router,
    body::Body,
    http::{StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../web/dist/"]
#[allow_missing = true]
struct WebDist;

const RESERVED: &[&str] = &["api", "auth", "assets"];

pub fn routes() -> Router<AppState> {
    Router::new().fallback(serve)
}

async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let first = path.split('/').next().unwrap_or("");
    if first == "assets"
        && let Some(file) = WebDist::get(path)
    {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        return (
            [
                (header::CONTENT_TYPE, mime.as_ref().to_string()),
                // Vite puts a content hash in every asset's name.
                (
                    header::CACHE_CONTROL,
                    "public, max-age=31536000, immutable".to_string(),
                ),
            ],
            Body::from(file.data.into_owned()),
        )
            .into_response();
    }
    if RESERVED.contains(&first) {
        return detail(StatusCode::NOT_FOUND, "Not Found");
    }
    if let Some(file) = WebDist::get(path).filter(|_| !path.is_empty() && path != "index.html") {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        return (
            [(header::CONTENT_TYPE, mime.as_ref().to_string())],
            Body::from(file.data.into_owned()),
        )
            .into_response();
    }
    index_page()
}

/// Whether `path` is one of the built web app's own files (scripts, styles,
/// icons), which hold no course data: the sign-in page needs them before
/// anyone is signed in. `index.html` is not one.
pub fn is_public_file(path: &str) -> bool {
    let path = path.trim_start_matches('/');
    !path.is_empty() && path != "index.html" && WebDist::get(path).is_some()
}

/// The app's page for a path it routes itself.
pub async fn index() -> Response {
    index_page()
}

/// `index.html`, or a page saying the web app was not built.
pub fn index_page() -> Response {
    match WebDist::get("index.html") {
        Some(index) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8".to_string()),
                (header::CACHE_CONTROL, "no-cache".to_string()),
            ],
            Body::from(index.data.into_owned()),
        )
            .into_response(),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            Html(
                "<html lang='en'><title>GraderCraft</title>\
                 <h1>The web app has not been built</h1>\
                 <p>From the <code>gradercraft</code> folder, run <code>npm --prefix web ci</code>, \
                 then <code>npm --prefix web run build</code>, then build GraderCraft again.</p></html>",
            ),
        )
            .into_response(),
    }
}
