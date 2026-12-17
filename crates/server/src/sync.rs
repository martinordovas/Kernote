//! Sync protocol and shared write services.
//!
//! REST handlers and the batch sync endpoint both go through the functions in
//! this module, so change-log entries, automation firing, and recurrence
//! spawning behave identically regardless of the entry point.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use kernote_core::{
    validate_uuid, Item, ItemStatus, ItemWrite, Notification, Rule, RuleWrite, SyncEntity,
    SyncMutation, SyncOutcome, SyncResponse, SyncResult, UserSettingsWrite, MAX_SYNC_MUTATIONS,
};
use serde::Deserialize;
use serde_json::Value;
use sqlx::{SqliteConnection, SqlitePool};

use crate::automations;
use crate::error::{AppError, AppResult};
use crate::repo;
use crate::util::now_utc;

/// Wire envelope for `POST /api/sync` that keeps mutation entries raw so a
/// single malformed mutation can become a per-item `rejected` result instead
/// of failing deserialization of the entire batch.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "snake_case")]
pub struct RawSyncRequest {
    pub since: i64,
    pub mutations: Vec<Value>,
}

#[derive(Debug)]
pub enum ParsedSyncMutation {
    Valid(SyncMutation),
    Invalid {
        entity: SyncEntity,
        id: String,
        error: String,
    },
}

#[derive(Debug)]
pub struct ParsedSyncRequest {
    pub since: i64,
    pub mutations: Vec<ParsedSyncMutation>,
}

fn infer_sync_target(value: &Value) -> (SyncEntity, String) {
    let op = value.get("op").and_then(Value::as_str).unwrap_or_default();
    let raw_id = value.get("id").and_then(Value::as_str).unwrap_or_default();
    match op {
        "upsert_item" | "delete_item" => (SyncEntity::Item, raw_id.to_owned()),
        "upsert_rule" | "delete_rule" => (SyncEntity::Rule, raw_id.to_owned()),
        "mark_notification_read" => (SyncEntity::Notification, raw_id.to_owned()),
        "upsert_settings" => (SyncEntity::Settings, repo::SETTINGS_ID.to_owned()),
        _ => (SyncEntity::Item, raw_id.to_owned()),
    }
}

impl RawSyncRequest {
    /// Deserialize every mutation independently. Invalid entries become
    /// `Invalid` results that `push` reports as `rejected`.
    pub fn parse(self) -> ParsedSyncRequest {
        let mutations = self
            .mutations
            .into_iter()
            .map(
                |value| match serde_json::from_value::<SyncMutation>(value.clone()) {
                    Ok(mutation) => ParsedSyncMutation::Valid(mutation),
                    Err(error) => {
                        let (entity, id) = infer_sync_target(&value);
                        ParsedSyncMutation::Invalid {
                            entity,
                            id,
                            error: format!("invalid mutation payload: {error}"),
                        }
                    }
                },
            )
            .collect();
        ParsedSyncRequest {
            since: self.since,
            mutations,
        }
    }
}

/// Result of an item/rule upsert or delete inside a transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteOutcome {
    Applied {
        version: Option<i64>,
    },
    Conflict {
        version: Option<i64>,
        message: String,
    },
}

impl WriteOutcome {
    fn conflict(version: Option<i64>, message: impl Into<String>) -> Self {
        WriteOutcome::Conflict {
            version,
            message: message.into(),
        }
    }
}

fn base_conflict(base_version: Option<i64>, current_version: i64) -> Option<WriteOutcome> {
    base_version
        .filter(|base| *base != current_version)
        .map(|base| {
            WriteOutcome::conflict(
                Some(current_version),
                format!("version conflict: client based on {base}, server is at {current_version}"),
            )
        })
}

fn added_labels(old: &[String], new: &[String]) -> Vec<String> {
    new.iter()
        .filter(|label| {
            !old.iter()
                .any(|existing| existing.to_lowercase() == label.to_lowercase())
        })
        .cloned()
        .collect()
}

