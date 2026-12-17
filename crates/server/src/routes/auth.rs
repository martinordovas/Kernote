//! Optional account endpoints: register, login, email confirmation, current
//! user, and logout.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use kernote_core::{AuthResponse, LoginRequest, RegisterRequest, UserPublic, VerifyEmailRequest};

use super::ApiJson;
use crate::auth::{self, AuthUser};
use crate::error::AppResult;
use crate::util::now_utc;
use crate::AppState;

/// Best-effort client IP from reverse-proxy headers. The server binds to
/// loopback and Nginx sets these headers; direct local requests fall back to
/// a shared key.
fn client_ip(headers: &HeaderMap) -> String {
    let forwarded = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let real_ip = headers
        .get("x-real-ip")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    forwarded
        .or(real_ip)
        .unwrap_or("unknown")
        .chars()
        .take(64)
        .collect()
}

/// Create an account and return a bearer session token.
#[utoipa::path(
    post,
    path = "/api/auth/register",
    tag = "auth",
    request_body = RegisterRequest,
    responses(
        (status = 201, description = "Account created and signed in", body = AuthResponse),
        (status = 409, description = "Email already registered", body = kernote_core::ApiError),
        (status = 422, description = "Validation failed", body = kernote_core::ApiError),
        (status = 429, description = "Too many registration attempts", body = kernote_core::ApiError)
    )
)]
pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiJson(request): ApiJson<RegisterRequest>,
) -> AppResult<(StatusCode, Json<AuthResponse>)> {
    let response = auth::register(
        &state.pool,
        &state.mailer,
        request,
        &state.rate_limiter,
        &client_ip(&headers),
        now_utc(),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(response)))
}

/// Confirm an account email from a single-use link token.
#[utoipa::path(
    post,
    path = "/api/auth/verify-email",
    tag = "auth",
    request_body = VerifyEmailRequest,
    responses(
        (status = 204, description = "Email confirmed"),
        (status = 400, description = "Invalid or expired verification link", body = kernote_core::ApiError),
        (status = 422, description = "Validation failed", body = kernote_core::ApiError),
        (status = 429, description = "Too many verification attempts", body = kernote_core::ApiError)
    )
)]
pub async fn verify_email(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiJson(request): ApiJson<VerifyEmailRequest>,
) -> AppResult<StatusCode> {
    auth::verify_email(
        &state.pool,
        request,
        &state.rate_limiter,
        &client_ip(&headers),
        now_utc(),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Send a fresh confirmation link to the signed-in account's email.
#[utoipa::path(
    post,
    path = "/api/auth/resend-verification",
    tag = "auth",
    security(("bearer_auth" = [])),
    responses(
        (status = 204, description = "Confirmation email sent if the account is unverified"),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError),
        (status = 429, description = "Too many confirmation email requests", body = kernote_core::ApiError),
        (status = 503, description = "Could not deliver the confirmation email", body = kernote_core::ApiError)
    )
)]
pub async fn resend_verification(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
) -> AppResult<StatusCode> {
    auth::resend_verification(
        &state.pool,
        &state.mailer,
        &auth.id,
        &state.rate_limiter,
        &client_ip(&headers),
        now_utc(),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Sign in with email and password.
#[utoipa::path(
    post,
    path = "/api/auth/login",
    tag = "auth",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Signed in", body = AuthResponse),
        (status = 401, description = "Invalid email or password", body = kernote_core::ApiError),
        (status = 422, description = "Validation failed", body = kernote_core::ApiError),
        (status = 429, description = "Too many sign-in attempts", body = kernote_core::ApiError)
    )
)]
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiJson(request): ApiJson<LoginRequest>,
) -> AppResult<Json<AuthResponse>> {
    let response = auth::login(
        &state.pool,
        request,
        &state.rate_limiter,
        &client_ip(&headers),
        now_utc(),
    )
    .await?;
    Ok(Json(response))
}

/// Return the account owning the current bearer token.
#[utoipa::path(
    get,
    path = "/api/auth/me",
    tag = "auth",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Current account", body = UserPublic),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError)
    )
)]
pub async fn me(auth: AuthUser) -> Json<UserPublic> {
    Json(auth.public())
}

/// Revoke the current bearer session.
#[utoipa::path(
    post,
    path = "/api/auth/logout",
    tag = "auth",
    security(("bearer_auth" = [])),
    responses(
        (status = 204, description = "Session revoked"),
        (status = 401, description = "Missing or invalid bearer token", body = kernote_core::ApiError)
    )
)]
pub async fn logout(State(state): State<AppState>, auth: AuthUser) -> AppResult<StatusCode> {
    auth::logout(&state.pool, &auth.token_hash).await?;
    Ok(StatusCode::NO_CONTENT)
}
