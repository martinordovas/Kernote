//! Background Tokio worker bridging the GTK UI and `kernote-desktop-core`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use kernote_core::{AccentColor, ItemWrite, RuleWrite, ThemePreference};
use kernote_desktop_core::KeyringTokenStore;
use kernote_desktop_core::{ClientSnapshot, DesktopClient, LocalStore, SyncRunError, TokenStore};
use tokio::sync::oneshot;

pub type Reply = oneshot::Sender<Result<(), String>>;

pub enum Command {
    CreateItem(ItemWrite),
    ReplaceItem {
        id: String,
        write: ItemWrite,
    },
    DeleteItem(String),
    ToggleDone(String),
    TogglePin(String),
    ToggleChecklistEntry {
        id: String,
        entry_id: String,
    },
    CreateRule(RuleWrite),
    UpdateRule {
        id: String,
        write: RuleWrite,
    },
    ToggleRule(String),
    DeleteRule(String),
    SetNotificationRead {
        id: String,
        read: bool,
    },
    MarkAllNotificationsRead,
    SetSettings {
        theme: ThemePreference,
        accent: AccentColor,
    },
    SetServerUrl {
        url: String,
        reply: Reply,
    },
    Login {
        email: String,
        password: String,
        reply: Reply,
    },
    Register {
        email: String,
        password: String,
        name: Option<String>,
        reply: Reply,
    },
    Logout {
        reply: Reply,
    },
    ResendVerification {
        reply: Reply,
    },
    SyncNow,
    SetOnline(bool),
}

pub fn spawn(
    db_path: PathBuf,
    token_fallback_path: PathBuf,
) -> (Sender<Command>, Receiver<ClientSnapshot>) {
    let (cmd_tx, cmd_rx) = async_channel::unbounded();
    let (ev_tx, ev_rx) = async_channel::unbounded();
    std::thread::Builder::new()
        .name("kernote-service".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    tracing::error!(%error, "could not start Tokio runtime");
                    return;
                }
            };
            runtime.block_on(async move {
                let (store, persistence_note) = match LocalStore::open(&db_path).await {
                    Ok(store) => (store, db_path.display().to_string()),
                    Err(error) => {
                        tracing::error!(%error, "could not open desktop database; using memory store");
                        let store = LocalStore::open_in_memory()
                            .await
                            .expect("in-memory SQLite store must open");
                        (store, format!("{} (unavailable: {})", db_path.display(), error))
                    }
                };
                let tokens: Box<dyn TokenStore> = Box::new(KeyringTokenStore::new(&token_fallback_path));
                let client = match DesktopClient::new(store, tokens, persistence_note).await {
                    Ok(client) => client,
                    Err(error) => {
                        tracing::error!(%error, "could not initialize desktop client");
                        return;
                    }
                };
                let worker = Worker::new(client, ev_tx);
                worker.run(cmd_rx).await;
            });
        })
        .expect("spawn kernote service thread");
    (cmd_tx, ev_rx)
}

struct Worker {
    client: DesktopClient,
    events: Sender<ClientSnapshot>,
    online: bool,
    next_sync_at: Option<Instant>,
    next_retry_at: Option<Instant>,
    next_poll_at: Instant,
    retry_attempt: u32,
    blocked_permanent: bool,
}

impl Worker {
    fn new(client: DesktopClient, events: Sender<ClientSnapshot>) -> Self {
        let now = Instant::now();
        let auth = client.is_authenticated();
        Self {
            client,
            events,
            online: true,
            next_sync_at: auth.then_some(now),
            next_retry_at: None,
            next_poll_at: now + Duration::from_secs(15),
            retry_attempt: 0,
            blocked_permanent: false,
        }
    }

    async fn emit(&self) {
        match self.client.snapshot().await {
            Ok(snapshot) => {
                let _ = self.events.send(snapshot).await;
            }
            Err(error) => tracing::error!(%error, "could not build desktop snapshot"),
        }
    }

    fn schedule_debounce(&mut self) {
        if self.client.is_authenticated() && self.online {
            self.blocked_permanent = false;
            self.next_retry_at = None;
            self.next_sync_at = Some(Instant::now() + Duration::from_millis(350));
        }
    }

