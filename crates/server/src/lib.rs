//! Kernote server library: Axum application, SQLite persistence, sync engine,
//! automation runtime, and generated OpenAPI contract.

pub mod auth;
pub mod automations;
pub mod db;
pub mod error;
pub mod mail;
pub mod openapi;
pub mod rate_limit;
pub mod repo;
pub mod routes;
pub mod sync;
pub mod util;

use std::time::Duration;

use axum::http::{header, HeaderValue, Method};
use axum::Router;
use sqlx::SqlitePool;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;

pub use mail::{MailConfig, Mailer};
pub use openapi::openapi_json;
pub use rate_limit::{AuthRateLimit, RateLimiter};

/// Shared Axum application state.
#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub mailer: Mailer,
    pub rate_limiter: RateLimiter,
}

/// Build the complete HTTP application. Cross-origin browser access is off by
/// default; set `KERNOTE_CORS_ORIGINS` to a comma-separated exact origin
/// allowlist if a separate frontend origin needs to call the API directly.
pub fn build_app(state: AppState) -> Router {
    let cors_origins = std::env::var("KERNOTE_CORS_ORIGINS").ok();
    build_app_with_origins(state, cors_origins.as_deref())
}

/// Build the app with an explicit optional CORS allowlist (used by tests).
pub fn build_app_with_origins(state: AppState, origins: Option<&str>) -> Router {
    let router = routes::router()
        .layer(TraceLayer::new_for_http())
        .with_state(state);
    match cors_layer(origins) {
        Some(cors) => router.layer(cors),
        None => router,
    }
}

fn cors_layer(origins: Option<&str>) -> Option<CorsLayer> {
    let origins: Vec<HeaderValue> = origins?
        .split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .filter_map(|origin| {
            let valid_scheme = origin.starts_with("http://") || origin.starts_with("https://");
            match (valid_scheme, HeaderValue::from_str(origin)) {
                (true, Ok(value)) => Some(value),
                _ => {
                    tracing::warn!(origin = %origin, "ignoring invalid KERNOTE_CORS_ORIGINS entry");
                    None
                }
            }
        })
        .collect();
    if origins.is_empty() {
        return None;
    }
    Some(
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
                Method::OPTIONS,
            ])
            .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
            .max_age(Duration::from_secs(600)),
    )
}
