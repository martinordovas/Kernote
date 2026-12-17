//! Incremental sync endpoints: pull changes after a cursor and push a batch of
//! optimistic offline mutations.

use axum::extract::State;
use axum::Json;
use kernote_core::{SyncRequest, SyncResponse};
use serde::Deserialize;

use super::{ApiJson, ApiQuery};
use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::sync::{self, RawSyncRequest};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct SyncQuery {
    pub since: Option<i64>,
}

/// Pull every item, rule, notification, and settings change after `since`.
#[utoipa::path(
    get,
    path = "/api/sync",
    tag = "sync",
    security(("bearer_auth" = [])),
    params(("since" = Option<i64>, Query, description = "Last cursor received; omit or pass 0 for a full snapshot")),
    responses(
        (status = 200, description = "Incremental changes since the cursor", body = SyncResponse),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 400, description = "Cursor is ahead of the server; resync from 0", body = kernote_core::ApiError),
        (status = 422, description = "Negative cursor", body = kernote_core::ApiError)
    )
)]
pub async fn pull_sync(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiQuery(query): ApiQuery<SyncQuery>,
) -> AppResult<Json<SyncResponse>> {
    let since = query.since.unwrap_or(0);
    Ok(Json(sync::pull(&state.pool, &auth.id, since).await?))
}

/// Apply offline mutations in order and return their results together with all
/// changes after `since` in a single transaction.
#[utoipa::path(
    post,
    path = "/api/sync",
    tag = "sync",
    security(("bearer_auth" = [])),
    request_body = SyncRequest,
    responses(
        (status = 200, description = "Mutation results plus incremental pull", body = SyncResponse),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 400, description = "Cursor is ahead of the server or malformed JSON request body", body = kernote_core::ApiError),
        (status = 413, description = "Request body exceeds the 16 MiB sync limit", body = kernote_core::ApiError),
        (status = 415, description = "Missing or unsupported Content-Type", body = kernote_core::ApiError),
        (status = 422, description = "Invalid request bounds or request body shape", body = kernote_core::ApiError)
    )
)]
pub async fn push_sync(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(request): ApiJson<RawSyncRequest>,
) -> AppResult<Json<SyncResponse>> {
    let request = request.parse();
    Ok(Json(sync::push(&state.pool, &auth.id, request).await?))
}