/// Create or replace an item with optimistic concurrency, firing direct-write
/// automations and spawning the next occurrence when a recurring item moves to
/// `done`. The payload must already be normalized and validated.
pub async fn upsert_item_in_tx(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
    base_version: Option<i64>,
    write: &ItemWrite,
    now: DateTime<Utc>,
) -> AppResult<WriteOutcome> {
    let Some(existing) = repo::fetch_item(conn, user_id, id, true).await? else {
        if repo::item_id_exists(conn, id).await? {
            return Ok(WriteOutcome::conflict(None, "item id is not available"));
        }
        if base_version.is_some() {
            return Ok(WriteOutcome::conflict(
                None,
                "item does not exist on the server; a base_version was supplied",
            ));
        }
        let created = repo::insert_item(conn, user_id, id, write, now).await?;
        let labels = write.labels.clone().unwrap_or_default();
        automations::fire_labels_added(conn, user_id, id, &labels, created.version, now).await?;
        let final_item = repo::fetch_item(conn, user_id, id, true)
            .await?
            .ok_or_else(|| AppError::Internal("inserted item disappeared".into()))?;
        return Ok(WriteOutcome::Applied {
            version: Some(final_item.version),
        });
    };

    if existing.deleted_at.is_some() {
        return Ok(WriteOutcome::conflict(
            Some(existing.version),
            "item was deleted on the server",
        ));
    }
    if let Some(conflict) = base_conflict(base_version, existing.version) {
        return Ok(conflict);
    }

    let old_labels = existing.labels.clone();
    let became_done = existing.status != ItemStatus::Done && write.status == Some(ItemStatus::Done);
    let updated = repo::update_item(conn, user_id, &existing, write, now).await?;
    let new_labels = write.labels.clone().unwrap_or_default();
    let added = added_labels(&old_labels, &new_labels);

    if became_done {
        if let Some(next) = automations::spawn_next_occurrence(conn, user_id, &updated, now).await?
        {
            tracing::debug!(item = %updated.id, next = %next.id, "spawned recurring occurrence");
        }
    }
    automations::fire_labels_added(conn, user_id, id, &added, updated.version, now).await?;
    if became_done {
        automations::fire_item_completed(conn, user_id, id, updated.version, now).await?;
    }

    let final_item = repo::fetch_item(conn, user_id, id, true)
        .await?
        .ok_or_else(|| AppError::Internal("updated item disappeared".into()))?;
    Ok(WriteOutcome::Applied {
        version: Some(final_item.version),
    })
}

/// Soft-delete an item with optimistic concurrency. Missing items are treated
/// as already deleted when no `base_version` is supplied (idempotent sync).
pub async fn delete_item_in_tx(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
    base_version: Option<i64>,
    now: DateTime<Utc>,
) -> AppResult<WriteOutcome> {
    let Some(existing) = repo::fetch_item(conn, user_id, id, true).await? else {
        if base_version.is_some() {
            return Ok(WriteOutcome::conflict(
                None,
                "item does not exist on the server",
            ));
        }
        return Ok(WriteOutcome::Applied { version: None });
    };
    if let Some(conflict) = base_conflict(base_version, existing.version) {
        return Ok(conflict);
    }
    if existing.deleted_at.is_some() {
        return Ok(WriteOutcome::Applied {
            version: Some(existing.version),
        });
    }
    let deleted = repo::soft_delete_item(conn, user_id, &existing, now).await?;
    Ok(WriteOutcome::Applied {
        version: Some(deleted.version),
    })
}

