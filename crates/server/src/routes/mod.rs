//! HTTP route definitions. Each submodule keeps its Axum handlers and utoipa
//! path annotations together so the OpenAPI contract lives next to the code.

pub mod auth;
pub mod items;
pub mod notifications;
pub mod rules;
pub mod sync;
pub mod system;

use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};
use axum::Router;
use kernote_core::MAX_SYNC_REQUEST_BYTES;

use crate::error::AppError;
use crate::AppState;

async fn not_found() -> AppError {
    AppError::NotFound("route not found".into())
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/health", get(system::health))
        .route("/api/openapi.json", get(system::openapi_spec))
        .route("/api/auth/register", post(auth::register))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/verify-email", post(auth::verify_email))
        .route(
            "/api/auth/resend-verification",
            post(auth::resend_verification),
        )
        .route("/api/auth/me", get(auth::me))
        .route("/api/auth/logout", post(auth::logout))
        .route(
            "/api/items",
            get(items::list_items).post(items::create_item),
        )
        .route(
            "/api/items/{id}",
            get(items::get_item)
                .put(items::put_item)
                .delete(items::delete_item),
        )
        .route(
            "/api/rules",
            get(rules::list_rules).post(rules::create_rule),
        )
        .route(
            "/api/rules/{id}",
            get(rules::get_rule)
                .put(rules::put_rule)
                .delete(rules::delete_rule),
        )
        .route("/api/notifications", get(notifications::list_notifications))
        .route(
            "/api/notifications/{id}",
            axum::routing::patch(notifications::update_notification),
        )
        .route(
            "/api/sync",
            get(sync::pull_sync)
                .post(sync::push_sync)
                .layer(DefaultBodyLimit::max(MAX_SYNC_REQUEST_BYTES)),
        )
        .fallback(not_found)
}
