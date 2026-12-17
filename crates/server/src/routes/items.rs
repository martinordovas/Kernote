//! REST CRUD for unified items. Offline clients should normally use `/api/sync`,
//! which adds optimistic concurrency and batches mutations; these endpoints are
//! convenient for scripts and curl.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use kernote_core::{new_id, validate_uuid, Item, ItemStatus, ItemWrite};
use serde::Deserialize;

use super::{ApiJson, ApiQuery};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::repo;
use crate::sync::{self, WriteOutcome};
use crate::util::now_utc;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct ListItemsQuery {
    pub archived: Option<bool>,
    pub status: Option<ItemStatus>,
    pub label: Option<String>,
}

/// List non-deleted items, pinned first then most recently updated. Optional
/// filters are applied case-insensitively for labels.
#[utoipa::path(
    get,
    path = "/api/items",
    tag = "items",
    security(("bearer_auth" = [])),
    params(
        ("archived" = Option<bool>, Query, description = "Filter by archived flag"),
        ("status" = Option<ItemStatus>, Query, description = "Filter by status"),
        ("label" = Option<String>, Query, description = "Filter by label (case-insensitive)")
    ),
    responses(
        (status = 200, description = "Items ordered pinned first, then by updated_at descending", body = Vec<Item>),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 400, description = "Invalid query parameter", body = kernote_core::ApiError)
    )
)]
pub async fn list_items(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiQuery(query): ApiQuery<ListItemsQuery>,
) -> AppResult<Json<Vec<Item>>> {
    let mut conn = state.pool.acquire().await?;
    let mut items = repo::list_items(&mut conn, &auth.id).await?;
    if let Some(archived) = query.archived {
        items.retain(|item| item.archived == archived);
    }
    if let Some(status) = query.status {
        items.retain(|item| item.status == status);
    }
    if let Some(label) = query.label {
        let wanted = label.trim().to_lowercase();
        if !wanted.is_empty() {
            items.retain(|item| item.labels.iter().any(|l| l.to_lowercase() == wanted));
        }
    }
    Ok(Json(items))
}

/// Create an item. The server generates a UUID. Label-added automations run
/// before the response is returned.
#[utoipa::path(
    post,
    path = "/api/items",
    tag = "items",
    security(("bearer_auth" = [])),
    request_body = ItemWrite,
    responses(
        (status = 201, description = "Item created", body = Item),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 422, description = "Validation failed", body = kernote_core::ApiError)
    )
)]
pub async fn create_item(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(mut write): ApiJson<ItemWrite>,
) -> AppResult<(StatusCode, Json<Item>)> {
    write.normalize_and_validate()?;
    let id = new_id();
    let now = now_utc();
    let mut tx = state.pool.begin().await?;
    let outcome = sync::upsert_item_in_tx(&mut tx, &auth.id, &id, None, &write, now).await?;
    if let WriteOutcome::Conflict { message, .. } = outcome {
        return Err(AppError::Conflict(message));
    }
    let item = repo::fetch_item(&mut tx, &auth.id, &id, false)
        .await?
        .ok_or_else(|| AppError::Internal("created item disappeared".into()))?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(item)))
}

/// Fetch one non-deleted item.
#[utoipa::path(
    get,
    path = "/api/items/{id}",
    tag = "items",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Item UUID")),
    responses(
        (status = 200, description = "Item found", body = Item),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 404, description = "Item not found or deleted", body = kernote_core::ApiError),
        (status = 422, description = "Invalid UUID", body = kernote_core::ApiError)
    )
)]
pub async fn get_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw_id): Path<String>,
) -> AppResult<Json<Item>> {
    let id = validate_uuid(&raw_id)?;
    let mut conn = state.pool.acquire().await?;
    let item = repo::fetch_item(&mut conn, &auth.id, &id, false)
        .await?
        .ok_or_else(|| AppError::NotFound("item not found".into()))?;
    Ok(Json(item))
}

/// Create or fully replace an item with a caller-chosen UUID. This endpoint
/// applies last-write-wins semantics; use `base_version` through `POST /api/sync`
/// when conflict detection is needed. Editing a soft-deleted item returns 409.
#[utoipa::path(
    put,
    path = "/api/items/{id}",
    tag = "items",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Item UUID")),
    request_body = ItemWrite,
    responses(
        (status = 200, description = "Item created or replaced", body = Item),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 409, description = "Item was deleted on the server", body = kernote_core::ApiError),
        (status = 422, description = "Validation failed", body = kernote_core::ApiError)
    )
)]
pub async fn put_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw_id): Path<String>,
    ApiJson(mut write): ApiJson<ItemWrite>,
) -> AppResult<Json<Item>> {
    let id = validate_uuid(&raw_id)?;
    write.normalize_and_validate()?;
    let now = now_utc();
    let mut tx = state.pool.begin().await?;
    match sync::upsert_item_in_tx(&mut tx, &auth.id, &id, None, &write, now).await? {
        WriteOutcome::Applied { .. } => {}
        WriteOutcome::Conflict { message, .. } => return Err(AppError::Conflict(message)),
    }
    let item = repo::fetch_item(&mut tx, &auth.id, &id, true)
        .await?
        .ok_or_else(|| AppError::Internal("upserted item disappeared".into()))?;
    tx.commit().await?;
    Ok(Json(item))
}

/// Soft-delete an item. Returns 204 for both a fresh delete and a retry on an
/// already-deleted item; 404 only if the id has never existed.
#[utoipa::path(
    delete,
    path = "/api/items/{id}",
    tag = "items",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Item UUID")),
    responses(
        (status = 204, description = "Item soft-deleted"),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 404, description = "Item has never existed", body = kernote_core::ApiError),
        (status = 422, description = "Invalid UUID", body = kernote_core::ApiError)
    )
)]
pub async fn delete_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw_id): Path<String>,
) -> AppResult<StatusCode> {
    let id = validate_uuid(&raw_id)?;
    let now = now_utc();
    let mut tx = state.pool.begin().await?;
    match sync::delete_item_in_tx(&mut tx, &auth.id, &id, None, now).await? {
        WriteOutcome::Applied { version: Some(_) } => {
            tx.commit().await?;
            Ok(StatusCode::NO_CONTENT)
        }
        WriteOutcome::Applied { version: None } => Err(AppError::NotFound("item not found".into())),
        WriteOutcome::Conflict { message, .. } => Err(AppError::Conflict(message)),
    }
}