pub async fn upsert_rule_in_tx(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
    base_version: Option<i64>,
    write: &RuleWrite,
    now: DateTime<Utc>,
) -> AppResult<WriteOutcome> {
    let Some(existing) = repo::fetch_rule(conn, user_id, id, true).await? else {
        if repo::rule_id_exists(conn, id).await? {
            return Ok(WriteOutcome::conflict(None, "rule id is not available"));
        }
        if base_version.is_some() {
            return Ok(WriteOutcome::conflict(
                None,
                "rule does not exist on the server; a base_version was supplied",
            ));
        }
        let created = repo::insert_rule(conn, user_id, id, write, now).await?;
        return Ok(WriteOutcome::Applied {
            version: Some(created.version),
        });
    };
    if existing.deleted_at.is_some() {
        return Ok(WriteOutcome::conflict(
            Some(existing.version),
            "rule was deleted on the server",
        ));
    }
    if let Some(conflict) = base_conflict(base_version, existing.version) {
        return Ok(conflict);
    }
    let updated = repo::update_rule(conn, user_id, &existing, write, now).await?;
    Ok(WriteOutcome::Applied {
        version: Some(updated.version),
    })
}

pub async fn delete_rule_in_tx(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
    base_version: Option<i64>,
    now: DateTime<Utc>,
) -> AppResult<WriteOutcome> {
    let Some(existing) = repo::fetch_rule(conn, user_id, id, true).await? else {
        if base_version.is_some() {
            return Ok(WriteOutcome::conflict(
                None,
                "rule does not exist on the server",
            ));
        }
        return Ok(WriteOutcome::Applied { version: None });
    };
    if let Some(conflict) = base_conflict(base_version, existing.version) {
        return Ok(conflict);
    }
    if existing.deleted_at.is_some() {
        return Ok(WriteOutcome::Applied {
            version: Some(existing.version),
        });
    }
    let deleted = repo::soft_delete_rule(conn, user_id, &existing, now).await?;
    Ok(WriteOutcome::Applied {
        version: Some(deleted.version),
    })
}

/// Create or replace the account settings singleton with strict optimistic
/// concurrency. Unlike items (which allow last-write-wins via a missing
/// `base_version`), an existing settings row always requires the current
/// version so signing in on a new device cannot silently overwrite the
/// account's appearance preferences.
pub async fn upsert_settings_in_tx(
    conn: &mut SqliteConnection,
    user_id: &str,
    base_version: Option<i64>,
    write: &UserSettingsWrite,
    now: DateTime<Utc>,
) -> AppResult<WriteOutcome> {
    let Some(existing) = repo::fetch_settings(conn, user_id).await? else {
        if base_version.is_some() {
            return Ok(WriteOutcome::conflict(
                None,
                "settings do not exist on the server; omit base_version to create them",
            ));
        }
        let created = repo::insert_settings(conn, user_id, write, now).await?;
        return Ok(WriteOutcome::Applied {
            version: Some(created.version),
        });
    };
    let Some(base) = base_version else {
        return Ok(WriteOutcome::conflict(
            Some(existing.version),
            "settings already exist on the server; a base_version is required",
        ));
    };
    if base != existing.version {
        return Ok(WriteOutcome::conflict(
            Some(existing.version),
            format!(
                "version conflict: client based on {base}, server is at {}",
                existing.version
            ),
        ));
    }
    let updated = repo::update_settings(conn, user_id, &existing, write, now).await?;
    Ok(WriteOutcome::Applied {
        version: Some(updated.version),
    })
}

/// Incremental pull: every item, rule, notification, and settings changed
/// after `since`.
pub async fn pull(pool: &SqlitePool, user_id: &str, since: i64) -> AppResult<SyncResponse> {
    if since < 0 {
        return Err(AppError::Validation(
            "since must be zero or a positive cursor".into(),
        ));
    }
    let mut tx = pool.begin().await?;
    let conn = &mut *tx;
    let now = now_utc();
    let latest = repo::latest_cursor(conn).await?;
    if since > latest {
        return Err(AppError::BadRequest(
            "sync cursor is ahead of server state; resync with since=0".into(),
        ));
    }
    let items = repo::changed_items(conn, user_id, since).await?;
    let rules = repo::changed_rules(conn, user_id, since).await?;
    let notifications = repo::changed_notifications(conn, user_id, since).await?;
    let settings = repo::changed_settings(conn, user_id, since).await?;
    tx.commit().await?;
    Ok(SyncResponse {
        cursor: latest,
        server_time: now,
        items,
        rules,
        notifications,
        settings,
        results: Vec::new(),
    })
}

