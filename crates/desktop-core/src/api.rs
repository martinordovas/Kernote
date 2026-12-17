//! Thin HTTP client for the Kernote REST API.

use std::time::Duration;

use kernote_core::{
    ApiError, AuthResponse, LoginRequest, RegisterRequest, SyncRequest, SyncResponse, UserPublic,
    VerifyEmailRequest,
};
use reqwest::{Client, Method, Response};
use serde::de::DeserializeOwned;

use crate::error::CoreError;

pub struct ApiClient {
    http: Client,
    base_url: String,
    token: Option<String>,
}

impl ApiClient {
    pub fn new(base_url: &str, token: Option<String>) -> Result<Self, CoreError> {
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .user_agent(format!("KernoteDesktop/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|error| CoreError::Network(error.to_string()))?;
        Ok(Self {
            http,
            base_url: normalize_base_url(base_url),
            token,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn set_base_url(&mut self, base_url: &str) {
        self.base_url = normalize_base_url(base_url);
    }

    pub fn set_token(&mut self, token: Option<String>) {
        self.token = token;
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    fn request(&self, method: Method, path: &str, auth: bool) -> reqwest::RequestBuilder {
        let builder = self.http.request(method, self.url(path));
        if auth {
            if let Some(token) = &self.token {
                builder.bearer_auth(token)
            } else {
                builder
            }
        } else {
            builder
        }
    }

    async fn decode<T: DeserializeOwned>(&self, response: Response) -> Result<T, CoreError> {
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| CoreError::Network(error.to_string()))?;
        if !status.is_success() {
            let body = serde_json::from_str::<ApiError>(&text).ok();
            let fallback = format!("Request failed with status {}", status.as_u16());
            return Err(CoreError::api(status.as_u16(), body, fallback));
        }
        serde_json::from_str::<T>(&text).map_err(|error| {
            tracing::warn!(%error, status = status.as_u16(), "unexpected API response");
            CoreError::Network(format!(
                "Unexpected response from the Kernote server (status {}). Check the server URL.",
                status.as_u16()
            ))
        })
    }

    async fn expect_empty(&self, response: Response) -> Result<(), CoreError> {
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| CoreError::Network(error.to_string()))?;
        if !status.is_success() {
            let body = serde_json::from_str::<ApiError>(&text).ok();
            let fallback = format!("Request failed with status {}", status.as_u16());
            return Err(CoreError::api(status.as_u16(), body, fallback));
        }
        Ok(())
    }

    fn network_error(&self, error: reqwest::Error) -> CoreError {
        tracing::warn!(%error, "Kernote API request failed");
        CoreError::Network("Kernote server is unreachable.".into())
    }

    pub async fn pull(&self, since: i64) -> Result<SyncResponse, CoreError> {
        let response = self
            .request(Method::GET, &format!("/api/sync?since={since}"), true)
            .send()
            .await
            .map_err(|error| self.network_error(error))?;
        self.decode(response).await
    }

    pub async fn push(&self, request: &SyncRequest) -> Result<SyncResponse, CoreError> {
        let response = self
            .request(Method::POST, "/api/sync", true)
            .json(request)
            .send()
            .await
            .map_err(|error| self.network_error(error))?;
        self.decode(response).await
    }

    pub async fn register(&self, request: &RegisterRequest) -> Result<AuthResponse, CoreError> {
        let response = self
            .request(Method::POST, "/api/auth/register", false)
            .json(request)
            .send()
            .await
            .map_err(|error| self.network_error(error))?;
        self.decode(response).await
    }

    pub async fn login(&self, request: &LoginRequest) -> Result<AuthResponse, CoreError> {
        let response = self
            .request(Method::POST, "/api/auth/login", false)
            .json(request)
            .send()
            .await
            .map_err(|error| self.network_error(error))?;
        self.decode(response).await
    }

    pub async fn verify_email(&self, request: &VerifyEmailRequest) -> Result<(), CoreError> {
        let response = self
            .request(Method::POST, "/api/auth/verify-email", false)
            .json(request)
            .send()
            .await
            .map_err(|error| self.network_error(error))?;
        self.expect_empty(response).await
    }

    pub async fn resend_verification(&self) -> Result<(), CoreError> {
        let response = self
            .request(Method::POST, "/api/auth/resend-verification", true)
            .json(&serde_json::json!({}))
            .send()
            .await
            .map_err(|error| self.network_error(error))?;
        self.expect_empty(response).await
    }

    pub async fn me(&self) -> Result<UserPublic, CoreError> {
        let response = self
            .request(Method::GET, "/api/auth/me", true)
            .send()
            .await
            .map_err(|error| self.network_error(error))?;
        self.decode(response).await
    }

    pub async fn logout(&self) -> Result<(), CoreError> {
        let response = self
            .request(Method::POST, "/api/auth/logout", true)
            .json(&serde_json::json!({}))
            .send()
            .await
            .map_err(|error| self.network_error(error))?;
        self.expect_empty(response).await
    }
}

pub fn normalize_base_url(url: &str) -> String {
    let mut value = url.trim().trim_end_matches('/').to_owned();
    if let Some(stripped) = value.strip_suffix("/api") {
        value = stripped.to_owned();
    }
    while value.ends_with('/') {
        value.pop();
    }
    value
}
