//! Offline-first local SQLite store with a coalesced sync outbox.
//!
//! Behavior mirrors the web client's `KernoteStore`: local mutations are
//! optimistic and persisted atomically with one outbox mutation per entity;
//! `apply_sync` resolves the pushed snapshot against newer local edits and
//! applies authoritative server entities.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use kernote_core::{
    AccentColor, Item, ItemWrite, LabelColor, Notification, Rule, RuleWrite, SyncEntity,
    SyncMutation, SyncOutcome, SyncRequest, SyncResponse, SyncResult, ThemePreference,
    UserSettings, UserSettingsWrite,
};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{SqlitePool, Transaction};

use crate::error::CoreError;
use crate::normalize::{
    derive_label_colors, item_write_has_content, new_id, normalize_item_write,
    normalize_rule_write, optimistic_item_from_write, optimistic_rule_from_write,
    settings_from_preferences, write_from_item, write_from_rule,
};

const META_CURSOR: &str = "cursor";
const META_LAST_SYNCED_AT: &str = "last_synced_at";
const META_SETTINGS: &str = "settings";
const META_LOCAL_THEME: &str = "local_theme";
const META_LOCAL_ACCENT: &str = "local_accent";

const ITEM_ENTITY: &str = "item";
const RULE_ENTITY: &str = "rule";
const NOTIFICATION_ENTITY: &str = "notification";
const SETTINGS_ENTITY: &str = "settings";
const SETTINGS_ID: &str = "settings";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutboxEntry {
    pub key: String,
    pub token: String,
    pub entity: SyncEntity,
    pub entity_id: String,
    pub base_version: Option<i64>,
    pub mutation: SyncMutation,
    pub queued_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct StoreView {
    pub items: Vec<Item>,
    pub rules: Vec<Rule>,
    pub notifications: Vec<Notification>,
    pub settings: Option<UserSettings>,
    pub local_theme: ThemePreference,
    pub local_accent: AccentColor,
    pub label_colors: BTreeMap<String, LabelColor>,
    pub outbox_count: usize,
    pub cursor: i64,
    pub last_synced_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default)]
struct RawState {
    items: HashMap<String, Item>,
    rules: HashMap<String, Rule>,
    notifications: HashMap<String, Notification>,
    outbox: HashMap<String, OutboxEntry>,
    settings: Option<UserSettings>,
    cursor: i64,
    last_synced_at: Option<DateTime<Utc>>,
    local_theme: ThemePreference,
    local_accent: AccentColor,
}

pub struct LocalStore {
    pool: SqlitePool,
}

