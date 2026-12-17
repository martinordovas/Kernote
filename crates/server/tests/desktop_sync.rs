//! End-to-end test of the native desktop client core against the real server router.

use std::time::Duration;

use kernote_core::ItemWrite;
use kernote_desktop_core::{DesktopClient, LocalStore, MemoryTokenStore};
use kernote_server::{build_app, db, AppState, Mailer, RateLimiter};
use tokio::net::TcpListener;

fn note(body: &str) -> ItemWrite {
    ItemWrite {
        body: Some(body.into()),
        ..ItemWrite::default()
    }
}

#[tokio::test]
async fn desktop_client_registers_adopts_guest_data_and_syncs_across_devices() {
    let pool = db::connect_in_memory().await.unwrap();
    let app = build_app(AppState {
        pool,
        mailer: Mailer::memory(),
        rate_limiter: RateLimiter::default(),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let base_url = format!("http://{addr}");

    let dir_one = tempfile::tempdir().unwrap();
    let path_one = dir_one.path().join("device-one.db");
    let mut client_one = DesktopClient::new(
        LocalStore::open(&path_one).await.unwrap(),
        Box::new(MemoryTokenStore::new(None)),
        path_one.display().to_string(),
    )
    .await
    .unwrap();
    client_one.set_server_url(&base_url).await.unwrap();

    // Guest capture before signing in.
    let guest_item = client_one
        .store()
        .create_item(&note("captured before sign-in"))
        .await
        .unwrap();
    assert_eq!(client_one.snapshot().await.unwrap().pending_count, 1);

    client_one
        .register(
            "desktop@example.com",
            "password123",
            Some("Desktop User".into()),
        )
        .await
        .unwrap();
    assert!(client_one.snapshot().await.unwrap().authenticated);
    client_one.sync_now().await.unwrap();
    let view_one = client_one.snapshot().await.unwrap();
    assert_eq!(view_one.pending_count, 0);
    let synced_guest = view_one
        .items
        .iter()
        .find(|item| item.id == guest_item.id)
        .expect("guest item should be uploaded on first sign-in");
    assert_eq!(synced_guest.version, 1);

    // Change synced appearance settings on device one.
    client_one
        .store()
        .set_settings(
            kernote_core::ThemePreference::Dark,
            kernote_core::AccentColor::Rose,
        )
        .await
        .unwrap();
    client_one.sync_now().await.unwrap();

    // Second device signs in with the same account and pulls everything.
    let dir_two = tempfile::tempdir().unwrap();
    let path_two = dir_two.path().join("device-two.db");
    let mut client_two = DesktopClient::new(
        LocalStore::open(&path_two).await.unwrap(),
        Box::new(MemoryTokenStore::new(None)),
        path_two.display().to_string(),
    )
    .await
    .unwrap();
    client_two.set_server_url(&base_url).await.unwrap();
    client_two
        .login("desktop@example.com", "password123")
        .await
        .unwrap();
    client_two.sync_now().await.unwrap();
    let view_two = client_two.snapshot().await.unwrap();
    assert!(view_two.items.iter().any(|item| item.id == guest_item.id));
    let settings = view_two.settings.expect("account settings should sync");
    assert_eq!(settings.theme, kernote_core::ThemePreference::Dark);
    assert_eq!(settings.accent, kernote_core::AccentColor::Rose);
    assert_eq!(view_two.local_theme, kernote_core::ThemePreference::Dark);
    assert_eq!(view_two.local_accent, kernote_core::AccentColor::Rose);

    // Device two creates an item; device one pulls it.
    let created = client_two
        .store()
        .create_item(&note("from the second device"))
        .await
        .unwrap();
    client_two.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    client_one.sync_now().await.unwrap();
    let view_one = client_one.snapshot().await.unwrap();
    assert!(view_one.items.iter().any(|item| item.id == created.id));

    // Logout clears local account data but keeps the device appearance prefs.
    client_one.logout().await.unwrap();
    let view_one = client_one.snapshot().await.unwrap();
    assert!(!view_one.authenticated);
    assert!(view_one.items.is_empty());
    assert_eq!(view_one.local_theme, kernote_core::ThemePreference::Dark);
    assert_eq!(view_one.local_accent, kernote_core::AccentColor::Rose);

    server.abort();
}