    async fn sync_once(&mut self) {
        self.next_sync_at = None;
        self.next_retry_at = None;
        let now = Instant::now();
        self.next_poll_at = now + Duration::from_secs(15);
        match self.client.sync_now().await {
            Ok(()) => {
                self.retry_attempt = 0;
                self.blocked_permanent = false;
                let snapshot = self.client.snapshot().await.ok();
                let pending = snapshot.as_ref().map(|s| s.pending_count).unwrap_or(0);
                if let Some(snapshot) = snapshot {
                    let _ = self.events.send(snapshot).await;
                }
                if pending > 0 && self.client.is_authenticated() && self.online {
                    self.next_sync_at = Some(Instant::now() + Duration::from_millis(40));
                }
            }
            Err(error) => {
                if error.unauthorized {
                    self.retry_attempt = 0;
                    self.blocked_permanent = false;
                } else if error.retryable {
                    self.retry_attempt = self.retry_attempt.saturating_add(1);
                    let delay_ms = 2_000u64
                        .saturating_mul(1u64 << self.retry_attempt.saturating_sub(1).min(4))
                        .min(30_000);
                    self.next_retry_at = Some(Instant::now() + Duration::from_millis(delay_ms));
                } else {
                    self.retry_attempt = 0;
                    self.blocked_permanent = true;
                }
                self.emit().await;
                tracing::warn!(error = %error.message, retryable = error.retryable, "desktop sync failed");
            }
        }
    }

    async fn handle_mutation_result(
        &mut self,
        result: Result<(), kernote_desktop_core::CoreError>,
    ) {
        if let Err(error) = result {
            tracing::warn!(%error, "local mutation failed");
            let _ = self
                .events
                .send(self.client.snapshot().await.unwrap_or_default())
                .await;
            return;
        }
        self.schedule_debounce();
        self.emit().await;
    }

    async fn handle(&mut self, command: Command) {
        match command {
            Command::CreateItem(write) => {
                let result = self.client.store().create_item(&write).await.map(|_| ());
                self.handle_mutation_result(result).await;
            }
            Command::ReplaceItem { id, write } => {
                let result = self
                    .client
                    .store()
                    .replace_item(&id, &write)
                    .await
                    .map(|_| ());
                self.handle_mutation_result(result).await;
            }
            Command::DeleteItem(id) => {
                let result = self.client.store().delete_item(&id).await;
                self.handle_mutation_result(result).await;
            }
            Command::ToggleDone(id) => {
                let result = self.client.store().toggle_done(&id).await;
                self.handle_mutation_result(result).await;
            }
            Command::TogglePin(id) => {
                let result = self.client.store().toggle_pin(&id).await;
                self.handle_mutation_result(result).await;
            }
            Command::ToggleChecklistEntry { id, entry_id } => {
                let result = self
                    .client
                    .store()
                    .toggle_checklist_entry(&id, &entry_id)
                    .await;
                self.handle_mutation_result(result).await;
            }
            Command::CreateRule(write) => {
                let result = self.client.store().create_rule(&write).await.map(|_| ());
                self.handle_mutation_result(result).await;
            }
            Command::UpdateRule { id, write } => {
                let result = self
                    .client
                    .store()
                    .update_rule(&id, &write)
                    .await
                    .map(|_| ());
                self.handle_mutation_result(result).await;
            }
            Command::ToggleRule(id) => {
                let result = self.client.store().toggle_rule_enabled(&id).await;
                self.handle_mutation_result(result).await;
            }
            Command::DeleteRule(id) => {
                let result = self.client.store().delete_rule(&id).await;
                self.handle_mutation_result(result).await;
            }
            Command::SetNotificationRead { id, read } => {
                let result = self.client.store().set_notification_read(&id, read).await;
                self.handle_mutation_result(result).await;
            }
            Command::MarkAllNotificationsRead => {
                let result = self.client.store().mark_all_notifications_read().await;
                self.handle_mutation_result(result).await;
            }
            Command::SetSettings { theme, accent } => {
                let result = self.client.store().set_settings(theme, accent).await;
                self.handle_mutation_result(result).await;
            }
            Command::SetServerUrl { url, reply } => {
                let result = self
                    .client
                    .set_server_url(&url)
                    .await
                    .map(|_| ())
                    .map_err(|error| error.user_message());
                let _ = reply.send(result);
                self.emit().await;
            }
            Command::Login {
                email,
                password,
                reply,
            } => {
                let result = self
                    .client
                    .login(&email, &password)
                    .await
                    .map_err(|error| error.user_message());
                if result.is_ok() {
                    self.retry_attempt = 0;
                    self.blocked_permanent = false;
                    self.next_poll_at = Instant::now() + Duration::from_secs(15);
                    if self.online {
                        self.next_sync_at = Some(Instant::now());
                    }
                }
                let _ = reply.send(result);
                self.emit().await;
            }
            Command::Register {
                email,
                password,
                name,
                reply,
            } => {
                let result = self
                    .client
                    .register(&email, &password, name)
                    .await
                    .map_err(|error| error.user_message());
                if result.is_ok() {
                    self.retry_attempt = 0;
                    self.blocked_permanent = false;
                    self.next_poll_at = Instant::now() + Duration::from_secs(15);
                    if self.online {
                        self.next_sync_at = Some(Instant::now());
                    }
                }
                let _ = reply.send(result);
                self.emit().await;
            }
            Command::Logout { reply } => {
                if self.client.is_authenticated() && self.online {
                    let pending = self
                        .client
                        .snapshot()
                        .await
                        .map(|snapshot| snapshot.pending_count)
                        .unwrap_or(0);
                    if pending > 0 {
                        self.sync_once().await;
                    }
                }
                let pending = self
                    .client
                    .snapshot()
                    .await
                    .map(|snapshot| snapshot.pending_count)
                    .unwrap_or(0);
                if pending > 0 {
                    let _ = reply.send(Err(format!(
                        "{pending} changes could not be synced yet. Try again before signing out."
                    )));
                    self.emit().await;
                    return;
                }
                let result = self
                    .client
                    .logout()
                    .await
                    .map_err(|error| error.user_message());
                if result.is_ok() {
                    self.next_sync_at = None;
                    self.next_retry_at = None;
                    self.retry_attempt = 0;
                    self.blocked_permanent = false;
                }
                let _ = reply.send(result);
                self.emit().await;
            }
            Command::ResendVerification { reply } => {
                let result = self
                    .client
                    .resend_verification()
                    .await
                    .map_err(|error| error.user_message());
                let _ = reply.send(result);
            }
            Command::SyncNow => {
                self.blocked_permanent = false;
                self.retry_attempt = 0;
                self.next_retry_at = None;
                if self.client.is_authenticated() && self.online {
                    self.sync_once().await;
                } else {
                    self.emit().await;
                }
            }
            Command::SetOnline(online) => {
                self.online = online;
                self.client.set_online(online);
                if online {
                    self.blocked_permanent = false;
                    self.next_retry_at = None;
                    if self.client.is_authenticated() {
                        self.next_sync_at = Some(Instant::now());
                    }
                }
                self.emit().await;
            }
        }
    }

