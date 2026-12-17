//! Authenticated desktop client combining the local store and HTTP API.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use kernote_core::{
    AccentColor, AuthResponse, Item, LabelColor, LoginRequest, Notification, Rule, SyncRequest,
    SyncResponse, ThemePreference, UserPublic, UserSettings,
};

use crate::api::{normalize_base_url, ApiClient};
use crate::error::CoreError;
use crate::store::{select_push_batch, LocalStore, OutboxEntry};
use crate::token_store::TokenStore;

pub const DEFAULT_SERVER_URL: &str = "http://127.0.0.1:8787";
const META_SERVER_URL: &str = "server_url";
const META_CACHED_USER: &str = "cached_user";
const META_PENDING_REAUTH: &str = "pending_reauth";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncStatus {
    Idle,
    Syncing,
    Offline,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PendingReauth {
    pub id: String,
    pub email: String,
}

#[derive(Debug, Clone)]
pub struct ClientSnapshot {
    pub authenticated: bool,
    pub user: Option<UserPublic>,
    pub pending_reauth_email: Option<String>,
    pub server_url: String,
    pub sync_status: SyncStatus,
    pub sync_error: Option<String>,
    pub online: bool,
    pub pending_count: usize,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub cursor: i64,
    pub items: Vec<Item>,
    pub rules: Vec<Rule>,
    pub notifications: Vec<Notification>,
    pub settings: Option<UserSettings>,
    pub local_theme: ThemePreference,
    pub local_accent: AccentColor,
    pub label_colors: BTreeMap<String, LabelColor>,
    pub persistence_path: String,
    pub version: String,
}

impl Default for ClientSnapshot {
    fn default() -> Self {
        Self {
            authenticated: false,
            user: None,
            pending_reauth_email: None,
            server_url: DEFAULT_SERVER_URL.into(),
            sync_status: SyncStatus::Idle,
            sync_error: None,
            online: true,
            pending_count: 0,
            last_synced_at: None,
            cursor: 0,
            items: Vec::new(),
            rules: Vec::new(),
            notifications: Vec::new(),
            settings: None,
            local_theme: ThemePreference::System,
            local_accent: AccentColor::Emerald,
            label_colors: BTreeMap::new(),
            persistence_path: String::new(),
            version: env!("CARGO_PKG_VERSION").into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SyncRunError {
    pub message: String,
    pub retryable: bool,
    pub unauthorized: bool,
}

impl SyncRunError {
    fn from_core(error: CoreError) -> Self {
        Self {
            message: error.user_message(),
            retryable: error.is_retryable(),
            unauthorized: error.is_unauthorized(),
        }
    }
}

pub struct DesktopClient {
    store: LocalStore,
    api: ApiClient,
    tokens: Box<dyn TokenStore>,
    token: Option<String>,
    user: Option<UserPublic>,
    pending_reauth: Option<PendingReauth>,
    server_url: String,
    sync_status: SyncStatus,
    sync_error: Option<String>,
    online: bool,
    persistence_path: String,
}

impl DesktopClient {
    pub async fn new(
        store: LocalStore,
        tokens: Box<dyn TokenStore>,
        persistence_path: String,
    ) -> Result<Self, CoreError> {
        let server_url = store
            .get_meta(META_SERVER_URL)
            .await?
            .map(|url| normalize_base_url(&url))
            .filter(|url| !url.is_empty())
            .unwrap_or_else(|| {
                std::env::var("KERNOTE_SERVER_URL")
                    .ok()
                    .map(|url| normalize_base_url(&url))
                    .filter(|url| !url.is_empty())
                    .unwrap_or_else(|| DEFAULT_SERVER_URL.into())
            });
        let token = tokens.get();
        let api = ApiClient::new(&server_url, token.clone())?;
        let user = store
            .get_meta(META_CACHED_USER)
            .await?
            .and_then(|value| serde_json::from_str::<UserPublic>(&value).ok());
        let pending_reauth = store
            .get_meta(META_PENDING_REAUTH)
            .await?
            .and_then(|value| serde_json::from_str::<PendingReauth>(&value).ok());
        Ok(Self {
            store,
            api,
            tokens,
            token,
            user,
            pending_reauth,
            server_url,
            sync_status: SyncStatus::Idle,
            sync_error: None,
            online: true,
            persistence_path,
        })
    }

    pub fn store(&self) -> &LocalStore {
        &self.store
    }

    pub fn is_authenticated(&self) -> bool {
        self.token.is_some() && self.user.is_some()
    }

    pub fn server_url(&self) -> &str {
        &self.server_url
    }

    pub async fn snapshot(&self) -> Result<ClientSnapshot, CoreError> {
        let view = self.store.view().await?;
        Ok(ClientSnapshot {
            authenticated: self.is_authenticated(),
            user: self.user.clone(),
            pending_reauth_email: self
                .pending_reauth
                .as_ref()
                .map(|pending| pending.email.clone()),
            server_url: self.server_url.clone(),
            sync_status: self.sync_status,
            sync_error: self.sync_error.clone(),
            online: self.online,
            pending_count: view.outbox_count,
            last_synced_at: view.last_synced_at,
            cursor: view.cursor,
            items: view.items,
            rules: view.rules,
            notifications: view.notifications,
            settings: view.settings,
            local_theme: view.local_theme,
            local_accent: view.local_accent,
            label_colors: view.label_colors,
            persistence_path: self.persistence_path.clone(),
            version: env!("CARGO_PKG_VERSION").into(),
        })
    }

    pub async fn set_server_url(&mut self, url: &str) -> Result<String, CoreError> {
        let normalized = normalize_base_url(url);
        if !(normalized.starts_with("http://") || normalized.starts_with("https://")) {
            return Err(CoreError::Validation(
                "Server URL must start with http:// or https://".into(),
            ));
        }
        self.api.set_base_url(&normalized);
        self.store.set_meta(META_SERVER_URL, &normalized).await?;
        self.server_url = normalized.clone();
        self.sync_error = None;
        if self.sync_status == SyncStatus::Error {
            self.sync_status = if self.online {
                SyncStatus::Idle
            } else {
                SyncStatus::Offline
            };
        }
        Ok(normalized)
    }

    pub fn set_online(&mut self, online: bool) {
        self.online = online;
        if !online {
            self.sync_status = SyncStatus::Offline;
            self.sync_error = None;
        } else if self.sync_status == SyncStatus::Offline {
            self.sync_status = SyncStatus::Idle;
        }
    }

    pub async fn validate_session(&mut self) -> Result<(), CoreError> {
        if self.token.is_none() {
            self.user = None;
            return Ok(());
        }
        match self.api.me().await {
            Ok(user) => {
                self.save_user(&user).await?;
            }
            Err(error) if error.is_unauthorized() => {
                self.handle_unauthorized().await?;
            }
            Err(error) => {
                tracing::warn!(%error, "could not validate session; keeping cached user for offline use");
            }
        }
        Ok(())
    }

    pub async fn login(&mut self, email: &str, password: &str) -> Result<(), CoreError> {
        let response = self
            .api
            .login(&LoginRequest {
                email: email.trim().to_owned(),
                password: password.to_owned(),
            })
            .await?;
        self.complete_sign_in(response).await
    }

    pub async fn register(
        &mut self,
        email: &str,
        password: &str,
        name: Option<String>,
    ) -> Result<(), CoreError> {
        let response = self
            .api
            .register(&kernote_core::RegisterRequest {
                email: email.trim().to_owned(),
                password: password.to_owned(),
                name: name
                    .map(|name| name.trim().to_owned())
                    .filter(|name| !name.is_empty()),
            })
            .await?;
        self.complete_sign_in(response).await
    }

    async fn complete_sign_in(&mut self, response: AuthResponse) -> Result<(), CoreError> {
        if let Some(pending) = &self.pending_reauth {
            if pending.id != response.user.id {
                return Err(CoreError::AccountMismatch(pending.email.clone()));
            }
        } else {
            self.store.adopt_local_data_for_account().await?;
        }
        self.clear_pending_reauth().await?;
        self.token = Some(response.token.clone());
        self.tokens.set(&response.token)?;
        self.api.set_token(Some(response.token));
        if self.sync_status == SyncStatus::Error {
            self.sync_status = SyncStatus::Idle;
            self.sync_error = None;
        }
        if !self.online {
            self.sync_status = SyncStatus::Offline;
        }
        self.save_user(&response.user).await?;
        Ok(())
    }

    pub async fn logout(&mut self) -> Result<(), CoreError> {
        if self.token.is_some() {
            if let Err(error) = self.api.logout().await {
                tracing::warn!(%error, "logout request failed; clearing local session anyway");
            }
        }
        self.clear_session().await?;
        self.clear_pending_reauth().await?;
        self.store.reset_for_anonymous().await?;
        self.sync_status = if self.online {
            SyncStatus::Idle
        } else {
            SyncStatus::Offline
        };
        self.sync_error = None;
        Ok(())
    }

    pub async fn resend_verification(&self) -> Result<(), CoreError> {
        self.api.resend_verification().await
    }

    pub async fn verify_email(&mut self, token: &str) -> Result<(), CoreError> {
        self.api
            .verify_email(&kernote_core::VerifyEmailRequest {
                token: token.trim().to_owned(),
            })
            .await?;
        if self.token.is_some() && self.user.is_some() {
            let _ = self.validate_session().await;
        }
        Ok(())
    }

    async fn save_user(&mut self, user: &UserPublic) -> Result<(), CoreError> {
        self.user = Some(user.clone());
        self.store
            .set_meta(META_CACHED_USER, &serde_json::to_string(user)?)
            .await?;
        Ok(())
    }

    async fn clear_session(&mut self) -> Result<(), CoreError> {
        self.token = None;
        self.api.set_token(None);
        self.tokens.clear();
        self.user = None;
        self.store.delete_meta(META_CACHED_USER).await?;
        Ok(())
    }

    async fn clear_pending_reauth(&mut self) -> Result<(), CoreError> {
        self.pending_reauth = None;
        self.store.delete_meta(META_PENDING_REAUTH).await?;
        Ok(())
    }

    pub async fn handle_unauthorized(&mut self) -> Result<(), CoreError> {
        let previous = self.user.clone();
        self.clear_session().await?;
        if let Some(previous) = previous {
            let pending = PendingReauth {
                id: previous.id.clone(),
                email: previous.email.clone(),
            };
            self.store
                .set_meta(META_PENDING_REAUTH, &serde_json::to_string(&pending)?)
                .await?;
            self.pending_reauth = Some(pending);
        }
        self.sync_status = SyncStatus::Idle;
        self.sync_error = None;
        Ok(())
    }

    pub async fn sync_now(&mut self) -> Result<(), SyncRunError> {
        if !self.is_authenticated() {
            self.sync_status = SyncStatus::Idle;
            return Ok(());
        }
        if !self.online {
            self.sync_status = SyncStatus::Offline;
            return Ok(());
        }
        let user_id = self.user.as_ref().map(|user| user.id.clone());
        self.sync_status = SyncStatus::Syncing;
        self.sync_error = None;
        let mut resync_attempts = 0;

        loop {
            if !self.is_authenticated() || self.user.as_ref().map(|u| u.id.clone()) != user_id {
                self.sync_status = SyncStatus::Idle;
                return Ok(());
            }
            let since = self.store.cursor().await.map_err(|error| {
                self.sync_status = SyncStatus::Error;
                self.sync_error = Some(error.to_string());
                SyncRunError::from_core(error)
            })?;
            let entries: Vec<OutboxEntry> =
                self.store.outbox_snapshot().await.map_err(|error| {
                    self.sync_status = SyncStatus::Error;
                    self.sync_error = Some(error.to_string());
                    SyncRunError::from_core(error)
                })?;
            let batch = select_push_batch(&entries, since);
            let response_result: Result<SyncResponse, CoreError> = if batch.is_empty() {
                self.api.pull(since).await
            } else {
                let request = SyncRequest {
                    since,
                    mutations: batch.iter().map(|entry| entry.mutation.clone()).collect(),
                };
                self.api.push(&request).await
            };
            let response = match response_result {
                Ok(response) => response,
                Err(error) => {
                    if error.status() == Some(400)
                        && error.to_string().to_lowercase().contains("cursor")
                        && resync_attempts == 0
                    {
                        self.store
                            .reset_cursor_for_resync()
                            .await
                            .map_err(|error| {
                                self.sync_status = SyncStatus::Error;
                                self.sync_error = Some(error.to_string());
                                SyncRunError::from_core(error)
                            })?;
                        resync_attempts += 1;
                        continue;
                    }
                    if error.is_unauthorized() {
                        self.handle_unauthorized().await.map_err(|error| {
                            self.sync_status = SyncStatus::Error;
                            self.sync_error = Some(error.to_string());
                            SyncRunError::from_core(error)
                        })?;
                        return Err(SyncRunError {
                            message: "Session expired".into(),
                            retryable: false,
                            unauthorized: true,
                        });
                    }
                    self.sync_status = SyncStatus::Error;
                    self.sync_error = Some(error.user_message());
                    return Err(SyncRunError::from_core(error));
                }
            };
            if !self.is_authenticated() || self.user.as_ref().map(|u| u.id.clone()) != user_id {
                self.sync_status = SyncStatus::Idle;
                return Ok(());
            }
            if let Err(error) = self.store.apply_sync(&response, &batch).await {
                self.sync_status = SyncStatus::Error;
                self.sync_error = Some(error.to_string());
                return Err(SyncRunError::from_core(error));
            }
            break;
        }

        self.sync_status = SyncStatus::Idle;
        self.sync_error = None;
        Ok(())
    }
}
