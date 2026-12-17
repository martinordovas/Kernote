use chrono::{TimeZone, Utc};
use kernote_core::{
    ItemStatus, ItemWrite, SyncEntity, SyncOutcome, SyncResponse, SyncResult, UserSettings,
};
use kernote_desktop_core::normalize::{new_id, write_from_item};
use kernote_desktop_core::{LocalStore, OutboxEntry};

fn body_write(body: &str) -> ItemWrite {
    ItemWrite {
        body: Some(body.into()),
        ..ItemWrite::default()
    }
}

fn response(cursor: i64, results: Vec<SyncResult>) -> SyncResponse {
    SyncResponse {
        cursor,
        server_time: Utc.with_ymd_and_hms(2026, 12, 17, 12, 0, 0).unwrap(),
        items: Vec::new(),
        rules: Vec::new(),
        notifications: Vec::new(),
        settings: None,
        results,
    }
}

fn applied(index: usize, entity: SyncEntity, id: &str, version: Option<i64>) -> SyncResult {
    SyncResult {
        mutation_index: index,
        entity,
        id: id.into(),
        outcome: SyncOutcome::Applied,
        version,
        error: None,
    }
}

fn conflict(index: usize, entity: SyncEntity, id: &str, version: Option<i64>) -> SyncResult {
    SyncResult {
        mutation_index: index,
        entity,
        id: id.into(),
        outcome: SyncOutcome::Conflict,
        version,
        error: Some("conflict".into()),
    }
}

fn pushed(entries: &[OutboxEntry]) -> Vec<OutboxEntry> {
    entries.to_vec()
}

#[tokio::test]
async fn create_edit_delete_coalesce_outbox_and_preserve_base_version() {
    let store = LocalStore::open_in_memory().await.unwrap();
    let item = store.create_item(&body_write("first")).await.unwrap();
    assert_eq!(item.version, 0);
    let entries = store.outbox_snapshot().await.unwrap();
    assert_eq!(entries.len(), 1);
    let first_token = entries[0].token.clone();
    let first_queued = entries[0].queued_at;
    assert_eq!(entries[0].base_version, None);

    let updated = store
        .replace_item(&item.id, &body_write("edited"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updated.body.as_deref(), Some("edited"));
    let entries = store.outbox_snapshot().await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_ne!(entries[0].token, first_token);
    assert_eq!(entries[0].queued_at, first_queued);
    assert_eq!(entries[0].base_version, None);

    store.delete_item(&item.id).await.unwrap();
    let entries = store.outbox_snapshot().await.unwrap();
    assert_eq!(entries.len(), 1);
    assert!(matches!(
        entries[0].mutation,
        kernote_core::SyncMutation::DeleteItem {
            base_version: None,
            ..
        }
    ));
    let view = store.view().await.unwrap();
    assert!(view.items.is_empty());
    assert_eq!(view.outbox_count, 1);
}

#[tokio::test]
async fn apply_sync_applied_removes_outbox_and_applies_server_entity() {
    let store = LocalStore::open_in_memory().await.unwrap();
    let item = store.create_item(&body_write("local")).await.unwrap();
    let entries = store.outbox_snapshot().await.unwrap();
    let mut server_item = item.clone();
    server_item.version = 1;
    server_item.updated_at = Utc.with_ymd_and_hms(2026, 12, 17, 12, 0, 0).unwrap();
    let mut resp = response(5, vec![applied(0, SyncEntity::Item, &item.id, Some(1))]);
    resp.items = vec![server_item.clone()];
    store.apply_sync(&resp, &pushed(&entries)).await.unwrap();

    let view = store.view().await.unwrap();
    assert_eq!(view.outbox_count, 0);
    assert_eq!(view.cursor, 5);
    assert_eq!(view.items[0].version, 1);
    assert_eq!(view.last_synced_at, Some(resp.server_time));
}

#[tokio::test]
async fn apply_sync_conflict_same_token_server_wins_and_missing_entity_deletes_local() {
    let store = LocalStore::open_in_memory().await.unwrap();
    let item = store.create_item(&body_write("local")).await.unwrap();
    let entries = store.outbox_snapshot().await.unwrap();
    let resp = response(6, vec![conflict(0, SyncEntity::Item, &item.id, None)]);
    store.apply_sync(&resp, &pushed(&entries)).await.unwrap();
    let view = store.view().await.unwrap();
    assert_eq!(view.outbox_count, 0);
    assert!(view.items.is_empty());
}

#[tokio::test]
async fn apply_sync_conflict_with_newer_local_edit_rebases_and_keeps_local_state() {
    let store = LocalStore::open_in_memory().await.unwrap();
    let item = store.create_item(&body_write("first")).await.unwrap();
    let pushed_entries = store.outbox_snapshot().await.unwrap();
    // User edits again while the first push is in flight.
    store
        .replace_item(&item.id, &body_write("newer local"))
        .await
        .unwrap();
    let mut server_item = item.clone();
    server_item.version = 3;
    server_item.body = Some("server".into());
    let mut resp = response(7, vec![conflict(0, SyncEntity::Item, &item.id, Some(3))]);
    resp.items = vec![server_item];
    store
        .apply_sync(&resp, &pushed(&pushed_entries))
        .await
        .unwrap();

    let view = store.view().await.unwrap();
    assert_eq!(view.items[0].body.as_deref(), Some("newer local"));
    let entries = store.outbox_snapshot().await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].base_version, Some(3));
    match &entries[0].mutation {
        kernote_core::SyncMutation::UpsertItem { base_version, .. } => {
            assert_eq!(*base_version, Some(3));
        }
        other => panic!("unexpected mutation {other:?}"),
    }
}