fn result_for(
    mutation_index: usize,
    entity: SyncEntity,
    id: String,
    outcome: SyncOutcome,
    version: Option<i64>,
    error: Option<String>,
) -> SyncResult {
    SyncResult {
        mutation_index,
        entity,
        id,
        outcome,
        version,
        error,
    }
}

/// Push mutations in order and return the pull for `since` plus conflict
/// resolutions, all in one transaction.
pub async fn push(
    pool: &SqlitePool,
    user_id: &str,
    request: ParsedSyncRequest,
) -> AppResult<SyncResponse> {
    if request.since < 0 {
        return Err(AppError::Validation(
            "since must be zero or a positive cursor".into(),
        ));
    }
    if request.mutations.len() > MAX_SYNC_MUTATIONS {
        return Err(AppError::Validation(format!(
            "at most {MAX_SYNC_MUTATIONS} mutations can be pushed per request"
        )));
    }

    let now = now_utc();
    let mut tx = pool.begin().await?;
    let conn = &mut *tx;

    let cursor_before = repo::latest_cursor(conn).await?;
    if request.since > cursor_before {
        return Err(AppError::BadRequest(
            "sync cursor is ahead of server state; resync with since=0".into(),
        ));
    }

    let mut results: Vec<SyncResult> = Vec::with_capacity(request.mutations.len());
    let mut force_item_ids: HashSet<String> = HashSet::new();
    let mut force_rule_ids: HashSet<String> = HashSet::new();
    let mut force_settings = false;

    for (index, parsed) in request.mutations.iter().enumerate() {
        let mutation = match parsed {
            ParsedSyncMutation::Valid(mutation) => mutation,
            ParsedSyncMutation::Invalid { entity, id, error } => {
                let entity = *entity;
                let valid_id = validate_uuid(id).ok();
                match entity {
                    SyncEntity::Item => {
                        if let Some(valid_id) = &valid_id {
                            force_item_ids.insert(valid_id.clone());
                        }
                    }
                    SyncEntity::Rule => {
                        if let Some(valid_id) = &valid_id {
                            force_rule_ids.insert(valid_id.clone());
                        }
                    }
                    SyncEntity::Settings => force_settings = true,
                    SyncEntity::Notification => {}
                }
                let result_id = if entity == SyncEntity::Settings {
                    repo::SETTINGS_ID.to_owned()
                } else {
                    valid_id.unwrap_or_else(|| id.clone())
                };
                results.push(result_for(
                    index,
                    entity,
                    result_id,
                    SyncOutcome::Rejected,
                    None,
                    Some(error.clone()),
                ));
                continue;
            }
        };
        match mutation {
            SyncMutation::UpsertItem {
                id: raw_id,
                base_version,
                item,
            } => {
                let entity = SyncEntity::Item;
                let id = match validate_uuid(raw_id) {
                    Ok(id) => id,
                    Err(error) => {
                        results.push(result_for(
                            index,
                            entity,
                            raw_id.clone(),
                            SyncOutcome::Rejected,
                            None,
                            Some(error.message),
                        ));
                        continue;
                    }
                };
                if base_version.is_some_and(|version| version < 1) {
                    force_item_ids.insert(id.clone());
                    results.push(result_for(
                        index,
                        entity,
                        id,
                        SyncOutcome::Rejected,
                        None,
                        Some("base_version must be at least 1 when supplied".into()),
                    ));
                    continue;
                }
                let mut write = item.clone();
                if let Err(error) = write.normalize_and_validate() {
                    force_item_ids.insert(id.clone());
                    results.push(result_for(
                        index,
                        entity,
                        id,
                        SyncOutcome::Rejected,
                        None,
                        Some(error.message),
                    ));
                    continue;
                }
                match upsert_item_in_tx(conn, user_id, &id, *base_version, &write, now).await? {
                    WriteOutcome::Applied { version } => {
                        results.push(result_for(
                            index,
                            entity,
                            id,
                            SyncOutcome::Applied,
                            version,
                            None,
                        ));
                    }
                    WriteOutcome::Conflict { version, message } => {
                        force_item_ids.insert(id.clone());
                        results.push(result_for(
                            index,
                            entity,
                            id,
                            SyncOutcome::Conflict,
                            version,
                            Some(message),
                        ));
                    }
                }
            }
            SyncMutation::DeleteItem {
                id: raw_id,
                base_version,
            } => {
                let entity = SyncEntity::Item;
                let id = match validate_uuid(raw_id) {
                    Ok(id) => id,
                    Err(error) => {
                        results.push(result_for(
                            index,
                            entity,
                            raw_id.clone(),
                            SyncOutcome::Rejected,
                            None,
                            Some(error.message),
                        ));
                        continue;
                    }
                };
                if base_version.is_some_and(|version| version < 1) {
                    force_item_ids.insert(id.clone());
                    results.push(result_for(
                        index,
                        entity,
                        id,
                        SyncOutcome::Rejected,
                        None,
                        Some("base_version must be at least 1 when supplied".into()),
                    ));
                    continue;
                }
                match delete_item_in_tx(conn, user_id, &id, *base_version, now).await? {
                    WriteOutcome::Applied { version } => {
                        results.push(result_for(
                            index,
                            entity,
                            id,
                            SyncOutcome::Applied,
                            version,
                            None,
                        ));
                    }
                    WriteOutcome::Conflict { version, message } => {
                        force_item_ids.insert(id.clone());
                        results.push(result_for(
                            index,
                            entity,
                            id,
                            SyncOutcome::Conflict,
                            version,
                            Some(message),
                        ));
                    }
                }
            }
            SyncMutation::UpsertRule {
                id: raw_id,
                base_version,
                rule,
            } => {
                let entity = SyncEntity::Rule;
                let id = match validate_uuid(raw_id) {
                    Ok(id) => id,
                    Err(error) => {
                        results.push(result_for(
                            index,
                            entity,
                            raw_id.clone(),
                            SyncOutcome::Rejected,
                            None,
                            Some(error.message),
                        ));
                        continue;
                    }
                };
                if base_version.is_some_and(|version| version < 1) {
                    force_rule_ids.insert(id.clone());
                    results.push(result_for(
                        index,
                        entity,
                        id,
                        SyncOutcome::Rejected,
                        None,
                        Some("base_version must be at least 1 when supplied".into()),
                    ));
                    continue;
                }
                let mut write = rule.clone();
                if let Err(error) = write.normalize_and_validate() {
                    force_rule_ids.insert(id.clone());
                    results.push(result_for(
                        index,
                        entity,
                        id,
                        SyncOutcome::Rejected,
                        None,
                        Some(error.message),
                    ));
                    continue;
                }
                match upsert_rule_in_tx(conn, user_id, &id, *base_version, &write, now).await? {
                    WriteOutcome::Applied { version } => {
                        results.push(result_for(
                            index,
                            entity,
                            id,
                            SyncOutcome::Applied,
                            version,
                            None,
                        ));
                    }
                    WriteOutcome::Conflict { version, message } => {
                        force_rule_ids.insert(id.clone());
                        results.push(result_for(
                            index,
                            entity,
                            id,
                            SyncOutcome::Conflict,
                            version,
                            Some(message),
                        ));
                    }
                }
            }
            SyncMutation::DeleteRule {
                id: raw_id,
                base_version,
            } => {
                let entity = SyncEntity::Rule;
                let id = match validate_uuid(raw_id) {
                    Ok(id) => id,
                    Err(error) => {
                        results.push(result_for(
                            index,
                            entity,
                            raw_id.clone(),
                            SyncOutcome::Rejected,
                            None,
                            Some(error.message),
                        ));
                        continue;
                    }
                };
                if base_version.is_some_and(|version| version < 1) {
                    force_rule_ids.insert(id.clone());
                    results.push(result_for(
                        index,
                        entity,
                        id,
                        SyncOutcome::Rejected,
                        None,
                        Some("base_version must be at least 1 when supplied".into()),
                    ));
                    continue;
                }
                match delete_rule_in_tx(conn, user_id, &id, *base_version, now).await? {
                    WriteOutcome::Applied { version } => {
                        results.push(result_for(
                            index,
                            entity,
                            id,
                            SyncOutcome::Applied,
                            version,
                            None,
                        ));
                    }
                    WriteOutcome::Conflict { version, message } => {
                        force_rule_ids.insert(id.clone());
                        results.push(result_for(
                            index,
                            entity,
                            id,
                            SyncOutcome::Conflict,
                            version,
                            Some(message),
                        ));
                    }
                }
            }
            SyncMutation::MarkNotificationRead { id: raw_id, read } => {
                let entity = SyncEntity::Notification;
                let id = match validate_uuid(raw_id) {
                    Ok(id) => id,
                    Err(error) => {
                        results.push(result_for(
                            index,
                            entity,
                            raw_id.clone(),
                            SyncOutcome::Rejected,
                            None,
                            Some(error.message),
                        ));
                        continue;
                    }
                };
                match repo::fetch_notification(conn, user_id, &id, false).await? {
                    None => results.push(result_for(
                        index,
                        entity,
                        id,
                        SyncOutcome::Conflict,
                        None,
                        Some("notification does not exist on the server".into()),
                    )),
                    Some(existing) => {
                        repo::set_notification_read(conn, user_id, &existing, *read, now).await?;
                        results.push(result_for(
                            index,
                            entity,
                            id,
                            SyncOutcome::Applied,
                            None,
                            None,
                        ));
                    }
                }
            }
            SyncMutation::UpsertSettings {
                base_version,
                settings,
            } => {
                let entity = SyncEntity::Settings;
                let id = repo::SETTINGS_ID.to_owned();
                if base_version.is_some_and(|version| version < 1) {
                    force_settings = true;
                    results.push(result_for(
                        index,
                        entity,
                        id,
                        SyncOutcome::Rejected,
                        None,
                        Some("base_version must be at least 1 when supplied".into()),
                    ));
                    continue;
                }
                let mut write = settings.clone();
                if let Err(error) = write.normalize_and_validate() {
                    force_settings = true;
                    results.push(result_for(
                        index,
                        entity,
                        id,
                        SyncOutcome::Rejected,
                        None,
                        Some(error.message),
                    ));
                    continue;
                }
                match upsert_settings_in_tx(conn, user_id, *base_version, &write, now).await? {
                    WriteOutcome::Applied { version } => {
                        results.push(result_for(
                            index,
                            entity,
                            id,
                            SyncOutcome::Applied,
                            version,
                            None,
                        ));
                    }
                    WriteOutcome::Conflict { version, message } => {
                        force_settings = true;
                        results.push(result_for(
                            index,
                            entity,
                            id,
                            SyncOutcome::Conflict,
                            version,
                            Some(message),
                        ));
                    }
                }
            }
        }
    }

    let cursor = repo::latest_cursor(conn).await?;
    let mut items: Vec<Item> = repo::changed_items(conn, user_id, request.since).await?;
    for id in &force_item_ids {
        if items.iter().any(|item| &item.id == id) {
            continue;
        }
        if let Some(item) = repo::fetch_item(conn, user_id, id, true).await? {
            items.push(item);
        }
    }
    let mut rules: Vec<Rule> = repo::changed_rules(conn, user_id, request.since).await?;
    for id in &force_rule_ids {
        if rules.iter().any(|rule| &rule.id == id) {
            continue;
        }
        if let Some(rule) = repo::fetch_rule(conn, user_id, id, true).await? {
            rules.push(rule);
        }
    }
    let notifications: Vec<Notification> =
        repo::changed_notifications(conn, user_id, request.since).await?;
    let mut settings = repo::changed_settings(conn, user_id, request.since).await?;
    if force_settings && settings.is_none() {
        settings = repo::fetch_settings(conn, user_id).await?;
    }

    tx.commit().await?;

    Ok(SyncResponse {
        cursor,
        server_time: now,
        items,
        rules,
        notifications,
        settings,
        results,
    })
}
