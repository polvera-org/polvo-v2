use axum::Json;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use crate::http::helpers::load_space_root;
use crate::http::{AppState, authenticate, error_response};
use crate::types::{ApiErrorEnvelope, RetryPolicy};

#[derive(Debug, Deserialize)]
pub struct WikiSearchQuery {
    pub q: String,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    12
}

#[derive(Debug, Deserialize)]
pub struct WikiLinksQuery {
    pub path: String,
}

pub async fn wiki_search_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    Query(query): Query<WikiSearchQuery>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    match state
        .wiki_index
        .search(&space_id, &root.join("wiki"), &query.q, query.limit)
    {
        Ok(res) => (StatusCode::OK, Json(res)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("wiki_search_failed", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn wiki_links_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    Query(query): Query<WikiLinksQuery>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    match state
        .wiki_index
        .get_links(&space_id, &root.join("wiki"), &query.path)
    {
        Ok(res) => (StatusCode::OK, Json(res)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("wiki_links_failed", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn wiki_reindex_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    match state
        .wiki_index
        .reindex_space(&space_id, &root.join("wiki"))
    {
        Ok(summary) => (StatusCode::OK, Json(summary)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("wiki_reindex_failed", e.to_string(), RetryPolicy::Safe),
        ),
    }
}