impl LocalStore {
    pub async fn open(path: &Path) -> Result<Self, CoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| CoreError::Storage(error.to_string()))?;
        }
        let options = SqliteConnectOptions::from_str(&path.to_string_lossy())?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        Self::from_pool(pool).await
    }

    pub async fn open_in_memory() -> Result<Self, CoreError> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        Self::from_pool(pool).await
    }

    async fn from_pool(pool: SqlitePool) -> Result<Self, CoreError> {
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    pub async fn get_meta(&self, key: &str) -> Result<Option<String>, CoreError> {
        let value: Option<String> = sqlx::query_scalar("SELECT value FROM meta WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;
        Ok(value)
    }

    pub async fn set_meta(&self, key: &str, value: &str) -> Result<(), CoreError> {
        sqlx::query(
            "INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn delete_meta(&self, key: &str) -> Result<(), CoreError> {
        sqlx::query("DELETE FROM meta WHERE key = ?")
            .bind(key)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn load_raw(&self) -> Result<RawState, CoreError> {
        let mut state = RawState::default();
        let rows: Vec<(String,)> = sqlx::query_as("SELECT data FROM items")
            .fetch_all(&self.pool)
            .await?;
        for (data,) in rows {
            let item: Item = serde_json::from_str(&data)?;
            state.items.insert(item.id.clone(), item);
        }
        let rows: Vec<(String,)> = sqlx::query_as("SELECT data FROM rules")
            .fetch_all(&self.pool)
            .await?;
        for (data,) in rows {
            let rule: Rule = serde_json::from_str(&data)?;
            state.rules.insert(rule.id.clone(), rule);
        }
        let rows: Vec<(String,)> = sqlx::query_as("SELECT data FROM notifications")
            .fetch_all(&self.pool)
            .await?;
        for (data,) in rows {
            let notification: Notification = serde_json::from_str(&data)?;
            state
                .notifications
                .insert(notification.id.clone(), notification);
        }
        let rows: Vec<(String, i64)> =
            sqlx::query_as("SELECT data, queued_at FROM outbox ORDER BY queued_at ASC, key ASC")
                .fetch_all(&self.pool)
                .await?;
        for (data, _) in rows {
            let entry: OutboxEntry = serde_json::from_str(&data)?;
            state.outbox.insert(entry.key.clone(), entry);
        }
        if let Some(value) = self.get_meta(META_CURSOR).await? {
            state.cursor = value.parse().unwrap_or(0);
        }
        if let Some(value) = self.get_meta(META_LAST_SYNCED_AT).await? {
            state.last_synced_at = DateTime::parse_from_rfc3339(&value)
                .ok()
                .map(|value| value.with_timezone(&Utc));
        }
        if let Some(value) = self.get_meta(META_SETTINGS).await? {
            state.settings = serde_json::from_str(&value).ok().flatten();
        }
        state.local_theme = self
            .get_meta(META_LOCAL_THEME)
            .await?
            .and_then(|value| serde_json::from_str(&value).ok())
            .unwrap_or_default();
        state.local_accent = self
            .get_meta(META_LOCAL_ACCENT)
            .await?
            .and_then(|value| serde_json::from_str(&value).ok())
            .unwrap_or_default();
        Ok(state)
    }

    async fn persist_diff(
        &self,
        old: &RawState,
        new: &RawState,
        meta_puts: Vec<(String, Option<String>)>,
    ) -> Result<(), CoreError> {
        let mut tx = self.pool.begin().await?;

        for (id, item) in &new.items {
            if old.items.get(id) != Some(item) {
                let data = serde_json::to_string(item)?;
                sqlx::query(
                    "INSERT INTO items (id, data) VALUES (?, ?) ON CONFLICT(id) DO UPDATE SET data = excluded.data",
                )
                .bind(id)
                .bind(data)
                .execute(&mut *tx)
                .await?;
            }
        }
        for id in old.items.keys() {
            if !new.items.contains_key(id) {
                sqlx::query("DELETE FROM items WHERE id = ?")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        for (id, rule) in &new.rules {
            if old.rules.get(id) != Some(rule) {
                let data = serde_json::to_string(rule)?;
                sqlx::query(
                    "INSERT INTO rules (id, data) VALUES (?, ?) ON CONFLICT(id) DO UPDATE SET data = excluded.data",
                )
                .bind(id)
                .bind(data)
                .execute(&mut *tx)
                .await?;
            }
        }
        for id in old.rules.keys() {
            if !new.rules.contains_key(id) {
                sqlx::query("DELETE FROM rules WHERE id = ?")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        for (id, notification) in &new.notifications {
            if old.notifications.get(id) != Some(notification) {
                let data = serde_json::to_string(notification)?;
                sqlx::query(
                    "INSERT INTO notifications (id, data) VALUES (?, ?) ON CONFLICT(id) DO UPDATE SET data = excluded.data",
                )
                .bind(id)
                .bind(data)
                .execute(&mut *tx)
                .await?;
            }
        }
        for id in old.notifications.keys() {
            if !new.notifications.contains_key(id) {
                sqlx::query("DELETE FROM notifications WHERE id = ?")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        for (key, entry) in &new.outbox {
            if old.outbox.get(key) != Some(entry) {
                let data = serde_json::to_string(entry)?;
                sqlx::query(
                    "INSERT INTO outbox (key, data, queued_at) VALUES (?, ?, ?) ON CONFLICT(key) DO UPDATE SET data = excluded.data, queued_at = excluded.queued_at",
                )
                .bind(key)
                .bind(data)
                .bind(entry.queued_at)
                .execute(&mut *tx)
                .await?;
            }
        }
        for key in old.outbox.keys() {
            if !new.outbox.contains_key(key) {
                sqlx::query("DELETE FROM outbox WHERE key = ?")
                    .bind(key)
                    .execute(&mut *tx)
                    .await?;
            }
        }

        for (key, value) in meta_puts {
            set_meta_tx(&mut tx, &key, value).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn view(&self) -> Result<StoreView, CoreError> {
        let state = self.load_raw().await?;
        let mut items: Vec<Item> = state
            .items
            .into_values()
            .filter(|item| item.deleted_at.is_none())
            .collect();
        items.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut rules: Vec<Rule> = state
            .rules
            .into_values()
            .filter(|rule| rule.deleted_at.is_none())
            .collect();
        rules.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut notifications: Vec<Notification> = state
            .notifications
            .into_values()
            .filter(|notification| notification.deleted_at.is_none())
            .collect();
        notifications.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(StoreView {
            label_colors: derive_label_colors(&items),
            items,
            rules,
            notifications,
            settings: state.settings,
            local_theme: state.local_theme,
            local_accent: state.local_accent,
            outbox_count: state.outbox.len(),
            cursor: state.cursor,
            last_synced_at: state.last_synced_at,
        })
    }

    pub async fn outbox_snapshot(&self) -> Result<Vec<OutboxEntry>, CoreError> {
        let state = self.load_raw().await?;
        let mut entries: Vec<OutboxEntry> = state.outbox.into_values().collect();
        entries.sort_by(|a, b| {
            a.queued_at
                .cmp(&b.queued_at)
                .then_with(|| a.key.cmp(&b.key))
        });
        Ok(entries)
    }

    pub async fn cursor(&self) -> Result<i64, CoreError> {
        Ok(self.load_raw().await?.cursor)
    }

    // ---- Item actions -----------------------------------------------------

    pub async fn create_item(&self, write: &ItemWrite) -> Result<Item, CoreError> {
        let normalized = normalize_item_write(write);
        if !item_write_has_content(&normalized) {
            return Err(CoreError::Validation(
                "an item needs a title, body, or at least one checklist entry".into(),
            ));
        }
        let mut state = self.load_raw().await?;
        let old = state.clone();
        let id = new_id();
        let now = Utc::now();
        let item = optimistic_item_from_write(&id, &normalized, None, now);
        let entry = make_entry(
            &state,
            SyncEntity::Item,
            &id,
            None,
            SyncMutation::UpsertItem {
                id: id.clone(),
                base_version: None,
                item: normalized,
            },
            None,
        );
        state.items.insert(id.clone(), item.clone());
        state.outbox.insert(entry.key.clone(), entry);
        self.persist_diff(&old, &state, vec![]).await?;
        Ok(item)
    }

    pub async fn replace_item(
        &self,
        id: &str,
        write: &ItemWrite,
    ) -> Result<Option<Item>, CoreError> {
        let mut state = self.load_raw().await?;
        let Some(existing) = state.items.get(id).cloned() else {
            return Ok(None);
        };
        if existing.deleted_at.is_some() {
            return Ok(None);
        }
        let normalized = normalize_item_write(write);
        if !item_write_has_content(&normalized) {
            return Err(CoreError::Validation(
                "an item needs a title, body, or at least one checklist entry".into(),
            ));
        }
        let old = state.clone();
        let now = Utc::now();
        let updated = optimistic_item_from_write(id, &normalized, Some(&existing), now);
        let key = entity_key(SyncEntity::Item, id);
        let pending = state.outbox.get(&key).cloned();
        let base_version = pending
            .as_ref()
            .map(|entry| entry.base_version)
            .unwrap_or_else(|| (existing.version > 0).then_some(existing.version));
        let entry = make_entry(
            &state,
            SyncEntity::Item,
            id,
            base_version,
            SyncMutation::UpsertItem {
                id: id.to_owned(),
                base_version,
                item: normalized,
            },
            pending.as_ref(),
        );
        state.items.insert(id.to_owned(), updated.clone());
        state.outbox.insert(entry.key.clone(), entry);
        self.persist_diff(&old, &state, vec![]).await?;
        Ok(Some(updated))
    }

    pub async fn delete_item(&self, id: &str) -> Result<(), CoreError> {
        let mut state = self.load_raw().await?;
        let Some(existing) = state.items.get(id).cloned() else {
            return Ok(());
        };
        if existing.deleted_at.is_some() {
            return Ok(());
        }
        let old = state.clone();
        let key = entity_key(SyncEntity::Item, id);
        let pending = state.outbox.get(&key).cloned();
        let base_version = pending
            .as_ref()
            .map(|entry| entry.base_version)
            .unwrap_or_else(|| (existing.version > 0).then_some(existing.version));
        let now = Utc::now();
        let mut tombstone = existing;
        tombstone.deleted_at = Some(now);
        tombstone.updated_at = now;
        let entry = make_entry(
            &state,
            SyncEntity::Item,
            id,
            base_version,
            SyncMutation::DeleteItem {
                id: id.to_owned(),
                base_version,
            },
            pending.as_ref(),
        );
        state.items.insert(id.to_owned(), tombstone);
        state.outbox.insert(entry.key.clone(), entry);
        self.persist_diff(&old, &state, vec![]).await?;
        Ok(())
    }

    pub async fn toggle_done(&self, id: &str) -> Result<(), CoreError> {
        let state = self.load_raw().await?;
        let Some(item) = state
            .items
            .get(id)
            .filter(|item| item.deleted_at.is_none())
            .cloned()
        else {
            return Ok(());
        };
        let mut write = write_from_item(&item);
        write.status = Some(if item.status == kernote_core::ItemStatus::Done {
            kernote_core::ItemStatus::Todo
        } else {
            kernote_core::ItemStatus::Done
        });
        self.replace_item(id, &write).await?;
        Ok(())
    }

    pub async fn toggle_pin(&self, id: &str) -> Result<(), CoreError> {
        let state = self.load_raw().await?;
        let Some(item) = state
            .items
            .get(id)
            .filter(|item| item.deleted_at.is_none())
            .cloned()
        else {
            return Ok(());
        };
        let mut write = write_from_item(&item);
        write.pinned = Some(!item.pinned);
        self.replace_item(id, &write).await?;
        Ok(())
    }

    pub async fn set_archived(&self, id: &str, archived: bool) -> Result<(), CoreError> {
        let state = self.load_raw().await?;
        let Some(item) = state
            .items
            .get(id)
            .filter(|item| item.deleted_at.is_none())
            .cloned()
        else {
            return Ok(());
        };
        let mut write = write_from_item(&item);
        write.archived = Some(archived);
        self.replace_item(id, &write).await?;
        Ok(())
    }

    pub async fn toggle_checklist_entry(&self, id: &str, entry_id: &str) -> Result<(), CoreError> {
        let state = self.load_raw().await?;
        let Some(item) = state
            .items
            .get(id)
            .filter(|item| item.deleted_at.is_none())
            .cloned()
        else {
            return Ok(());
        };
        let mut write = write_from_item(&item);
        if let Some(entries) = write.checklist.as_mut() {
            for entry in entries {
                if entry.id == entry_id {
                    entry.done = !entry.done;
                }
            }
        }
        self.replace_item(id, &write).await?;
        Ok(())
    }

    pub async fn apply_label_color(
        &self,
        label: &str,
        color: Option<LabelColor>,
    ) -> Result<(), CoreError> {
        let state = self.load_raw().await?;
        let key = label.to_lowercase();
        let ids: Vec<String> = state
            .items
            .values()
            .filter(|item| item.deleted_at.is_none())
            .filter(|item| {
                item.labels
                    .iter()
                    .any(|existing| existing.to_lowercase() == key)
            })
            .filter(|item| item.label_colors.get(&key).copied() != color)
            .map(|item| item.id.clone())
            .collect();
        for id in ids {
            let state = self.load_raw().await?;
            let Some(item) = state.items.get(&id).cloned() else {
                continue;
            };
            let mut write = write_from_item(&item);
            let mut colors = write.label_colors.take().unwrap_or_default();
            match color {
                Some(color) => {
                    colors.insert(key.clone(), color);
                }
                None => {
                    colors.remove(&key);
                }
            }
            write.label_colors = Some(colors);
            self.replace_item(&id, &write).await?;
        }
        Ok(())
    }

    // ---- Rule actions -----------------------------------------------------

    pub async fn create_rule(&self, write: &RuleWrite) -> Result<Rule, CoreError> {
        let normalized = normalize_rule_write(write);
        if normalized.name.is_empty() {
            return Err(CoreError::Validation("name cannot be empty".into()));
        }
        let mut normalized_for_server = normalized.clone();
        // Keep the local validation identical to the server contract.
        normalized_for_server.normalize_and_validate()?;
        let normalized = normalize_rule_write(&normalized_for_server);
        let mut state = self.load_raw().await?;
        let old = state.clone();
        let id = new_id();
        let now = Utc::now();
        let rule = optimistic_rule_from_write(&id, &normalized, None, now);
        let entry = make_entry(
            &state,
            SyncEntity::Rule,
            &id,
            None,
            SyncMutation::UpsertRule {
                id: id.clone(),
                base_version: None,
                rule: normalized,
            },
            None,
        );
        state.rules.insert(id.clone(), rule.clone());
        state.outbox.insert(entry.key.clone(), entry);
        self.persist_diff(&old, &state, vec![]).await?;
        Ok(rule)
    }

    pub async fn update_rule(
        &self,
        id: &str,
        write: &RuleWrite,
    ) -> Result<Option<Rule>, CoreError> {
        let mut state = self.load_raw().await?;
        let Some(existing) = state.rules.get(id).cloned() else {
            return Ok(None);
        };
        if existing.deleted_at.is_some() {
            return Ok(None);
        }
        let mut normalized_for_server = normalize_rule_write(write);
        if normalized_for_server.name.is_empty() {
            return Err(CoreError::Validation("name cannot be empty".into()));
        }
        normalized_for_server.normalize_and_validate()?;
        let normalized = normalize_rule_write(&normalized_for_server);
        let old = state.clone();
        let now = Utc::now();
        let updated = optimistic_rule_from_write(id, &normalized, Some(&existing), now);
        let key = entity_key(SyncEntity::Rule, id);
        let pending = state.outbox.get(&key).cloned();
        let base_version = pending
            .as_ref()
            .map(|entry| entry.base_version)
            .unwrap_or_else(|| (existing.version > 0).then_some(existing.version));
        let entry = make_entry(
            &state,
            SyncEntity::Rule,
            id,
            base_version,
            SyncMutation::UpsertRule {
                id: id.to_owned(),
                base_version,
                rule: normalized,
            },
            pending.as_ref(),
        );
        state.rules.insert(id.to_owned(), updated.clone());
        state.outbox.insert(entry.key.clone(), entry);
        self.persist_diff(&old, &state, vec![]).await?;
        Ok(Some(updated))
    }

    pub async fn toggle_rule_enabled(&self, id: &str) -> Result<(), CoreError> {
        let state = self.load_raw().await?;
        let Some(rule) = state
            .rules
            .get(id)
            .filter(|rule| rule.deleted_at.is_none())
            .cloned()
        else {
            return Ok(());
        };
        let mut write = write_from_rule(&rule);
        write.enabled = Some(!rule.enabled);
        self.update_rule(id, &write).await?;
        Ok(())
    }

    pub async fn delete_rule(&self, id: &str) -> Result<(), CoreError> {
        let mut state = self.load_raw().await?;
        let Some(existing) = state.rules.get(id).cloned() else {
            return Ok(());
        };
        if existing.deleted_at.is_some() {
            return Ok(());
        }
        let old = state.clone();
        let key = entity_key(SyncEntity::Rule, id);
        let pending = state.outbox.get(&key).cloned();
        let base_version = pending
            .as_ref()
            .map(|entry| entry.base_version)
            .unwrap_or_else(|| (existing.version > 0).then_some(existing.version));
        let now = Utc::now();
        let mut tombstone = existing;
        tombstone.deleted_at = Some(now);
        tombstone.updated_at = now;
        let entry = make_entry(
            &state,
            SyncEntity::Rule,
            id,
            base_version,
            SyncMutation::DeleteRule {
                id: id.to_owned(),
                base_version,
            },
            pending.as_ref(),
        );
        state.rules.insert(id.to_owned(), tombstone);
        state.outbox.insert(entry.key.clone(), entry);
        self.persist_diff(&old, &state, vec![]).await?;
        Ok(())
    }

    // ---- Notification actions --------------------------------------------

    pub async fn set_notification_read(&self, id: &str, read: bool) -> Result<(), CoreError> {
        let mut state = self.load_raw().await?;
        let Some(existing) = state.notifications.get(id).cloned() else {
            return Ok(());
        };
        if existing.deleted_at.is_some() {
            return Ok(());
        }
        if (read && existing.read_at.is_some()) || (!read && existing.read_at.is_none()) {
            return Ok(());
        }
        let old = state.clone();
        let now = Utc::now();
        let mut updated = existing;
        updated.read_at = read.then_some(now);
        let key = entity_key(SyncEntity::Notification, id);
        let pending = state.outbox.get(&key).cloned();
        let entry = make_entry(
            &state,
            SyncEntity::Notification,
            id,
            None,
            SyncMutation::MarkNotificationRead {
                id: id.to_owned(),
                read,
            },
            pending.as_ref(),
        );
        state.notifications.insert(id.to_owned(), updated);
        state.outbox.insert(entry.key.clone(), entry);
        self.persist_diff(&old, &state, vec![]).await?;
        Ok(())
    }

    pub async fn mark_all_notifications_read(&self) -> Result<(), CoreError> {
        let state = self.load_raw().await?;
        let ids: Vec<String> = state
            .notifications
            .values()
            .filter(|notification| {
                notification.deleted_at.is_none() && notification.read_at.is_none()
            })
            .map(|notification| notification.id.clone())
            .collect();
        for id in ids {
            self.set_notification_read(&id, true).await?;
        }
        Ok(())
    }

    // ---- Account settings ------------------------------------------------

    pub async fn set_settings(
        &self,
        theme: ThemePreference,
        accent: AccentColor,
    ) -> Result<(), CoreError> {
        let mut state = self.load_raw().await?;
        if let Some(current) = &state.settings {
            if current.theme == theme && current.accent == accent {
                return Ok(());
            }
        }
        let old = state.clone();
        let now = Utc::now();
        let key = entity_key(SyncEntity::Settings, SETTINGS_ID);
        let pending = state.outbox.get(&key).cloned();
        let base_version = pending
            .as_ref()
            .map(|entry| entry.base_version)
            .unwrap_or_else(|| {
                state
                    .settings
                    .as_ref()
                    .filter(|settings| settings.version > 0)
                    .map(|settings| settings.version)
            });
        let settings = settings_from_preferences(theme, accent, state.settings.as_ref(), now);
        let entry = make_entry(
            &state,
            SyncEntity::Settings,
            SETTINGS_ID,
            base_version,
            SyncMutation::UpsertSettings {
                base_version,
                settings: UserSettingsWrite {
                    theme: Some(theme),
                    accent: Some(accent),
                },
            },
            pending.as_ref(),
        );
        state.settings = Some(settings.clone());
        state.local_theme = theme;
        state.local_accent = accent;
        state.outbox.insert(entry.key.clone(), entry);
        self.persist_diff(
            &old,
            &state,
            vec![
                (
                    META_SETTINGS.into(),
                    Some(serde_json::to_string(&Some(settings))?),
                ),
                (
                    META_LOCAL_THEME.into(),
                    Some(serde_json::to_string(&theme)?),
                ),
                (
                    META_LOCAL_ACCENT.into(),
                    Some(serde_json::to_string(&accent)?),
                ),
            ],
        )
        .await?;
        Ok(())
    }

    // ---- Sync state transitions ------------------------------------------

    pub async fn reset_cursor_for_resync(&self) -> Result<(), CoreError> {
        let mut state = self.load_raw().await?;
        let old = state.clone();
        state.cursor = 0;
        self.persist_diff(&old, &state, vec![(META_CURSOR.into(), Some("0".into()))])
            .await?;
        Ok(())
    }

    pub async fn adopt_local_data_for_account(&self) -> Result<(), CoreError> {
        let state = self.load_raw().await?;
        let old = state.clone();
        let now = Utc::now();
        let mut next = RawState {
            local_theme: state.local_theme,
            local_accent: state.local_accent,
            ..Default::default()
        };
        let mut queue = Utc::now().timestamp_millis();
        for existing in state.outbox.values() {
            queue = queue.max(existing.queued_at + 1);
        }
        let mut items: Vec<Item> = state
            .items
            .values()
            .filter(|item| item.deleted_at.is_none())
            .cloned()
            .map(|mut item| {
                item.version = 0;
                item
            })
            .collect();
        items.sort_by(|a, b| a.id.cmp(&b.id));
        for item in items {
            let write = normalize_item_write(&write_from_item(&item));
            let key = entity_key(SyncEntity::Item, &item.id);
            next.outbox.insert(
                key.clone(),
                OutboxEntry {
                    key,
                    token: new_id(),
                    entity: SyncEntity::Item,
                    entity_id: item.id.clone(),
                    base_version: None,
                    mutation: SyncMutation::UpsertItem {
                        id: item.id.clone(),
                        base_version: None,
                        item: write,
                    },
                    queued_at: queue,
                },
            );
            queue += 1;
            next.items.insert(item.id.clone(), item);
        }
        let mut rules: Vec<Rule> = state
            .rules
            .values()
            .filter(|rule| rule.deleted_at.is_none())
            .cloned()
            .map(|mut rule| {
                rule.version = 0;
                rule
            })
            .collect();
        rules.sort_by(|a, b| a.id.cmp(&b.id));
        for rule in rules {
            let write = normalize_rule_write(&write_from_rule(&rule));
            let key = entity_key(SyncEntity::Rule, &rule.id);
            next.outbox.insert(
                key.clone(),
                OutboxEntry {
                    key,
                    token: new_id(),
                    entity: SyncEntity::Rule,
                    entity_id: rule.id.clone(),
                    base_version: None,
                    mutation: SyncMutation::UpsertRule {
                        id: rule.id.clone(),
                        base_version: None,
                        rule: write,
                    },
                    queued_at: queue,
                },
            );
            queue += 1;
            next.rules.insert(rule.id.clone(), rule);
        }
        let settings = match state.settings.as_ref() {
            Some(settings) => Some(UserSettings {
                theme: settings.theme,
                accent: settings.accent,
                version: 0,
                updated_at: now,
            }),
            None => Some(settings_from_preferences(
                state.local_theme,
                state.local_accent,
                None,
                now,
            )),
        };
        if let Some(settings) = settings.clone() {
            let key = entity_key(SyncEntity::Settings, SETTINGS_ID);
            next.outbox.insert(
                key.clone(),
                OutboxEntry {
                    key,
                    token: new_id(),
                    entity: SyncEntity::Settings,
                    entity_id: SETTINGS_ID.to_owned(),
                    base_version: None,
                    mutation: SyncMutation::UpsertSettings {
                        base_version: None,
                        settings: UserSettingsWrite {
                            theme: Some(settings.theme),
                            accent: Some(settings.accent),
                        },
                    },
                    queued_at: queue,
                },
            );
        }
        next.settings = settings.clone();
        next.cursor = 0;
        next.last_synced_at = None;
        next.local_theme = settings
            .as_ref()
            .map(|settings| settings.theme)
            .unwrap_or(state.local_theme);
        next.local_accent = settings
            .as_ref()
            .map(|settings| settings.accent)
            .unwrap_or(state.local_accent);
        self.persist_diff(
            &old,
            &next,
            vec![
                (META_CURSOR.into(), Some("0".into())),
                (META_LAST_SYNCED_AT.into(), None),
                (
                    META_SETTINGS.into(),
                    Some(serde_json::to_string(&next.settings)?),
                ),
                (
                    META_LOCAL_THEME.into(),
                    Some(serde_json::to_string(&next.local_theme)?),
                ),
                (
                    META_LOCAL_ACCENT.into(),
                    Some(serde_json::to_string(&next.local_accent)?),
                ),
            ],
        )
        .await?;
        Ok(())
    }

    pub async fn reset_for_anonymous(&self) -> Result<(), CoreError> {
        let state = self.load_raw().await?;
        let old = state.clone();
        let next = RawState {
            local_theme: state.local_theme,
            local_accent: state.local_accent,
            ..Default::default()
        };
        self.persist_diff(
            &old,
            &next,
            vec![
                (META_CURSOR.into(), Some("0".into())),
                (META_LAST_SYNCED_AT.into(), None),
                (META_SETTINGS.into(), None),
            ],
        )
        .await?;
        Ok(())
    }

    /// Apply a server sync response and resolve the pushed outbox snapshot.
    pub async fn apply_sync(
        &self,
        response: &SyncResponse,
        pushed: &[OutboxEntry],
    ) -> Result<(), CoreError> {
        let old = self.load_raw().await?;
        let mut state = old.clone();
        let mut queue_clock = Utc::now().timestamp_millis();
        for entry in old.outbox.values() {
            queue_clock = queue_clock.max(entry.queued_at + 1);
        }

        let mut ordered_results: Vec<&SyncResult> = response.results.iter().collect();
        ordered_results.sort_by_key(|result| result.mutation_index);
        for result in ordered_results {
            let Some(pushed_entry) = pushed.get(result.mutation_index) else {
                continue;
            };
            let current = state.outbox.get(&pushed_entry.key).cloned();
            if result.outcome == SyncOutcome::Applied {
                match current {
                    None => {
                        if let (Some(version), SyncMutation::UpsertItem { id, item, .. }) =
                            (result.version, &pushed_entry.mutation)
                        {
                            let key = entity_key(SyncEntity::Item, id);
                            let mutation = SyncMutation::DeleteItem {
                                id: id.clone(),
                                base_version: Some(version),
                            };
                            state.outbox.insert(
                                key.clone(),
                                OutboxEntry {
                                    key,
                                    token: new_id(),
                                    entity: SyncEntity::Item,
                                    entity_id: id.clone(),
                                    base_version: Some(version),
                                    mutation,
                                    queued_at: queue_clock,
                                },
                            );
                            queue_clock += 1;
                            let _ = item;
                        } else if let (Some(version), SyncMutation::UpsertRule { id, rule, .. }) =
                            (result.version, &pushed_entry.mutation)
                        {
                            let key = entity_key(SyncEntity::Rule, id);
                            let mutation = SyncMutation::DeleteRule {
                                id: id.clone(),
                                base_version: Some(version),
                            };
                            state.outbox.insert(
                                key.clone(),
                                OutboxEntry {
                                    key,
                                    token: new_id(),
                                    entity: SyncEntity::Rule,
                                    entity_id: id.clone(),
                                    base_version: Some(version),
                                    mutation,
                                    queued_at: queue_clock,
                                },
                            );
                            queue_clock += 1;
                            let _ = rule;
                        }
                    }
                    Some(current) if current.token == pushed_entry.token => {
                        state.outbox.remove(&pushed_entry.key);
                    }
                    Some(current) => {
                        let version = result.version.or(current.base_version);
                        let mutation = rebase_mutation(&current.mutation, version);
                        let updated = OutboxEntry {
                            base_version: version.or(current.base_version),
                            mutation,
                            ..current
                        };
                        state.outbox.insert(updated.key.clone(), updated);
                    }
                }
            } else if result.entity == SyncEntity::Notification
                || current.is_none()
                || current
                    .as_ref()
                    .is_some_and(|entry| entry.token == pushed_entry.token)
            {
                state.outbox.remove(&pushed_entry.key);
            } else if let Some(current) = current {
                let authoritative = authoritative_version_for(result, response);
                let updated = match authoritative {
                    Some(version) => OutboxEntry {
                        base_version: Some(version),
                        mutation: rebase_mutation(&current.mutation, Some(version)),
                        ..current
                    },
                    None => OutboxEntry {
                        base_version: None,
                        mutation: clear_base_version(&current.mutation),
                        ..current
                    },
                };
                state.outbox.insert(updated.key.clone(), updated);
            }
        }

        let server_item_ids: std::collections::HashSet<&str> =
            response.items.iter().map(|item| item.id.as_str()).collect();
        let server_rule_ids: std::collections::HashSet<&str> =
            response.rules.iter().map(|rule| rule.id.as_str()).collect();
        let server_notification_ids: std::collections::HashSet<&str> = response
            .notifications
            .iter()
            .map(|notification| notification.id.as_str())
            .collect();

        for item in &response.items {
            if !state
                .outbox
                .contains_key(&entity_key(SyncEntity::Item, &item.id))
            {
                state.items.insert(item.id.clone(), item.clone());
            }
        }
        for rule in &response.rules {
            if !state
                .outbox
                .contains_key(&entity_key(SyncEntity::Rule, &rule.id))
            {
                state.rules.insert(rule.id.clone(), rule.clone());
            }
        }
        for notification in &response.notifications {
            if !state
                .outbox
                .contains_key(&entity_key(SyncEntity::Notification, &notification.id))
            {
                state
                    .notifications
                    .insert(notification.id.clone(), notification.clone());
            }
        }
        if let Some(settings) = &response.settings {
            if !state
                .outbox
                .contains_key(&entity_key(SyncEntity::Settings, SETTINGS_ID))
            {
                state.settings = Some(settings.clone());
                state.local_theme = settings.theme;
                state.local_accent = settings.accent;
            }
        }

        for result in response.results.iter() {
            if result.outcome == SyncOutcome::Applied {
                continue;
            }
            if state
                .outbox
                .contains_key(&entity_key(result.entity, &result.id))
            {
                continue;
            }
            match result.entity {
                SyncEntity::Item if !server_item_ids.contains(result.id.as_str()) => {
                    state.items.remove(&result.id);
                }
                SyncEntity::Rule if !server_rule_ids.contains(result.id.as_str()) => {
                    state.rules.remove(&result.id);
                }
                SyncEntity::Notification
                    if !server_notification_ids.contains(result.id.as_str()) =>
                {
                    state.notifications.remove(&result.id);
                }
                SyncEntity::Settings if response.settings.is_none() => {
                    state.settings = None;
                }
                _ => {}
            }
        }

        state.cursor = response.cursor;
        state.last_synced_at = Some(response.server_time);
        let mut meta = vec![
            (META_CURSOR.into(), Some(response.cursor.to_string())),
            (
                META_LAST_SYNCED_AT.into(),
                Some(response.server_time.to_rfc3339()),
            ),
        ];
        if old.settings != state.settings {
            meta.push((
                META_SETTINGS.into(),
                state
                    .settings
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()?,
            ));
        }
        if old.local_theme != state.local_theme {
            meta.push((
                META_LOCAL_THEME.into(),
                Some(serde_json::to_string(&state.local_theme)?),
            ));
        }
        if old.local_accent != state.local_accent {
            meta.push((
                META_LOCAL_ACCENT.into(),
                Some(serde_json::to_string(&state.local_accent)?),
            ));
        }
        self.persist_diff(&old, &state, meta).await?;
        Ok(())
    }
}

async fn set_meta_tx(
    tx: &mut Transaction<'_, sqlx::Sqlite>,
    key: &str,
    value: Option<String>,
) -> Result<(), CoreError> {
    match value {
        Some(value) => {
            sqlx::query(
                "INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )
            .bind(key)
            .bind(value)
            .execute(&mut **tx)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM meta WHERE key = ?")
                .bind(key)
                .execute(&mut **tx)
                .await?;
        }
    }
    Ok(())
}

fn entity_key(entity: SyncEntity, id: &str) -> String {
    format!(
        "{}:{}",
        match entity {
            SyncEntity::Item => ITEM_ENTITY,
            SyncEntity::Rule => RULE_ENTITY,
            SyncEntity::Notification => NOTIFICATION_ENTITY,
            SyncEntity::Settings => SETTINGS_ENTITY,
        },
        id
    )
}

fn make_entry(
    state: &RawState,
    entity: SyncEntity,
    entity_id: &str,
    base_version: Option<i64>,
    mutation: SyncMutation,
    existing: Option<&OutboxEntry>,
) -> OutboxEntry {
    let queued_at = match existing {
        Some(existing) => existing.queued_at,
        None => {
            let newest = state
                .outbox
                .values()
                .map(|entry| entry.queued_at)
                .max()
                .unwrap_or(0);
            Utc::now().timestamp_millis().max(newest + 1)
        }
    };
    let key = entity_key(entity, entity_id);
    OutboxEntry {
        key,
        token: new_id(),
        entity,
        entity_id: entity_id.to_owned(),
        base_version,
        mutation,
        queued_at,
    }
}

fn rebase_mutation(mutation: &SyncMutation, version: Option<i64>) -> SyncMutation {
    match mutation {
        SyncMutation::UpsertItem { id, item, .. } => SyncMutation::UpsertItem {
            id: id.clone(),
            base_version: version,
            item: item.clone(),
        },
        SyncMutation::DeleteItem { id, .. } => SyncMutation::DeleteItem {
            id: id.clone(),
            base_version: version,
        },
        SyncMutation::UpsertRule { id, rule, .. } => SyncMutation::UpsertRule {
            id: id.clone(),
            base_version: version,
            rule: rule.clone(),
        },
        SyncMutation::DeleteRule { id, .. } => SyncMutation::DeleteRule {
            id: id.clone(),
            base_version: version,
        },
        SyncMutation::MarkNotificationRead { id, read } => SyncMutation::MarkNotificationRead {
            id: id.clone(),
            read: *read,
        },
        SyncMutation::UpsertSettings { settings, .. } => SyncMutation::UpsertSettings {
            base_version: version,
            settings: settings.clone(),
        },
    }
}

fn clear_base_version(mutation: &SyncMutation) -> SyncMutation {
    match mutation {
        SyncMutation::UpsertItem { .. }
        | SyncMutation::DeleteItem { .. }
        | SyncMutation::UpsertRule { .. }
        | SyncMutation::DeleteRule { .. }
        | SyncMutation::UpsertSettings { .. } => rebase_mutation(mutation, None),
        SyncMutation::MarkNotificationRead { .. } => mutation.clone(),
    }
}

fn authoritative_version_for(result: &SyncResult, response: &SyncResponse) -> Option<i64> {
    if let Some(version) = result.version.filter(|version| *version > 0) {
        return Some(version);
    }
    match result.entity {
        SyncEntity::Item => response
            .items
            .iter()
            .find(|item| item.id == result.id)
            .map(|item| item.version),
        SyncEntity::Rule => response
            .rules
            .iter()
            .find(|rule| rule.id == result.id)
            .map(|rule| rule.version),
        SyncEntity::Settings => response.settings.as_ref().map(|settings| settings.version),
        SyncEntity::Notification => None,
    }
}

/// Select the oldest outbox entries that fit in one push request, bounded by
/// mutation count and a soft serialized UTF-8 byte target.
pub fn select_push_batch(entries: &[OutboxEntry], since: i64) -> Vec<OutboxEntry> {
    const MAX_MUTATIONS: usize = 500;
    const MAX_BYTES: usize = 1024 * 1024;
    let mut selected = Vec::new();
    let mut bytes = serde_json::to_vec(&SyncRequest {
        since,
        mutations: Vec::new(),
    })
    .map(|value| value.len())
    .unwrap_or(32);
    for entry in entries {
        if selected.len() >= MAX_MUTATIONS {
            break;
        }
        let entry_bytes = serde_json::to_vec(&entry.mutation)
            .map(|value| value.len())
            .unwrap_or(0)
            + 1;
        if !selected.is_empty() && bytes + entry_bytes > MAX_BYTES {
            break;
        }
        selected.push(entry.clone());
        bytes += entry_bytes;
    }
    selected
}
