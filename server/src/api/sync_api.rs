use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use read_core::sync::{SyncPayload, SyncPullResponse};
use serde::{Deserialize, Serialize};

use crate::db::PushStats;
use crate::scanner::now_millis;

use super::AppState;

#[derive(Deserialize)]
pub(super) struct PullQuery {
    since: Option<i64>,
}

pub(super) async fn pull_sync(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PullQuery>,
) -> Result<impl IntoResponse, StatusCode> {
    let db = state.db.clone();
    let since = query.since.unwrap_or(0);
    let payload = tokio::task::spawn_blocking(move || db.pull_sync(since))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(SyncPullResponse {
        server_time: now_millis(),
        progress: payload.progress,
        annotations: payload.annotations,
        shelves: payload.shelves,
        shelf_folders: payload.shelf_folders,
        shelf_items: payload.shelf_items,
        replace_rules: payload.replace_rules,
        reading_sessions: payload.reading_sessions,
    }))
}

#[derive(Serialize)]
struct PushResponse {
    server_time: i64,
    #[serde(flatten)]
    stats: PushStats,
}

pub(super) async fn push_sync(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SyncPayload>,
) -> Result<impl IntoResponse, StatusCode> {
    let db = state.db.clone();
    let stats = tokio::task::spawn_blocking(move || db.push_sync(&payload))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(PushResponse {
        server_time: now_millis(),
        stats,
    }))
}
