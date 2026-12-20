use axum::extract::State;
use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

use crate::http::{AppState, error_response};
use crate::types::{ApiErrorEnvelope, RetryPolicy};

// Debug builds read the web app from disk. Release builds embed it.
#[cfg(debug_assertions)]
use rust_embed as _;

#[cfg(not(debug_assertions))]
#[derive(rust_embed::RustEmbed)]
#[folder = "../web/dist"]
struct WebAssets;

pub(crate) async fn static_fallback_handler(State(state): State<AppState>, uri: Uri) -> Response {
    let path = uri.path();
    if path.starts_with("/api/") || path == "/api" {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new("not_found", "API route not found", RetryPolicy::Never),
        );
    }

    let trimmed = path.trim_start_matches('/');
    serve_static_asset(&state, trimmed)
}

#[cfg(not(debug_assertions))]
fn serve_static_asset(_state: &AppState, path: &str) -> Response {
    let candidate = if path.is_empty() { "index.html" } else { path };
    let file = WebAssets::get(candidate).or_else(|| WebAssets::get("index.html"));
    match file {
        Some(content) => {
            let resolved_name = if WebAssets::get(candidate).is_some() {
                candidate
            } else {
                "index.html"
            };
            let mime = mime_guess::from_path(resolved_name).first_or_octet_stream();
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, mime.as_ref().to_string())],
                content.data.into_owned(),
            )
                .into_response()
        }
        None => (StatusCode::NOT_FOUND, "index.html not embedded").into_response(),
    }
}

#[cfg(debug_assertions)]
fn serve_static_asset(state: &AppState, path: &str) -> Response {
    let candidate = if path.is_empty() { "index.html" } else { path };
    if candidate.contains("..") {
        return (StatusCode::BAD_REQUEST, "invalid path").into_response();
    }
    let full = state.web_dist_dir.join(candidate);
    let target = if full.is_file() {
        full
    } else {
        state.web_dist_dir.join("index.html")
    };
    match std::fs::read(&target) {
        Ok(bytes) => {
            let mime = mime_guess::from_path(&target).first_or_octet_stream();
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, mime.as_ref().to_string())],
                bytes,
            )
                .into_response()
        }
        Err(_) => (
            StatusCode::NOT_FOUND,
            "Web assets not found. Run `npm run build` or use Vite dev server.",
        )
            .into_response(),
    }
}
