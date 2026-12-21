use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

use crate::http::ApiError;

// Debug builds read the web app from disk. Release builds embed it.
#[cfg(debug_assertions)]
use rust_embed as _;

#[cfg(not(debug_assertions))]
#[derive(rust_embed::RustEmbed)]
#[folder = "../web/dist"]
struct WebAssets;

#[cfg(not(debug_assertions))]
fn read_asset(path: &str) -> Option<Vec<u8>> {
    WebAssets::get(path).map(|file| file.data.into_owned())
}

#[cfg(debug_assertions)]
fn read_asset(path: &str) -> Option<Vec<u8>> {
    if path.contains("..") {
        return None;
    }
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/dist");
    std::fs::read(dist.join(path)).ok()
}

pub(crate) async fn static_fallback_handler(uri: Uri) -> Response {
    let path = uri.path();
    if path.starts_with("/api/") || path == "/api" {
        return ApiError::not_found("not_found", "API route not found").into_response();
    }
    let path = path.trim_start_matches('/');
    // The build puts a hash of the content in these names, so a file never changes. The rest is
    // asked for again each time, so a new version shows on the next launch.
    let built = path.starts_with("assets/");
    let (name, bytes) = match read_asset(path) {
        Some(bytes) => (path, bytes),
        // An old page asks for a file of its own version: the web page is no answer to that.
        None if built => return StatusCode::NOT_FOUND.into_response(),
        None => match read_asset("index.html") {
            Some(bytes) => ("index.html", bytes),
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    "Web assets not found. Run `npm run build` or use Vite dev server.",
                )
                    .into_response();
            }
        },
    };
    let mime = mime_guess::from_path(name).first_or_octet_stream();
    let cache = if built {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, mime.as_ref()),
            (header::CACHE_CONTROL, cache),
        ],
        bytes,
    )
        .into_response()
}
