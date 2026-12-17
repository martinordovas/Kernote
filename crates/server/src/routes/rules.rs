//! REST CRUD for declarative automation rules.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use kernote_core::{new_id, validate_uuid, Rule, RuleWrite};

use super::ApiJson;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::repo;
use crate::sync::{self, WriteOutcome};
use crate::util::now_utc;
use crate::AppState;

/// List non-deleted automation rules in creation order.
#[utoipa::path(
    get,
    path = "/api/rules",
    tag = "rules",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Automation rules", body = Vec<Rule>),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError)
    )
)]
pub async fn list_rules(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<Rule>>> {
    let mut conn = state.pool.acquire().await?;
    Ok(Json(repo::list_rules(&mut conn, &auth.id).await?))
}

/// Create an automation rule. Validation rejects invalid trigger/condition/
/// action combinations, such as a schedule trigger with a source-dependent action.
#[utoipa::path(
    post,
    path = "/api/rules",
    tag = "rules",
    security(("bearer_auth" = [])),
    request_body = RuleWrite,
    responses(
        (status = 201, description = "Rule created", body = Rule),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 422, description = "Validation failed", body = kernote_core::ApiError)
    )
)]
pub async fn create_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(mut write): ApiJson<RuleWrite>,
) -> AppResult<(StatusCode, Json<Rule>)> {
    write.normalize_and_validate()?;
    let id = new_id();
    let now = now_utc();
    let mut tx = state.pool.begin().await?;
    match sync::upsert_rule_in_tx(&mut tx, &auth.id, &id, None, &write, now).await? {
        WriteOutcome::Applied { .. } => {}
        WriteOutcome::Conflict { message, .. } => return Err(AppError::Conflict(message)),
    }
    let rule = repo::fetch_rule(&mut tx, &auth.id, &id, false)
        .await?
        .ok_or_else(|| AppError::Internal("created rule disappeared".into()))?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(rule)))
}

/// Fetch one non-deleted rule.
#[utoipa::path(
    get,
    path = "/api/rules/{id}",
    tag = "rules",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Rule UUID")),
    responses(
        (status = 200, description = "Rule found", body = Rule),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 404, description = "Rule not found", body = kernote_core::ApiError),
        (status = 422, description = "Invalid UUID", body = kernote_core::ApiError)
    )
)]
pub async fn get_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw_id): Path<String>,
) -> AppResult<Json<Rule>> {
    let id = validate_uuid(&raw_id)?;
    let mut conn = state.pool.acquire().await?;
    let rule = repo::fetch_rule(&mut conn, &auth.id, &id, false)
        .await?
        .ok_or_else(|| AppError::NotFound("rule not found".into()))?;
    Ok(Json(rule))
}

/// Create or fully replace a rule with a caller-chosen UUID (last-write-wins).
#[utoipa::path(
    put,
    path = "/api/rules/{id}",
    tag = "rules",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Rule UUID")),
    request_body = RuleWrite,
    responses(
        (status = 200, description = "Rule created or replaced", body = Rule),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 409, description = "Rule was deleted on the server", body = kernote_core::ApiError),
        (status = 422, description = "Validation failed", body = kernote_core::ApiError)
    )
)]
pub async fn put_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw_id): Path<String>,
    ApiJson(mut write): ApiJson<RuleWrite>,
) -> AppResult<Json<Rule>> {
    let id = validate_uuid(&raw_id)?;
    write.normalize_and_validate()?;
    let now = now_utc();
    let mut tx = state.pool.begin().await?;
    match sync::upsert_rule_in_tx(&mut tx, &auth.id, &id, None, &write, now).await? {
        WriteOutcome::Applied { .. } => {}
        WriteOutcome::Conflict { message, .. } => return Err(AppError::Conflict(message)),
    }
    let rule = repo::fetch_rule(&mut tx, &auth.id, &id, true)
        .await?
        .ok_or_else(|| AppError::Internal("upserted rule disappeared".into()))?;
    tx.commit().await?;
    Ok(Json(rule))
}

/// Soft-delete a rule. Existing notifications and run history are retained.
#[utoipa::path(
    delete,
    path = "/api/rules/{id}",
    tag = "rules",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Rule UUID")),
    responses(
        (status = 204, description = "Rule soft-deleted"),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 404, description = "Rule has never existed", body = kernote_core::ApiError),
        (status = 422, description = "Invalid UUID", body = kernote_core::ApiError)
    )
)]
pub async fn delete_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw_id): Path<String>,
) -> AppResult<StatusCode> {
    let id = validate_uuid(&raw_id)?;
    let now = now_utc();
    let mut tx = state.pool.begin().await?;
    match sync::delete_rule_in_tx(&mut tx, &auth.id, &id, None, now).await? {
        WriteOutcome::Applied { version: Some(_) } => {
            tx.commit().await?;
            Ok(StatusCode::NO_CONTENT)
        }
        WriteOutcome::Applied { version: None } => Err(AppError::NotFound("rule not found".into())),
        WriteOutcome::Conflict { message, .. } => Err(AppError::Conflict(message)),
    }
}
