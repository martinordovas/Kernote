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

use axum::Router;
use sqlx::SqlitePool;
use tower_http::cors::CorsLayer;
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

/// Build the complete HTTP application (API routes, permissive local CORS for
/// the dev server, request tracing, and JSON 404s).
pub fn build_app(state: AppState) -> Router {
    routes::router()
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