    async fn run(mut self, commands: Receiver<Command>) {
        self.emit().await;
        loop {
            let poll_enabled =
                self.online && self.client.is_authenticated() && !self.blocked_permanent;
            let mut deadline = [self.next_sync_at, self.next_retry_at]
                .into_iter()
                .flatten()
                .min();
            if poll_enabled {
                deadline =
                    Some(deadline.map_or(self.next_poll_at, |value| value.min(self.next_poll_at)));
            }
            let sleep = async {
                match deadline {
                    Some(deadline) => {
                        tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)).await
                    }
                    None => std::future::pending::<()>().await,
                }
            };
            tokio::select! {
                command = commands.recv() => {
                    match command {
                        Ok(command) => self.handle(command).await,
                        Err(_) => break,
                    }
                }
                _ = sleep => {
                    let now = Instant::now();
                    let due_sync = self.next_sync_at.is_some_and(|at| at <= now);
                    let due_retry = self.next_retry_at.is_some_and(|at| at <= now);
                    let due_poll = self.online
                        && self.client.is_authenticated()
                        && !self.blocked_permanent
                        && self.next_poll_at <= now;
                    if due_sync || due_retry || due_poll {
                        if self.client.is_authenticated() && self.online && !self.blocked_permanent {
                            self.sync_once().await;
                        } else {
                            self.next_sync_at = None;
                            self.next_retry_at = None;
                            if due_poll {
                                self.next_poll_at = now + Duration::from_secs(15);
                            }
                        }
                    }
                }
            }
        }
    }
}

pub async fn await_reply(reply: oneshot::Receiver<Result<(), String>>) -> Result<(), String> {
    match reply.await {
        Ok(result) => result,
        Err(_) => Err("The background service stopped.".into()),
    }
}

#[allow(dead_code)]
fn _keep_error_type(_: SyncRunError) {}
