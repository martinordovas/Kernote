//! Optional accounts: password hashing, bearer sessions, and the request
//! extractor used by every protected route.

use std::sync::OnceLock;

use argon2::password_hash::SaltString;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use chrono::{DateTime, Duration, Utc};
use kernote_core::{
    new_id, normalize_email, normalize_user_name, validate_password, AuthResponse, LoginRequest,
    RegisterRequest, UserPublic, VerifyEmailRequest,
};
use rand_core::OsRng;
use sha2::{Digest, Sha256};
use sqlx::{Row, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::mail::Mailer;
use crate::rate_limit::RateLimiter;
use crate::util::ts;
use crate::AppState;

const SESSION_DAYS: i64 = 30;
const VERIFICATION_HOURS: i64 = 24;
const INVALID_CREDENTIALS: &str = "invalid email or password";
const DUMMY_PASSWORD: &str = "kernote-dummy-password";

/// Authenticated caller resolved from `Authorization: Bearer <token>`.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: String,
    pub email: String,
    pub name: Option<String>,
    pub email_verified: bool,
    pub token_hash: String,
}

impl AuthUser {
    pub fn public(&self) -> UserPublic {
        UserPublic {
            id: self.id.clone(),
            email: self.email.clone(),
            name: self.name.clone(),
            email_verified: self.email_verified,
        }
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| AppError::Unauthorized("authentication required".into()))?;
        authenticate(&state.pool, token, crate::util::now_utc()).await
    }
}

fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| AppError::Internal(format!("password hashing failed: {error}")))
}

async fn hash_password_async(password: String) -> AppResult<String> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|error| AppError::Internal(format!("password hashing task failed: {error}")))?
}

fn verify_password(password: &str, stored_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored_hash) else {
        tracing::warn!("stored password hash could not be parsed");
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

fn dummy_password_hash() -> &'static str {
    static DUMMY_HASH: OnceLock<String> = OnceLock::new();
    DUMMY_HASH.get_or_init(|| {
        hash_password(DUMMY_PASSWORD).unwrap_or_else(|error| {
            tracing::error!(%error, "failed to initialize dummy password hash");
            String::new()
        })
    })
}

/// Precompute the dummy hash at startup so the first unknown-email login does
/// not do extra work compared with an existing account.
pub fn warm_dummy_password_hash() {
    let _ = dummy_password_hash();
}

/// Run Argon2 verification even when the account does not exist, so the
/// unknown-email and wrong-password paths perform comparable work.
fn verify_login_password(password: &str, stored_hash: Option<&str>) -> bool {
    match stored_hash {
        Some(stored_hash) => verify_password(password, stored_hash),
        None => {
            let _ = verify_password(password, dummy_password_hash());
            false
        }
    }
}

async fn verify_login_password_async(password: String, stored_hash: Option<String>) -> bool {
    tokio::task::spawn_blocking(move || verify_login_password(&password, stored_hash.as_deref()))
        .await
        .unwrap_or_else(|error| {
            tracing::error!(%error, "password verification task failed");
            false
        })
}

fn generate_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

async fn insert_session(
    conn: &mut SqliteConnection,
    user_id: &str,
    now: DateTime<Utc>,
) -> AppResult<String> {
    let token = generate_token();
    let expires_at = now + Duration::days(SESSION_DAYS);
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?, ?, ?, ?)",
    )
    .bind(hash_token(&token))
    .bind(user_id)
    .bind(ts(now))
    .bind(ts(expires_at))
    .execute(&mut *conn)
    .await?;
    Ok(token)
}

async fn insert_verification_token(
    conn: &mut SqliteConnection,
    user_id: &str,
    now: DateTime<Utc>,
) -> AppResult<String> {
    let token = generate_token();
    let expires_at = now + Duration::hours(VERIFICATION_HOURS);
    sqlx::query(
        "INSERT INTO email_verification_tokens (token_hash, user_id, created_at, expires_at) VALUES (?, ?, ?, ?)",
    )
    .bind(hash_token(&token))
    .bind(user_id)
    .bind(ts(now))
    .bind(ts(expires_at))
    .execute(&mut *conn)
    .await?;
    Ok(token)
}

