//! HTTP route definitions. Each submodule keeps its Axum handlers and utoipa
//! path annotations together so the OpenAPI contract lives next to the code.

pub mod auth;
pub mod items;
pub mod notifications;
pub mod rules;
pub mod sync;
pub mod system;

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRequest, FromRequestParts, Query, Request};
use axum::http::request::Parts;
use axum::routing::{get, post};
use axum::{Json, Router};
use kernote_core::MAX_SYNC_REQUEST_BYTES;
use serde::de::DeserializeOwned;

use crate::error::AppError;
use crate::AppState;

/// `Json` extractor whose rejections (malformed JSON, wrong content type,
/// oversized body, data errors) return the documented `ApiError` JSON shape.
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
    Json<T>: FromRequest<S, Rejection = JsonRejection>,
{
    type Rejection = AppError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(request, state).await {
            Ok(Json(value)) => Ok(ApiJson(value)),
            Err(rejection) => Err(rejection.into()),
        }
    }
}

/// `Query` extractor whose rejections return the documented `ApiError` shape.
pub struct ApiQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
    Query<T>: FromRequestParts<S, Rejection = QueryRejection>,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Query::<T>::from_request_parts(parts, state).await {
            Ok(Query(value)) => Ok(ApiQuery(value)),
            Err(rejection) => Err(rejection.into()),
        }
    }
}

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