#[tokio::test]
async fn apply_sync_compensates_delete_when_local_delete_races_create() {
    let store = LocalStore::open_in_memory().await.unwrap();
    let item = store.create_item(&body_write("to delete")).await.unwrap();
    let pushed_entries = store.outbox_snapshot().await.unwrap();
    // Hard-delete of a never-synced item removes its outbox entry in practice
    // only after deletion; simulate by applying the pushed upsert after a local
    // delete rewrote the outbox entry: the newer token must be preserved.
    store.delete_item(&item.id).await.unwrap();
    let current = store.outbox_snapshot().await.unwrap();
    assert_eq!(current.len(), 1);
    let resp = response(8, vec![applied(0, SyncEntity::Item, &item.id, Some(4))]);
    store
        .apply_sync(&resp, &pushed(&pushed_entries))
        .await
        .unwrap();
    let entries = store.outbox_snapshot().await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].base_version, Some(4));
    assert!(matches!(
        entries[0].mutation,
        kernote_core::SyncMutation::DeleteItem {
            base_version: Some(4),
            ..
        }
    ));
}

#[tokio::test]
async fn adopt_local_data_queues_guest_entities_and_reset_clears_account_data() {
    let store = LocalStore::open_in_memory().await.unwrap();
    store
        .set_settings(Default::default(), Default::default())
        .await
        .unwrap();
    let item = store.create_item(&body_write("guest note")).await.unwrap();
    let resp = response(
        9,
        vec![
            applied(0, SyncEntity::Settings, "settings", Some(1)),
            applied(1, SyncEntity::Item, &item.id, Some(1)),
        ],
    );
    // Simulate a server response carrying both authoritative entities.
    let mut resp = resp;
    resp.items.push(kernote_core::Item {
        version: 1,
        ..store.view().await.unwrap().items[0].clone()
    });
    resp.settings = Some(UserSettings {
        theme: Default::default(),
        accent: Default::default(),
        version: 1,
        updated_at: Utc.with_ymd_and_hms(2026, 12, 17, 12, 0, 0).unwrap(),
    });
    let entries = store.outbox_snapshot().await.unwrap();
    store.apply_sync(&resp, &pushed(&entries)).await.unwrap();
    assert_eq!(store.view().await.unwrap().outbox_count, 0);

    // Guest edit after local data is created, then adopt on first sign-in.
    let second = store.create_item(&body_write("second")).await.unwrap();
    store.adopt_local_data_for_account().await.unwrap();
    let view = store.view().await.unwrap();
    assert_eq!(view.outbox_count, 3);
    assert_eq!(view.items.len(), 2);
    assert!(view.items.iter().all(|item| item.version == 0));
    assert_eq!(view.cursor, 0);
    assert!(view.last_synced_at.is_none());
    let entries = store.outbox_snapshot().await.unwrap();
    assert!(entries.iter().all(|entry| entry.base_version.is_none()));
    assert!(entries.iter().any(|entry| entry.entity_id == second.id));

    store.reset_for_anonymous().await.unwrap();
    let view = store.view().await.unwrap();
    assert!(view.items.is_empty());
    assert!(view.rules.is_empty());
    assert!(view.notifications.is_empty());
    assert_eq!(view.outbox_count, 0);
    assert!(view.settings.is_none());
}

#[tokio::test]
async fn settings_conflict_without_server_settings_clears_local_settings() {
    let store = LocalStore::open_in_memory().await.unwrap();
    store
        .set_settings(Default::default(), Default::default())
        .await
        .unwrap();
    let entries = store.outbox_snapshot().await.unwrap();
    let resp = response(3, vec![conflict(0, SyncEntity::Settings, "settings", None)]);
    store.apply_sync(&resp, &pushed(&entries)).await.unwrap();
    let view = store.view().await.unwrap();
    assert!(view.settings.is_none());
    assert_eq!(view.outbox_count, 0);
    // Local appearance prefs remain on-device for pre-paint/startup.
    assert_eq!(view.local_theme, Default::default());
}

#[tokio::test]
async fn rule_validation_and_label_color_propagation_work_locally() {
    let store = LocalStore::open_in_memory().await.unwrap();
    let mut write = body_write("colored");
    write.labels = Some(vec!["Work".into(), "#work".into()]);
    write.label_colors = Some(std::collections::BTreeMap::from([(
        "WORK".into(),
        kernote_core::LabelColor::Blue,
    )]));
    let item = store.create_item(&write).await.unwrap();
    assert_eq!(item.labels, vec!["Work".to_owned()]);
    assert_eq!(
        item.label_colors.get("work"),
        Some(&kernote_core::LabelColor::Blue)
    );
    assert_eq!(item.status, ItemStatus::Note);

    let item_write = write_from_item(&item);
    assert_eq!(item_write.title, None);
    assert_eq!(item_write.status, Some(ItemStatus::Note));
    let rule_write = kernote_core::RuleWrite::default();
    assert!(store.create_rule(&rule_write).await.is_err());

    let valid = kernote_core::RuleWrite {
        name: "Pin it".into(),
        ..Default::default()
    };
    let rule = store.create_rule(&valid).await.unwrap();
    assert!(rule.enabled);
    assert_eq!(store.view().await.unwrap().rules.len(), 1);
    let _ = new_id();
}