/// Create an account and an initial session. Emails are unique (case-insensitive).
/// The account starts unverified and a confirmation link is emailed. A mail
/// delivery failure is logged instead of failing registration so the account
/// can request a new link later.
///
/// NOTE: Duplicate-email registration intentionally returns an explicit `409`
/// because this endpoint also signs the new account in immediately; there is no
/// safe neutral `AuthResponse` for an existing account. This is a documented
/// account-enumeration trade-off, mitigated by the auth rate limiter and the
/// constant-work login path above. Removing it would require moving to a
/// neutral "check your email" registration flow.
pub async fn register(
    pool: &SqlitePool,
    mailer: &Mailer,
    request: RegisterRequest,
    rate_limiter: &RateLimiter,
    client_ip: &str,
    now: DateTime<Utc>,
) -> AppResult<AuthResponse> {
    rate_limiter
        .check_register(client_ip, now)
        .map_err(|retry_after_secs| AppError::RateLimited { retry_after_secs })?;
    let email = normalize_email(&request.email)?;
    validate_password(&request.password)?;
    let name = normalize_user_name(request.name)?;
    // Hash before opening the transaction so Argon2 never holds the single
    // SQLite connection or blocks an async runtime worker.
    let password_hash = hash_password_async(request.password).await?;

    let mut tx = pool.begin().await?;
    let existing = sqlx::query("SELECT id FROM users WHERE email = ?")
        .bind(&email)
        .fetch_optional(&mut *tx)
        .await?;
    if existing.is_some() {
        return Err(AppError::Conflict(
            "an account with this email already exists".into(),
        ));
    }

    let user_id = new_id();
    sqlx::query(
        "INSERT INTO users (id, email, name, password_hash, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&user_id)
    .bind(&email)
    .bind(name.as_deref())
    .bind(password_hash)
    .bind(ts(now))
    .bind(ts(now))
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM email_verification_tokens WHERE expires_at <= ?")
        .bind(ts(now))
        .execute(&mut *tx)
        .await?;
    let verification_token = insert_verification_token(&mut tx, &user_id, now).await?;
    let token = insert_session(&mut tx, &user_id, now).await?;
    tx.commit().await?;

    if let Err(error) = mailer
        .send_verification(
            &email,
            name.as_deref(),
            &verification_token,
            VERIFICATION_HOURS,
        )
        .await
    {
        tracing::warn!(%error, email = %email, "failed to send confirmation email");
    }

    Ok(AuthResponse {
        token,
        user: UserPublic {
            id: user_id,
            email,
            name,
            email_verified: false,
        },
    })
}

/// Confirm an account email from a single-use link token. Tokens are stored
/// hashed, expire after 24 hours, and are revoked on success.
pub async fn verify_email(
    pool: &SqlitePool,
    request: VerifyEmailRequest,
    rate_limiter: &RateLimiter,
    client_ip: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    rate_limiter
        .check_verify_email(client_ip, now)
        .map_err(|retry_after_secs| AppError::RateLimited { retry_after_secs })?;
    let token = request.token.trim();
    if token.is_empty() {
        return Err(AppError::Validation(
            "verification token cannot be empty".into(),
        ));
    }
    let token_hash = hash_token(token);
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT user_id FROM email_verification_tokens WHERE token_hash = ? AND expires_at > ?",
    )
    .bind(&token_hash)
    .bind(ts(now))
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Err(AppError::BadRequest(
            "verification link is invalid or expired".into(),
        ));
    };
    let user_id: String = row.try_get("user_id")?;
    sqlx::query(
        "UPDATE users SET email_verified_at = COALESCE(email_verified_at, ?), updated_at = ? WHERE id = ?",
    )
    .bind(ts(now))
    .bind(ts(now))
    .bind(&user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM email_verification_tokens WHERE user_id = ?")
        .bind(&user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Replace any pending token with a fresh one and email a new confirmation
/// link. Already-verified accounts are a no-op.
pub async fn resend_verification(
    pool: &SqlitePool,
    mailer: &Mailer,
    user_id: &str,
    rate_limiter: &RateLimiter,
    client_ip: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    rate_limiter
        .check_resend_verification(client_ip, user_id, now)
        .map_err(|retry_after_secs| AppError::RateLimited { retry_after_secs })?;
    let row = sqlx::query("SELECT email, name, email_verified_at FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
    let Some(row) = row else {
        return Err(AppError::Unauthorized("authentication required".into()));
    };
    let email: String = row.try_get("email")?;
    let name: Option<String> = row.try_get("name")?;
    let verified_at: Option<String> = row.try_get("email_verified_at")?;
    if verified_at.is_some() {
        return Ok(());
    }

    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM email_verification_tokens WHERE user_id = ? OR expires_at <= ?")
        .bind(user_id)
        .bind(ts(now))
        .execute(&mut *tx)
        .await?;
    let token = insert_verification_token(&mut tx, user_id, now).await?;
    tx.commit().await?;

    mailer
        .send_verification(&email, name.as_deref(), &token, VERIFICATION_HOURS)
        .await
        .map_err(|error| {
            tracing::warn!(%error, email = %email, "failed to resend confirmation email");
            AppError::EmailDelivery("could not send confirmation email".into())
        })
}

/// Verify credentials and open a new session. Unknown email and wrong password
/// intentionally produce the same error message.
pub async fn login(
    pool: &SqlitePool,
    request: LoginRequest,
    rate_limiter: &RateLimiter,
    client_ip: &str,
    now: DateTime<Utc>,
) -> AppResult<AuthResponse> {
    let email = normalize_email(&request.email)?;
    rate_limiter
        .check_login(client_ip, &email, now)
        .map_err(|retry_after_secs| AppError::RateLimited { retry_after_secs })?;
    if request.password.is_empty() {
        return Err(AppError::Unauthorized(INVALID_CREDENTIALS.into()));
    }
    // Fetch the user and run Argon2 outside any transaction/connection so
    // concurrent requests and the scheduler are not blocked while hashing.
    let row = sqlx::query(
        "SELECT id, email, name, password_hash, email_verified_at FROM users WHERE email = ?",
    )
    .bind(&email)
    .fetch_optional(pool)
    .await?;
    let stored_hash = match &row {
        Some(row) => Some(row.try_get::<String, _>("password_hash")?),
        None => None,
    };
    if !verify_login_password_async(request.password, stored_hash).await {
        return Err(AppError::Unauthorized(INVALID_CREDENTIALS.into()));
    }
    let Some(row) = row else {
        return Err(AppError::Unauthorized(INVALID_CREDENTIALS.into()));
    };
    let user = UserPublic {
        id: row.try_get("id")?,
        email: row.try_get("email")?,
        name: row.try_get("name")?,
        email_verified: row
            .try_get::<Option<String>, _>("email_verified_at")?
            .is_some(),
    };
    let mut tx = pool.begin().await?;
    let token = insert_session(&mut tx, &user.id, now).await?;
    tx.commit().await?;
    Ok(AuthResponse { token, user })
}

/// Resolve a raw bearer token into an authenticated user, enforcing expiry.
pub async fn authenticate(
    pool: &SqlitePool,
    token: &str,
    now: DateTime<Utc>,
) -> AppResult<AuthUser> {
    let token_hash = hash_token(token);
    let row = sqlx::query(
        "SELECT u.id, u.email, u.name, u.email_verified_at FROM sessions s \
         JOIN users u ON u.id = s.user_id \
         WHERE s.token_hash = ? AND s.expires_at > ?",
    )
    .bind(&token_hash)
    .bind(ts(now))
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Err(AppError::Unauthorized("authentication required".into()));
    };
    Ok(AuthUser {
        id: row.try_get("id")?,
        email: row.try_get("email")?,
        name: row.try_get("name")?,
        email_verified: row
            .try_get::<Option<String>, _>("email_verified_at")?
            .is_some(),
        token_hash,
    })
}

/// Revoke the current session. Idempotent for an already-removed token.
pub async fn logout(pool: &SqlitePool, token_hash: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
        .bind(token_hash)
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dummy_password_hash_is_valid_and_unknown_email_verification_runs_argon2() {
        let hash = dummy_password_hash();
        assert!(PasswordHash::new(hash).is_ok());
        assert!(verify_password(DUMMY_PASSWORD, hash));
        assert!(!verify_login_password("wrong-password", None));
        assert!(verify_login_password(DUMMY_PASSWORD, Some(hash)));
    }
}
