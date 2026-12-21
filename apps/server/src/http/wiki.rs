use axum::Json;
use axum::extract::{Query, State};
use serde::Deserialize;

use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{
    WikiGraphResponse, WikiIndexSummary, WikiLinksResponse, WikiSearchResponse, WikiSearchSetup,
};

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
    space: Space,
    Query(query): Query<WikiSearchQuery>,
) -> ApiResult<WikiSearchResponse> {
    blocking(move || {
        let found = state
            .wiki_index
            .search(&space.id, &space.root.join("wiki"), &query.q, query.limit)
            .map_err(|e| ApiError::failed("wiki_search_failed", e))?;
        Ok(found)
    })
    .await
    .map(Json)
}

pub async fn wiki_links_handler(
    State(state): State<AppState>,
    space: Space,
    Query(query): Query<WikiLinksQuery>,
) -> ApiResult<WikiLinksResponse> {
    blocking(move || {
        let links = state
            .wiki_index
            .get_links(&space.id, &space.root.join("wiki"), &query.path)
            .map_err(|e| ApiError::failed("wiki_links_failed", e))?;
        Ok(links)
    })
    .await
    .map(Json)
}

pub async fn wiki_graph_handler(
    State(state): State<AppState>,
    space: Space,
) -> ApiResult<WikiGraphResponse> {
    blocking(move || {
        let graph = state
            .wiki_index
            .graph(&space.id, &space.root.join("wiki"))
            .map_err(|e| ApiError::failed("wiki_graph_failed", e))?;
        Ok(graph)
    })
    .await
    .map(Json)
}

pub async fn wiki_reindex_handler(
    State(state): State<AppState>,
    space: Space,
) -> ApiResult<WikiIndexSummary> {
    blocking(move || {
        let summary = state
            .wiki_index
            .reindex_space(&space.id, &space.root.join("wiki"))
            .map_err(|e| ApiError::failed("wiki_reindex_failed", e))?;
        Ok(summary)
    })
    .await
    .map(Json)
}

/// Whether this Polvo has qmd, the semantic search, and how its install goes.
pub async fn wiki_search_setup_handler(State(state): State<AppState>) -> Json<WikiSearchSetup> {
    Json(state.wiki_index.qmd().setup())
}

/// Start the install of qmd with its search model.
pub async fn wiki_search_install_handler(State(state): State<AppState>) -> Json<WikiSearchSetup> {
    state.wiki_index.qmd().install();
    Json(state.wiki_index.qmd().setup())
}
