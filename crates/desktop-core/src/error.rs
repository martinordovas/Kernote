//! Shared error type for the desktop client core.

use kernote_core::ApiError;

/// Error returned by the local store, API client, or sync engine.
#[derive(Debug, Clone, thiserror::Error)]
pub enum CoreError {
    #[error("{0}")]
    Validation(String),
    #[error("local storage error: {0}")]
    Storage(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("{message}")]
    Api {
        status: u16,
        code: String,
        message: String,
    },
    #[error("This device has saved changes from {0}. Sign in with that account to sync them.")]
    AccountMismatch(String),
}

impl CoreError {
    pub fn api(status: u16, body: Option<ApiError>, fallback: String) -> Self {
        match body {
            Some(body) => Self::Api {
                status,
                code: body.code,
                message: body.message,
            },
            None => Self::Api {
                status,
                code: "request_failed".into(),
                message: fallback,
            },
        }
    }

    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Api { status, .. } => Some(*status),
            _ => None,
        }
    }

    pub fn is_unauthorized(&self) -> bool {
        self.status() == Some(401)
    }

    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Network(_) => true,
            Self::Api { status, .. } => {
                *status == 0 || *status == 408 || *status == 429 || *status >= 500
            }
            _ => false,
        }
    }

    pub fn user_message(&self) -> String {
        self.to_string()
    }
}

impl From<sqlx::Error> for CoreError {
    fn from(error: sqlx::Error) -> Self {
        Self::Storage(error.to_string())
    }
}

impl From<serde_json::Error> for CoreError {
    fn from(error: serde_json::Error) -> Self {
        Self::Storage(error.to_string())
    }
}

impl From<sqlx::migrate::MigrateError> for CoreError {
    fn from(error: sqlx::migrate::MigrateError) -> Self {
        Self::Storage(error.to_string())
    }
}

impl From<kernote_core::ValidationError> for CoreError {
    fn from(error: kernote_core::ValidationError) -> Self {
        Self::Validation(error.message)
    }
}
