//! End-to-end API tests against an in-memory SQLite database.

use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::Router;
use chrono::{DateTime, Duration, Utc};
use kernote_core::{SyncRequest, SyncResponse};
use kernote_server::automations::run_scheduler_tick;
use kernote_server::db;
use kernote_server::util::ts;
use kernote_server::{
    build_app, build_app_with_origins, AppState, AuthRateLimit, Mailer, RateLimiter,
};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use tower::ServiceExt;
use uuid::Uuid;

const ITEM_ID: &str = "11111111-1111-4111-8111-111111111111";
const ITEM_ID_2: &str = "22222222-2222-4222-8222-222222222222";
const RULE_ID: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const RULE_ID_2: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";

struct TestServer {
    app: Router,
    pool: SqlitePool,
    mailer: Mailer,
    token: String,
}

impl TestServer {
    async fn new() -> Self {
        Self::new_with_limiter(RateLimiter::default()).await
    }

    async fn new_with_limiter(rate_limiter: RateLimiter) -> Self {
        let pool = db::connect_in_memory().await.expect("in-memory database");
        let mailer = Mailer::memory();
        let app = build_app(AppState {
            pool: pool.clone(),
            mailer: mailer.clone(),
            rate_limiter,
        });
        let mut server = Self {
            app,
            pool,
            mailer,
            token: String::new(),
        };
        let (status, body) = server
            .call_raw(
                Method::POST,
                "/api/auth/register",
                Some(json!({
                    "email": "test@example.com",
                    "password": "password123",
                    "name": "Test User"
                })),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "default test user: {body}");
        server.token = body["token"].as_str().unwrap().to_owned();
        server
    }

    async fn call_raw(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
        token: Option<&str>,
    ) -> (StatusCode, Value) {
        let (status, _headers, value) = self
            .call_raw_with_headers(method, uri, body, token, &[])
            .await;
        (status, value)
    }

    async fn call_raw_with_headers(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
        token: Option<&str>,
        extra_headers: &[(&str, &str)],
    ) -> (StatusCode, HeaderMap, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        for (name, value) in extra_headers {
            builder = builder.header(*name, *value);
        }
        let request_body = match body {
            Some(value) => {
                builder = builder.header("content-type", "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let request = builder.body(request_body).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = axum::body::to_bytes(response.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
        };
        (status, headers, value)
    }

    async fn call(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call_raw(method, uri, body, Some(&self.token)).await
    }

    async fn call_text_raw(
        &self,
        method: Method,
        uri: &str,
        body: &str,
        content_type: Option<&str>,
        token: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        if let Some(content_type) = content_type {
            builder = builder.header("content-type", content_type);
        }
        let request = builder.body(Body::from(body.to_owned())).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
        };
        (status, value)
    }

    /// Register an extra account and return its bearer token.
    async fn register_user(&self, email: &str) -> String {
        let (status, body) = self
            .call_raw(
                Method::POST,
                "/api/auth/register",
                Some(json!({ "email": email, "password": "password123" })),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "register {email}: {body}");
        body["token"].as_str().unwrap().to_owned()
    }

    async fn get(&self, uri: &str) -> (StatusCode, Value) {
        self.call(Method::GET, uri, None).await
    }

    async fn post(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, uri, Some(body)).await
    }

    async fn put(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::PUT, uri, Some(body)).await
    }

    async fn patch(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, uri, Some(body)).await
    }

    async fn delete(&self, uri: &str) -> (StatusCode, Value) {
        self.call(Method::DELETE, uri, None).await
    }

    async fn sync_pull(&self, since: i64) -> SyncResponse {
        let (status, body) = self.get(&format!("/api/sync?since={since}")).await;
        assert_eq!(status, StatusCode::OK, "pull failed: {body}");
        serde_json::from_value(body).unwrap()
    }

    async fn sync_push(&self, since: i64, mutations: Vec<Value>) -> SyncResponse {
        let request = json!({ "since": since, "mutations": mutations });
        let (status, body) = self.post("/api/sync", request).await;
        assert_eq!(status, StatusCode::OK, "push failed: {body}");
        serde_json::from_value(body).unwrap()
    }
}

fn item(body: &str) -> Value {
    json!({ "body": body })
}

fn upsert_item(id: &str, base_version: Option<i64>, item: Value) -> Value {
    json!({ "op": "upsert_item", "id": id, "base_version": base_version, "item": item })
}

fn delete_item(id: &str, base_version: Option<i64>) -> Value {
    json!({ "op": "delete_item", "id": id, "base_version": base_version })
}

fn upsert_rule(id: &str, base_version: Option<i64>, rule: Value) -> Value {
    json!({ "op": "upsert_rule", "id": id, "base_version": base_version, "rule": rule })
}

fn upsert_settings(base_version: Option<i64>, theme: &str, accent: &str) -> Value {
    json!({
        "op": "upsert_settings",
        "base_version": base_version,
        "settings": { "theme": theme, "accent": accent }
    })
}

fn rule(name: &str, trigger: Value, condition: Value, action: Value) -> Value {
    json!({
        "name": name,
        "enabled": true,
        "config": { "trigger": trigger, "condition": condition, "action": action }
    })
}

#[tokio::test]
async fn health_and_openapi_are_served() {
    let server = TestServer::new().await;
    let (status, health) = server.get("/api/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["status"], "ok");

    let (status, spec) = server.get("/api/openapi.json").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(spec["openapi"], "3.1.0");
    assert!(spec["paths"]["/api/sync"]["post"].is_object());
    assert!(spec["components"]["schemas"]["ItemWrite"].is_object());

    let (status, missing) = server.get("/api/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(missing["code"], "not_found");
}

#[tokio::test]
async fn cors_is_disabled_by_default_and_limited_to_configured_origins() {
    let pool = db::connect_in_memory().await.unwrap();
    let make_state = || AppState {
        pool: pool.clone(),
        mailer: Mailer::disabled(),
        rate_limiter: RateLimiter::default(),
    };

    let app = build_app_with_origins(
        make_state(),
        Some("http://app.example, https://second.example, not-a-url"),
    );
    let allowed = Request::builder()
        .method(Method::GET)
        .uri("/api/health")
        .header("origin", "http://app.example")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(allowed).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get("access-control-allow-origin")
            .and_then(|value| value.to_str().ok()),
        Some("http://app.example")
    );

    let disallowed = Request::builder()
        .method(Method::GET)
        .uri("/api/health")
        .header("origin", "http://evil.example")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(disallowed).await.unwrap();
    assert!(response
        .headers()
        .get("access-control-allow-origin")
        .is_none());

    let preflight = Request::builder()
        .method(Method::OPTIONS)
        .uri("/api/health")
        .header("origin", "https://second.example")
        .header("access-control-request-method", "GET")
        .header(
            "access-control-request-headers",
            "authorization,content-type",
        )
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(preflight).await.unwrap();
    assert!(response.status().is_success());
    assert_eq!(
        response
            .headers()
            .get("access-control-allow-origin")
            .and_then(|value| value.to_str().ok()),
        Some("https://second.example")
    );

    let no_cors = build_app_with_origins(make_state(), None);
    let request = Request::builder()
        .method(Method::GET)
        .uri("/api/health")
        .header("origin", "http://app.example")
        .body(Body::empty())
        .unwrap();
    let response = no_cors.oneshot(request).await.unwrap();
    assert!(response
        .headers()
        .get("access-control-allow-origin")
        .is_none());
}

#[tokio::test]
async fn item_rest_crud_filters_and_validation() {
    let server = TestServer::new().await;
    let (status, error) = server.post("/api/items", json!({ "body": "   " })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "validation_error");

    let (status, created) = server
        .post(
            "/api/items",
            json!({
                "body": "  Buy milk  ",
                "labels": ["#Errands", "home", "errands"],
                "checklist": [{"id": "c1", "text": " 2 liters ", "done": false}]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["body"], "Buy milk");
    assert_eq!(created["labels"], json!(["Errands", "home"]));
    assert_eq!(created["version"], 1);
    assert_eq!(created["kind"], "item");
    assert_eq!(created["status"], "note");

    let (status, fetched) = server.get(&format!("/api/items/{id}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["id"], id);

    let (status, replaced) = server
        .put(
            &format!("/api/items/{id}"),
            json!({
                "title": "Groceries",
                "body": "Buy milk",
                "status": "todo",
                "pinned": true,
                "labels": ["home"],
                "due_at": "2026-12-20T10:00:00Z"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(replaced["version"], 2);
    assert_eq!(replaced["status"], "todo");

    let (_, all) = server.get("/api/items").await;
    assert_eq!(all.as_array().unwrap().len(), 1);
    let (_, todo) = server.get("/api/items?status=todo&label=HOME").await;
    assert_eq!(todo.as_array().unwrap().len(), 1);
    let (_, notes) = server.get("/api/items?status=note").await;
    assert!(notes.as_array().unwrap().is_empty());

    let (status, _) = server.delete(&format!("/api/items/{id}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.delete(&format!("/api/items/{id}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, error) = server.get(&format!("/api/items/{id}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error["code"], "not_found");

    let (status, _) = server
        .put(&format!("/api/items/{id}"), item("resurrect"))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = server.put("/api/items/not-a-uuid", item("x")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn sync_roundtrip_update_conflict_delete_and_tombstone() {
    let server = TestServer::new().await;

    let initial = server.sync_pull(0).await;
    assert_eq!(initial.cursor, 0);
    assert!(initial.items.is_empty());

    let first = server
        .sync_push(
            0,
            vec![upsert_item(
                ITEM_ID,
                None,
                json!({
                    "body": "hello",
                    "labels": ["Work"],
                    "checklist": [{"id": "a", "text": "one", "done": false}]
                }),
            )],
        )
        .await;
    assert_eq!(first.results.len(), 1);
    assert_eq!(first.results[0].outcome, kernote_core::SyncOutcome::Applied);
    assert_eq!(first.results[0].version, Some(1));
    assert_eq!(first.items.len(), 1);
    assert_eq!(first.items[0].id, ITEM_ID);
    assert!(first.cursor > 0);
    let cursor1 = first.cursor;

    // Nothing changed after cursor1.
    let empty = server.sync_pull(cursor1).await;
    assert_eq!(empty.cursor, cursor1);
    assert!(empty.items.is_empty() && empty.rules.is_empty() && empty.notifications.is_empty());

    // Successful optimistic update.
    let second = server
        .sync_push(
            cursor1,
            vec![upsert_item(
                ITEM_ID,
                Some(1),
                json!({ "body": "changed", "status": "todo", "labels": ["work"] }),
            )],
        )
        .await;
    assert_eq!(
        second.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );
    assert_eq!(second.results[0].version, Some(2));
    assert_eq!(second.items[0].body.as_deref(), Some("changed"));
    assert_eq!(second.items[0].status, kernote_core::ItemStatus::Todo);
    let cursor2 = second.cursor;

    // Stale base_version conflicts and force-includes authoritative state even
    // though nothing else changed after cursor2.
    let conflict = server
        .sync_push(
            cursor2,
            vec![
                upsert_item(ITEM_ID, Some(1), json!({ "body": "stale edit" })),
                upsert_item(ITEM_ID_2, None, json!({ "body": "still valid" })),
            ],
        )
        .await;
    assert_eq!(
        conflict.results[0].outcome,
        kernote_core::SyncOutcome::Conflict
    );
    assert_eq!(conflict.results[0].version, Some(2));
    assert_eq!(
        conflict.results[1].outcome,
        kernote_core::SyncOutcome::Applied
    );
    let authoritative = conflict.items.iter().find(|i| i.id == ITEM_ID).unwrap();
    assert_eq!(authoritative.body.as_deref(), Some("changed"));
    assert_eq!(authoritative.version, 2);
    let cursor3 = conflict.cursor;

    // Delete and tombstone propagation.
    let deleted = server
        .sync_push(cursor3, vec![delete_item(ITEM_ID, Some(2))])
        .await;
    assert_eq!(
        deleted.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );
    assert_eq!(deleted.results[0].version, Some(3));
    let tombstone = deleted.items.iter().find(|i| i.id == ITEM_ID).unwrap();
    assert!(tombstone.deleted_at.is_some());
    assert_eq!(tombstone.version, 3);
    let cursor4 = deleted.cursor;

    // Pull from an older cursor returns current tombstones, not stale values.
    let pulled = server.sync_pull(cursor1).await;
    let pulled_tombstone = pulled.items.iter().find(|i| i.id == ITEM_ID).unwrap();
    assert!(pulled_tombstone.deleted_at.is_some());
    assert_eq!(pulled_tombstone.version, 3);

    // Editing a deleted item conflicts and does not resurrect it.
    let resurrect = server
        .sync_push(
            cursor4,
            vec![upsert_item(ITEM_ID, None, json!({ "body": "back" }))],
        )
        .await;
    assert_eq!(
        resurrect.results[0].outcome,
        kernote_core::SyncOutcome::Conflict
    );
    assert_eq!(resurrect.results[0].version, Some(3));
    let still_deleted = resurrect.items.iter().find(|i| i.id == ITEM_ID).unwrap();
    assert!(still_deleted.deleted_at.is_some());

    // A cursor ahead of server state is rejected so clients know to full-resync.
    let (status, error) = server.get("/api/sync?since=999999").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["code"], "bad_request");
    let (status, _) = server
        .post(
            "/api/sync",
            json!({ "since": 0, "mutations": [upsert_item(ITEM_ID, Some(1), item("x"))] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn sync_rejects_invalid_mutations_without_aborting_the_batch() {
    let server = TestServer::new().await;
    let response = server
        .sync_push(
            0,
            vec![
                json!({ "op": "upsert_item", "id": "nope", "item": { "body": "bad id" } }),
                upsert_item(ITEM_ID, None, json!({ "body": "   " })),
                upsert_item(ITEM_ID_2, None, json!({ "body": "valid" })),
                json!({ "op": "mark_notification_read", "id": Uuid::new_v4().to_string(), "read": true }),
            ],
        )
        .await;
    assert_eq!(response.results.len(), 4);
    assert_eq!(
        response.results[0].outcome,
        kernote_core::SyncOutcome::Rejected
    );
    assert!(response.results[0].error.as_ref().unwrap().contains("UUID"));
    assert_eq!(
        response.results[1].outcome,
        kernote_core::SyncOutcome::Rejected
    );
    assert_eq!(
        response.results[2].outcome,
        kernote_core::SyncOutcome::Applied
    );
    assert_eq!(
        response.results[3].outcome,
        kernote_core::SyncOutcome::Conflict
    );
    assert_eq!(response.items.len(), 1);
    assert_eq!(response.items[0].id, ITEM_ID_2);

    // Existing in-memory IDs survive; validate the request type itself parses.
    let parsed: SyncRequest =
        serde_json::from_value(json!({ "mutations": [delete_item(ITEM_ID_2, Some(1))] })).unwrap();
    assert_eq!(parsed.since, 0);
    assert_eq!(parsed.mutations.len(), 1);
}

#[tokio::test]
async fn large_sync_batches_up_to_the_body_limit_are_accepted() {
    let server = TestServer::new().await;
    let big_body = "x".repeat(5000);
    let mutations: Vec<Value> = (0..430)
        .map(|_| {
            let id = Uuid::new_v4().to_string();
            upsert_item(&id, None, json!({ "body": big_body }))
        })
        .collect();
    let request = json!({ "since": 0, "mutations": mutations });
    assert!(
        request.to_string().len() > 2 * 1024 * 1024,
        "test payload must exceed Axum's default 2 MiB limit"
    );

    let response = server.sync_push(0, mutations).await;
    assert_eq!(response.results.len(), 430);
    assert!(response
        .results
        .iter()
        .all(|result| result.outcome == kernote_core::SyncOutcome::Applied));
    assert_eq!(response.items.len(), 430);
}

#[tokio::test]
async fn malformed_sync_mutations_are_rejected_individually_with_authoritative_state() {
    let server = TestServer::new().await;
    let seeded = server
        .sync_push(
            0,
            vec![upsert_item(ITEM_ID, None, json!({ "body": "existing" }))],
        )
        .await;
    assert_eq!(seeded.items.len(), 1);

    let request = json!({
        "since": seeded.cursor,
        "mutations": [
            upsert_item(ITEM_ID_2, None, json!({ "body": "valid" })),
            upsert_settings(None, "bogus", "emerald"),
            json!({
                "op": "upsert_item",
                "id": ITEM_ID,
                "base_version": 1,
                "item": { "body": "bad", "due_at": "not-a-date" }
            }),
            json!("not-an-object")
        ]
    });
    let (status, body) = server.post("/api/sync", request).await;
    assert_eq!(status, StatusCode::OK, "push failed: {body}");
    let response: SyncResponse = serde_json::from_value(body).unwrap();
    assert_eq!(response.results.len(), 4);
    assert_eq!(
        response.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );
    assert_eq!(
        response.results[1].outcome,
        kernote_core::SyncOutcome::Rejected
    );
    assert_eq!(
        response.results[1].entity,
        kernote_core::SyncEntity::Settings
    );
    assert_eq!(response.results[1].id, "settings");
    assert_eq!(
        response.results[2].outcome,
        kernote_core::SyncOutcome::Rejected
    );
    assert_eq!(response.results[2].entity, kernote_core::SyncEntity::Item);
    assert_eq!(response.results[2].id, ITEM_ID);
    assert_eq!(
        response.results[3].outcome,
        kernote_core::SyncOutcome::Rejected
    );

    let valid = response
        .items
        .iter()
        .find(|item| item.id == ITEM_ID_2)
        .expect("valid mutation applied");
    assert_eq!(valid.body.as_deref(), Some("valid"));
    let existing = response
        .items
        .iter()
        .find(|item| item.id == ITEM_ID)
        .expect("authoritative existing item is force-included");
    assert_eq!(existing.body.as_deref(), Some("existing"));
    assert_eq!(existing.version, 1);
    assert!(response.settings.is_none());
}

#[tokio::test]
async fn extractor_rejections_and_oversized_bodies_return_api_error_json() {
    let server = TestServer::new().await;
    let token = server.token.clone();

    let (status, body) = server
        .call_text_raw(
            Method::POST,
            "/api/sync",
            "{not json",
            Some("application/json"),
            Some(&token),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "bad_request");
    assert!(body["message"].is_string());

    let (status, body) = server
        .call_text_raw(Method::POST, "/api/sync", "{}", None, Some(&token))
        .await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(body["code"], "unsupported_media_type");

    let (status, body) = server
        .call_text_raw(
            Method::POST,
            "/api/sync",
            r#"{"since":"x","mutations":[]}"#,
            Some("application/json"),
            Some(&token),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "validation_error");

    let (status, body) = server.get("/api/sync?since=abc").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "bad_request");

    let (status, body) = server.get("/api/items?archived=maybe").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "bad_request");

    let oversized = format!(
        "{{\"since\":0,\"mutations\":[],\"padding\":\"{}\"}}",
        "x".repeat(16 * 1024 * 1024 + 1024)
    );
    let (status, body) = server
        .call_text_raw(
            Method::POST,
            "/api/sync",
            &oversized,
            Some("application/json"),
            Some(&token),
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["code"], "payload_too_large");
}

#[tokio::test]
async fn rule_crud_validation_and_sync_tombstone() {
    let server = TestServer::new().await;

    let invalid = server
        .post(
            "/api/rules",
            rule(
                "Bad schedule",
                json!({"type": "schedule", "every_minutes": 15}),
                json!({}),
                json!({"type": "pin"}),
            ),
        )
        .await;
    assert_eq!(invalid.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(invalid.1["code"], "validation_error");

    let (status, created) = server
        .post(
            "/api/rules",
            rule(
                "Pin urgent",
                json!({"type": "label_added", "label": "#urgent"}),
                json!({}),
                json!({"type": "pin"}),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["id"], created["id"].as_str().unwrap());
    assert_eq!(created["config"]["trigger"]["label"], "urgent");
    assert_eq!(created["enabled"], true);
    let id = created["id"].as_str().unwrap().to_owned();

    let (status, updated) = server
        .put(
            &format!("/api/rules/{id}"),
            json!({
                "name": "Pin urgent v2",
                "enabled": false,
                "config": {
                    "trigger": {"type": "label_added", "label": "urgent"},
                    "condition": {},
                    "action": {"type": "pin"}
                }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["version"], 2);
    assert_eq!(updated["enabled"], false);

    let (status, list) = server.get("/api/rules").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 1);

    let (status, _) = server.delete(&format!("/api/rules/{id}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.get(&format!("/api/rules/{id}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let pulled = server.sync_pull(0).await;
    let tombstone = pulled.rules.iter().find(|r| r.id == id).unwrap();
    assert!(tombstone.deleted_at.is_some());
    assert_eq!(tombstone.version, 3);
}

#[tokio::test]
async fn direct_rules_pin_on_label_and_clone_on_completion_without_recursion() {
    let server = TestServer::new().await;

    let setup = server
        .sync_push(
            0,
            vec![
                upsert_rule(
                    RULE_ID,
                    None,
                    rule(
                        "Pin urgent",
                        json!({"type": "label_added", "label": "urgent"}),
                        json!({}),
                        json!({"type": "pin"}),
                    ),
                ),
                upsert_rule(
                    RULE_ID_2,
                    None,
                    rule(
                        "Follow up work",
                        json!({"type": "item_completed"}),
                        json!({"label": "work"}),
                        json!({"type": "clone_item", "title": "Follow-up", "due_in_minutes": 60}),
                    ),
                ),
            ],
        )
        .await;
    assert_eq!(setup.results.len(), 2);
    let cursor = setup.cursor;

    // Labels are normalized/sorted; adding "urgent" fires the pin rule, which
    // bumps the version returned to the client.
    let created = server
        .sync_push(
            cursor,
            vec![upsert_item(
                ITEM_ID,
                None,
                json!({ "title": "Ship release", "labels": ["Work", "Urgent"] }),
            )],
        )
        .await;
    assert_eq!(
        created.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );
    let source = created.items.iter().find(|i| i.id == ITEM_ID).unwrap();
    assert!(source.pinned);
    assert_eq!(source.version, 2);
    assert_eq!(created.results[0].version, Some(2));
    let cursor = created.cursor;

    // Completing it triggers the clone rule. The clone inherits the "urgent"
    // label, but rule actions do not recursively fire label-added rules.
    let completed = server
        .sync_push(
            cursor,
            vec![upsert_item(
                ITEM_ID,
                Some(2),
                json!({ "title": "Ship release", "status": "done", "labels": ["Work", "Urgent"], "pinned": true }),
            )],
        )
        .await;
    assert_eq!(
        completed.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );
    let source = completed.items.iter().find(|i| i.id == ITEM_ID).unwrap();
    assert_eq!(source.status, kernote_core::ItemStatus::Done);
    assert_eq!(source.version, 3);
    let clone = completed
        .items
        .iter()
        .find(|i| i.id != ITEM_ID)
        .expect("clone should be returned by the same sync");
    assert_eq!(clone.title.as_deref(), Some("Follow-up"));
    assert_eq!(clone.status, kernote_core::ItemStatus::Todo);
    assert_eq!(clone.labels, vec!["Urgent".to_owned(), "Work".to_owned()]);
    assert!(
        !clone.pinned,
        "cloned item must not re-trigger the pin rule"
    );
    assert!(clone.due_at.is_some());
    assert_eq!(clone.version, 1);
    let cursor = completed.cursor;

    // Updating an already-done item does not re-fire completion rules.
    let edited = server
        .sync_push(
            cursor,
            vec![upsert_item(
                ITEM_ID,
                Some(3),
                json!({ "title": "Ship release (done)", "status": "done", "labels": ["Work", "Urgent"], "pinned": true }),
            )],
        )
        .await;
    assert_eq!(edited.items.len(), 1);
    assert_eq!(edited.items[0].id, ITEM_ID);
    let all = server.get("/api/items").await.1;
    assert_eq!(all.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn reminders_fire_once_are_syncable_and_can_be_marked_read() {
    let server = TestServer::new().await;
    let past: DateTime<Utc> = Utc::now() - Duration::minutes(2);
    let created = server
        .sync_push(
            0,
            vec![upsert_item(
                ITEM_ID,
                None,
                json!({
                    "title": "Call Ada",
                    "body": "About the release",
                    "status": "todo",
                    "remind_at": ts(past),
                    "archived": false
                }),
            )],
        )
        .await;
    assert_eq!(
        created.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );

    // An archived item with a past reminder must not notify.
    server
        .sync_push(
            created.cursor,
            vec![upsert_item(
                ITEM_ID_2,
                None,
                json!({
                    "body": "Archived",
                    "status": "todo",
                    "archived": true,
                    "remind_at": ts(past)
                }),
            )],
        )
        .await;

    let now = Utc::now();
    let report = run_scheduler_tick(&server.pool, now).await.unwrap();
    assert_eq!(report.reminders_created, 1);

    // Same reminder timestamp does not notify twice.
    let again = run_scheduler_tick(&server.pool, now + Duration::seconds(30))
        .await
        .unwrap();
    assert_eq!(again.reminders_created, 0);

    let (status, notifications) = server.get("/api/notifications?unread_only=true").await;
    assert_eq!(status, StatusCode::OK);
    let list = notifications.as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["title"], "Reminder: Call Ada");
    assert_eq!(list[0]["body"], "About the release");
    assert_eq!(list[0]["item_id"], ITEM_ID);
    let notification_id = list[0]["id"].as_str().unwrap().to_owned();

    // The notification is visible to incremental sync.
    let pulled = server.sync_pull(0).await;
    assert_eq!(pulled.notifications.len(), 1);

    // Mark read through the sync mutation path.
    let read = server
        .sync_push(
            pulled.cursor,
            vec![json!({"op": "mark_notification_read", "id": notification_id, "read": true})],
        )
        .await;
    assert_eq!(read.results[0].outcome, kernote_core::SyncOutcome::Applied);
    assert_eq!(read.notifications.len(), 1);
    assert!(read.notifications[0].read_at.is_some());

    let (_, unread) = server.get("/api/notifications?unread_only=true").await;
    assert!(unread.as_array().unwrap().is_empty());
    let (_, all) = server.get("/api/notifications").await;
    assert_eq!(all.as_array().unwrap().len(), 1);

    let (status, unread_again) = server
        .patch(
            &format!("/api/notifications/{notification_id}"),
            json!({"read": false}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(unread_again["read_at"].is_null());

    // Moving the reminder to another timestamp allows a new notification.
    let updated = server
        .sync_push(
            read.cursor,
            vec![upsert_item(
                ITEM_ID,
                Some(1),
                json!({
                    "title": "Call Ada",
                    "body": "About the release",
                    "status": "todo",
                    "remind_at": ts(past + Duration::minutes(1))
                }),
            )],
        )
        .await;
    assert_eq!(
        updated.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );
    let third = run_scheduler_tick(&server.pool, now + Duration::minutes(2))
        .await
        .unwrap();
    assert_eq!(third.reminders_created, 1);
}

#[tokio::test]
async fn weekday_reminders_repeat_on_selected_days_and_persist_label_colors() {
    use chrono::TimeZone;
    let server = TestServer::new().await;
    let now = Utc.with_ymd_and_hms(2026, 12, 16, 10, 0, 0).unwrap(); // Wednesday
    let remind_at = now - Duration::minutes(1);
    let created = server
        .sync_push(
            0,
            vec![upsert_item(
                ITEM_ID,
                None,
                json!({
                    "title": "Standup",
                    "body": "Weekly team sync",
                    "status": "todo",
                    "labels": ["Work", "Urgent"],
                    "label_colors": {"work": "blue", "urgent": "rose", "missing": "red"},
                    "remind_at": ts(remind_at),
                    "remind_weekdays": ["fri", "mon", "wed", "wed"],
                    "remind_utc_offset_minutes": 0
                }),
            )],
        )
        .await;
    assert_eq!(
        created.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );
    let item = &created.items[0];
    assert_eq!(item.labels, vec!["Urgent".to_owned(), "Work".to_owned()]);
    assert_eq!(
        item.label_colors.get("urgent"),
        Some(&kernote_core::LabelColor::Rose)
    );
    assert_eq!(
        item.label_colors.get("work"),
        Some(&kernote_core::LabelColor::Blue)
    );
    assert_eq!(item.label_colors.len(), 2);
    assert_eq!(
        item.remind_weekdays,
        vec![
            kernote_core::ReminderWeekday::Mon,
            kernote_core::ReminderWeekday::Wed,
            kernote_core::ReminderWeekday::Fri
        ]
    );
    assert_eq!(item.remind_utc_offset_minutes, Some(0));

    // First tick fires Wednesday's reminder and advances to Friday.
    let report = run_scheduler_tick(&server.pool, now).await.unwrap();
    assert_eq!(report.reminders_created, 1);
    let (_, after) = server.get(&format!("/api/items/{ITEM_ID}")).await;
    let next = DateTime::parse_from_rfc3339(after["remind_at"].as_str().unwrap())
        .unwrap()
        .with_timezone(&Utc);
    assert_eq!(next, Utc.with_ymd_and_hms(2026, 12, 18, 9, 59, 0).unwrap());
    assert_eq!(after["version"], 2);
    let (_, notifications) = server.get("/api/notifications").await;
    assert_eq!(notifications.as_array().unwrap().len(), 1);

    // Another immediate tick does not duplicate or re-advance the reminder.
    let again = run_scheduler_tick(&server.pool, now + Duration::seconds(30))
        .await
        .unwrap();
    assert_eq!(again.reminders_created, 0);
    let (_, after_again) = server.get(&format!("/api/items/{ITEM_ID}")).await;
    assert_eq!(after_again["remind_at"], after["remind_at"]);
    assert_eq!(after_again["version"], 2);

    // Friday's tick fires the next selected weekday occurrence and advances to Monday.
    let friday = next + Duration::minutes(1);
    let report = run_scheduler_tick(&server.pool, friday).await.unwrap();
    assert_eq!(report.reminders_created, 1);
    let (_, after_friday) = server.get(&format!("/api/items/{ITEM_ID}")).await;
    let next_monday = DateTime::parse_from_rfc3339(after_friday["remind_at"].as_str().unwrap())
        .unwrap()
        .with_timezone(&Utc);
    assert_eq!(
        next_monday,
        Utc.with_ymd_and_hms(2026, 12, 21, 9, 59, 0).unwrap()
    );
}

#[tokio::test]
async fn due_rules_notify_and_reschedule_once_per_due_timestamp() {
    let server = TestServer::new().await;
    let setup = server
        .sync_push(
            0,
            vec![
                upsert_rule(
                    RULE_ID,
                    None,
                    rule(
                        "Due notification",
                        json!({"type": "item_due"}),
                        json!({"label": "work"}),
                        json!({"type": "notify", "message": "Due: {{title}}"}),
                    ),
                ),
                upsert_rule(
                    RULE_ID_2,
                    None,
                    rule(
                        "Bump work",
                        json!({"type": "item_due"}),
                        json!({"label": "work"}),
                        json!({"type": "reschedule", "due_in_minutes": 30, "remind_in_minutes": 10}),
                    ),
                ),
            ],
        )
        .await;
    let now = Utc::now();
    let past = now - Duration::minutes(5);
    let created = server
        .sync_push(
            setup.cursor,
            vec![
                upsert_item(
                    ITEM_ID,
                    None,
                    json!({
                        "title": "Send invoice",
                        "status": "todo",
                        "labels": ["work"],
                        "due_at": ts(past)
                    }),
                ),
                upsert_item(
                    ITEM_ID_2,
                    None,
                    json!({
                        "title": "Personal overdue",
                        "status": "todo",
                        "labels": ["home"],
                        "due_at": ts(past)
                    }),
                ),
            ],
        )
        .await;
    assert_eq!(created.results.len(), 2);

    let report = run_scheduler_tick(&server.pool, now).await.unwrap();
    assert_eq!(report.due_rules_fired, 2);
    assert_eq!(report.reminders_created, 0);

    let (_, notifications) = server.get("/api/notifications").await;
    let notifications = notifications.as_array().unwrap();
    assert_eq!(notifications.len(), 1);
    assert_eq!(notifications[0]["title"], "Due notification");
    assert_eq!(notifications[0]["body"], "Due: Send invoice");

    let item: kernote_core::Item =
        serde_json::from_value(server.get(&format!("/api/items/{ITEM_ID}")).await.1).unwrap();
    assert_eq!(item.version, 2);
    let due = item.due_at.unwrap();
    let remind = item.remind_at.unwrap();
    assert!(due > now && due <= now + Duration::minutes(31));
    assert!(remind > now && remind <= now + Duration::minutes(11));

    // Same rules and same due timestamps do not fire again.
    let again = run_scheduler_tick(&server.pool, now + Duration::seconds(30))
        .await
        .unwrap();
    assert_eq!(again.due_rules_fired, 0);

    // The unrelated overdue item was not touched or notified.
    let other: kernote_core::Item =
        serde_json::from_value(server.get(&format!("/api/items/{ITEM_ID_2}")).await.1).unwrap();
    assert_eq!(other.version, 1);
}

#[tokio::test]
async fn schedule_rule_creates_one_item_per_bucket() {
    let server = TestServer::new().await;
    let setup = server
        .sync_push(
            0,
            vec![upsert_rule(
                RULE_ID,
                None,
                rule(
                    "Daily standup",
                    json!({"type": "schedule", "every_minutes": 15}),
                    json!({}),
                    json!({
                        "type": "create_item",
                        "title": "Standup notes",
                        "labels": ["Work"],
                        "pinned": true,
                        "due_in_minutes": 60
                    }),
                ),
            )],
        )
        .await;
    assert_eq!(setup.results[0].outcome, kernote_core::SyncOutcome::Applied);

    let t0 = DateTime::parse_from_rfc3339("2026-12-16T10:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let t1 = t0 + Duration::minutes(14);
    let t2 = t0 + Duration::minutes(15);

    assert_eq!(
        run_scheduler_tick(&server.pool, t0)
            .await
            .unwrap()
            .schedule_rules_fired,
        1
    );
    assert_eq!(
        run_scheduler_tick(&server.pool, t1)
            .await
            .unwrap()
            .schedule_rules_fired,
        0
    );
    assert_eq!(
        run_scheduler_tick(&server.pool, t2)
            .await
            .unwrap()
            .schedule_rules_fired,
        1
    );

    let (_, items) = server.get("/api/items").await;
    let items = items.as_array().unwrap();
    assert_eq!(items.len(), 2);
    let mut due_times: Vec<DateTime<Utc>> = Vec::new();
    for item in items {
        assert_eq!(item["title"], "Standup notes");
        assert_eq!(item["status"], "todo");
        assert_eq!(item["pinned"], true);
        assert_eq!(item["labels"], json!(["Work"]));
        let due = DateTime::parse_from_rfc3339(item["due_at"].as_str().unwrap())
            .unwrap()
            .with_timezone(&Utc);
        due_times.push(due);
    }
    due_times.sort();
    assert_eq!(
        due_times,
        vec![t0 + Duration::minutes(60), t2 + Duration::minutes(60)]
    );
}

#[tokio::test]
async fn recurring_items_spawn_the_next_occurrence_when_completed() {
    let server = TestServer::new().await;
    let now = Utc::now();
    let due = kernote_server::util::truncate_ms(now + Duration::days(2));
    let created = server
        .sync_push(
            0,
            vec![upsert_item(
                ITEM_ID,
                None,
                json!({
                    "title": "Water plants",
                    "status": "todo",
                    "due_at": ts(due),
                    "recurrence": "daily",
                    "labels": ["home"],
                    "checklist": [{"id": "c1", "text": "Living room", "done": true}]
                }),
            )],
        )
        .await;
    assert_eq!(
        created.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );

    let completed = server
        .sync_push(
            created.cursor,
            vec![upsert_item(
                ITEM_ID,
                Some(1),
                json!({
                    "title": "Water plants",
                    "status": "done",
                    "due_at": ts(due),
                    "recurrence": "daily",
                    "labels": ["home"],
                    "checklist": [{"id": "c1", "text": "Living room", "done": true}]
                }),
            )],
        )
        .await;
    assert_eq!(
        completed.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );
    let source = completed.items.iter().find(|i| i.id == ITEM_ID).unwrap();
    assert_eq!(source.status, kernote_core::ItemStatus::Done);
    let next = completed
        .items
        .iter()
        .find(|i| i.id != ITEM_ID)
        .expect("next occurrence should be created");

    assert_eq!(next.id, next.id.to_lowercase());
    assert_eq!(next.status, kernote_core::ItemStatus::Todo);
    assert_eq!(next.version, 1);
    assert_eq!(next.recurrence, kernote_core::Recurrence::Daily);
    assert_eq!(next.due_at, Some(due + Duration::days(1)));
    assert_eq!(next.checklist.len(), 1);
    assert!(
        !next.checklist[0].done,
        "checklist resets on the next occurrence"
    );
    assert_eq!(next.labels, vec!["home".to_owned()]);
    assert!(next.due_at.unwrap() > now);

    // Invalid recurrence without a date is rejected.
    let invalid = server
        .sync_push(
            completed.cursor,
            vec![upsert_item(
                ITEM_ID_2,
                None,
                json!({"body": "Bad", "recurrence": "weekly"}),
            )],
        )
        .await;
    assert_eq!(
        invalid.results[0].outcome,
        kernote_core::SyncOutcome::Rejected
    );
    assert!(invalid.results[0]
        .error
        .as_ref()
        .unwrap()
        .contains("recurrence requires"));
}

#[tokio::test]
async fn password_verification_does_not_hold_the_database_connection() {
    let server = TestServer::new().await;
    let login = server.call_raw(
        Method::POST,
        "/api/auth/login",
        Some(json!({ "email": "test@example.com", "password": "wrong-password" })),
        None,
    );
    let items = async {
        // Let the login request fetch its row and enter Argon2 verification.
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        tokio::time::timeout(
            std::time::Duration::from_millis(150),
            server.call_raw(Method::GET, "/api/items", None, Some(&server.token)),
        )
        .await
        .expect("an unrelated DB request must not wait for Argon2")
    };
    let ((login_status, _), (items_status, _)) = tokio::join!(login, items);
    assert_eq!(login_status, StatusCode::UNAUTHORIZED);
    assert_eq!(items_status, StatusCode::OK);
}

#[tokio::test]
async fn file_database_uses_wal_and_survives_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join("kernote.db");
    let pool = db::connect_file(&path).await.unwrap();
    let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(mode.to_lowercase(), "wal");

    let app = build_app(AppState {
        pool: pool.clone(),
        mailer: Mailer::disabled(),
        rate_limiter: RateLimiter::default(),
    });
    let register = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/register")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"email": "wal@example.com", "password": "password123"}).to_string(),
        ))
        .unwrap();
    let register = app.clone().oneshot(register).await.unwrap();
    assert_eq!(register.status(), StatusCode::CREATED);
    let register_body = axum::body::to_bytes(register.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let token = serde_json::from_slice::<Value>(&register_body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let create = Request::builder()
        .method(Method::POST)
        .uri("/api/items")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {token}"))
        .body(Body::from(json!({"body": "persisted"}).to_string()))
        .unwrap();
    let response = app.clone().oneshot(create).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    drop(app);
    pool.close().await;

    let reopened = db::connect_file(&path).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items")
        .fetch_one(&reopened)
        .await
        .unwrap();
    assert_eq!(count, 1);
    let migrations: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations")
        .fetch_one(&reopened)
        .await
        .unwrap();
    assert_eq!(migrations, 5);
}

#[tokio::test]
async fn auth_register_login_me_logout_and_protected_routes() {
    let server = TestServer::new().await;

    // Public endpoints stay open; data endpoints require a bearer token.
    let (status, _) = server.get("/api/health").await;
    assert_eq!(status, StatusCode::OK);
    let (status, error) = server.call_raw(Method::GET, "/api/items", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error["code"], "unauthorized");
    let (status, _) = server
        .call_raw(Method::GET, "/api/sync?since=0", None, None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Duplicate registration and validation errors.
    let (status, error) = server
        .call_raw(
            Method::POST,
            "/api/auth/register",
            Some(json!({"email": "TEST@example.com", "password": "password123"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["code"], "conflict");
    let (status, _) = server
        .call_raw(
            Method::POST,
            "/api/auth/register",
            Some(json!({"email": "bad-email", "password": "password123"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = server
        .call_raw(
            Method::POST,
            "/api/auth/register",
            Some(json!({"email": "short@example.com", "password": "short"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Wrong password and unknown email share the same 401 response.
    let (status, error) = server
        .call_raw(
            Method::POST,
            "/api/auth/login",
            Some(json!({"email": "test@example.com", "password": "wrong-password"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error["code"], "unauthorized");
    let (status, _) = server
        .call_raw(
            Method::POST,
            "/api/auth/login",
            Some(json!({"email": "nobody@example.com", "password": "password123"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Login is case-insensitive on email and issues a new independent session.
    let (status, login) = server
        .call_raw(
            Method::POST,
            "/api/auth/login",
            Some(json!({"email": "  TEST@Example.com ", "password": "password123"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(login["user"]["email"], "test@example.com");
    assert_eq!(login["user"]["name"], "Test User");
    let login_token = login["token"].as_str().unwrap().to_owned();
    assert_ne!(login_token, server.token);

    let (status, me) = server
        .call_raw(Method::GET, "/api/auth/me", None, Some(&login_token))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["email"], "test@example.com");

    // Logout revokes only that session.
    let (status, _) = server
        .call_raw(Method::POST, "/api/auth/logout", None, Some(&login_token))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server
        .call_raw(Method::GET, "/api/auth/me", None, Some(&login_token))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server
        .call_raw(Method::GET, "/api/auth/me", None, Some(&server.token))
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn auth_endpoints_rate_limit_with_retry_after() {
    let config = AuthRateLimit {
        window: std::time::Duration::from_secs(900),
        login_account: 2,
        login_ip: 10,
        register_ip: 2,
        verify_ip: 1,
        resend_account: 1,
        resend_ip: 10,
    };
    let server = TestServer::new_with_limiter(RateLimiter::new(config)).await;

    // Login per-account limit: two failures allowed, third returns 429 + Retry-After.
    let wrong = json!({ "email": "test@example.com", "password": "wrong-password" });
    for _ in 0..2 {
        let (status, _) = server
            .call_raw(Method::POST, "/api/auth/login", Some(wrong.clone()), None)
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, headers, body) = server
        .call_raw_with_headers(Method::POST, "/api/auth/login", Some(wrong), None, &[])
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["code"], "rate_limited");
    let retry_after: u64 = headers
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .expect("Retry-After header");
    assert!(retry_after >= 1);

    // A different account is still allowed (account-scoped key).
    let (status, _) = server
        .call_raw(
            Method::POST,
            "/api/auth/login",
            Some(json!({ "email": "other@example.com", "password": "password123" })),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Registration per-IP limit: the default test user used one slot, one more
    // registration is allowed and the next one is throttled before hashing.
    let (status, _) = server
        .call_raw(
            Method::POST,
            "/api/auth/register",
            Some(json!({ "email": "second@example.com", "password": "password123" })),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, headers, body) = server
        .call_raw_with_headers(
            Method::POST,
            "/api/auth/register",
            Some(json!({ "email": "third@example.com", "password": "password123" })),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["code"], "rate_limited");
    assert!(headers.get("retry-after").is_some());

    // Verification per-IP limit.
    let invalid_token = json!({ "token": "not-a-real-token" });
    let (status, _) = server
        .call_raw(
            Method::POST,
            "/api/auth/verify-email",
            Some(invalid_token.clone()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, headers, body) = server
        .call_raw_with_headers(
            Method::POST,
            "/api/auth/verify-email",
            Some(invalid_token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["code"], "rate_limited");
    assert!(headers.get("retry-after").is_some());

    // Resend per-account limit: first send accepted, second throttled.
    let (status, _) = server
        .call_raw(
            Method::POST,
            "/api/auth/resend-verification",
            None,
            Some(&server.token),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, headers, body) = server
        .call_raw_with_headers(
            Method::POST,
            "/api/auth/resend-verification",
            None,
            Some(&server.token),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["code"], "rate_limited");
    assert!(headers.get("retry-after").is_some());
}

#[tokio::test]
async fn login_ip_rate_limit_is_independent_of_account() {
    let config = AuthRateLimit {
        login_account: 10,
        login_ip: 1,
        ..AuthRateLimit::default()
    };
    let server = TestServer::new_with_limiter(RateLimiter::new(config)).await;
    let body = json!({ "email": "test@example.com", "password": "wrong-password" });

    let (status, _) = server
        .call_raw(Method::POST, "/api/auth/login", Some(body.clone()), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = server
        .call_raw_with_headers(
            Method::POST,
            "/api/auth/login",
            Some(body.clone()),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);

    // Another client IP still gets a normal 401 for the same account.
    let (status, _, _) = server
        .call_raw_with_headers(
            Method::POST,
            "/api/auth/login",
            Some(body),
            None,
            &[("x-forwarded-for", "203.0.113.9")],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn registration_emails_confirmation_link_and_verifies_account() {
    let server = TestServer::new().await;

    let (status, register) = server
        .call_raw(
            Method::POST,
            "/api/auth/register",
            Some(json!({
                "email": "confirm@example.com",
                "password": "password123",
                "name": "Ada"
            })),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "register: {register}");
    assert_eq!(register["user"]["email_verified"], false);
    let token = register["token"].as_str().unwrap().to_owned();

    let messages = server.mailer.sent_messages();
    let sent = messages
        .iter()
        .find(|message| message.to == "confirm@example.com")
        .expect("confirmation email should be sent");
    assert_eq!(sent.subject, "Confirm your Kernote account");
    assert!(sent.body.contains("Hi Ada,"));
    let link_marker = "http://localhost:4300/verify-email#token=";
    let start = sent.body.find(link_marker).expect("verification link") + link_marker.len();
    let verification_token: String = sent.body[start..]
        .chars()
        .take_while(|ch| !ch.is_whitespace())
        .collect();
    assert_eq!(verification_token.len(), 64);

    let (status, me) = server
        .call_raw(Method::GET, "/api/auth/me", None, Some(&token))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["email_verified"], false);

    let (status, error) = server
        .post(
            "/api/auth/verify-email",
            json!({ "token": "not-a-real-token" }),
        )
        .await;
    assert_ne!(status, StatusCode::NO_CONTENT);
    assert_eq!(error["code"], "bad_request");

    let (status, error) = server
        .post(
            "/api/auth/verify-email",
            json!({ "token": verification_token }),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "verify: {error}");

    let (status, me) = server
        .call_raw(Method::GET, "/api/auth/me", None, Some(&token))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["email_verified"], true);

    // Login also reports the verified state and the link token is single-use.
    let (status, login) = server
        .call_raw(
            Method::POST,
            "/api/auth/login",
            Some(json!({"email": "confirm@example.com", "password": "password123"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(login["user"]["email_verified"], true);
    let (status, _) = server
        .post(
            "/api/auth/verify-email",
            json!({ "token": verification_token }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Resending is a no-op for an already verified account.
    let before = server.mailer.sent_messages().len();
    let (status, _) = server
        .call_raw(
            Method::POST,
            "/api/auth/resend-verification",
            None,
            Some(&token),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(server.mailer.sent_messages().len(), before);

    // An unverified account receives a fresh link and the previous token is
    // invalidated.
    let (status, register) = server
        .call_raw(
            Method::POST,
            "/api/auth/register",
            Some(json!({"email": "pending@example.com", "password": "password123"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let pending_token = register["token"].as_str().unwrap().to_owned();
    let first_token = extract_verification_token(
        &server
            .mailer
            .sent_messages()
            .into_iter()
            .rev()
            .find(|message| message.to == "pending@example.com")
            .unwrap()
            .body,
    );
    let (status, _) = server
        .call_raw(
            Method::POST,
            "/api/auth/resend-verification",
            None,
            Some(&pending_token),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let second_token = extract_verification_token(
        &server
            .mailer
            .sent_messages()
            .into_iter()
            .rev()
            .find(|message| message.to == "pending@example.com")
            .unwrap()
            .body,
    );
    assert_ne!(first_token, second_token);
    let (status, _) = server
        .post("/api/auth/verify-email", json!({ "token": first_token }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .post("/api/auth/verify-email", json!({ "token": second_token }))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Expired verification tokens are rejected.
    let (status, _) = server
        .call_raw(
            Method::POST,
            "/api/auth/register",
            Some(json!({"email": "expired@example.com", "password": "password123"})),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let expired_token = extract_verification_token(
        &server
            .mailer
            .sent_messages()
            .into_iter()
            .rev()
            .find(|message| message.to == "expired@example.com")
            .unwrap()
            .body,
    );
    sqlx::query("UPDATE email_verification_tokens SET expires_at = ? WHERE user_id = (SELECT id FROM users WHERE email = ?)")
        .bind(ts(Utc::now() - Duration::hours(1)))
        .bind("expired@example.com")
        .execute(&server.pool)
        .await
        .unwrap();
    let (status, _) = server
        .post("/api/auth/verify-email", json!({ "token": expired_token }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

fn extract_verification_token(body: &str) -> String {
    let marker = "http://localhost:4300/verify-email#token=";
    let start = body.find(marker).expect("verification link") + marker.len();
    body[start..]
        .chars()
        .take_while(|ch| !ch.is_whitespace())
        .collect()
}

#[tokio::test]
async fn accounts_are_isolated_across_sync_items_rules_and_notifications() {
    let server = TestServer::new().await;
    let other = server.register_user("other@example.com").await;

    // Account A creates an item and a rule.
    server
        .sync_push(
            0,
            vec![
                upsert_item(
                    ITEM_ID,
                    None,
                    json!({ "title": "A only", "labels": ["private"] }),
                ),
                upsert_rule(
                    RULE_ID,
                    None,
                    rule(
                        "A rule",
                        json!({"type": "item_completed"}),
                        json!({}),
                        json!({"type": "pin"}),
                    ),
                ),
            ],
        )
        .await;

    // Account B sees nothing and cannot read or claim A's entities.
    let (status, items) = server
        .call_raw(Method::GET, "/api/items", None, Some(&other))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(items.as_array().unwrap().is_empty());
    let (status, rules) = server
        .call_raw(Method::GET, "/api/rules", None, Some(&other))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(rules.as_array().unwrap().is_empty());
    let (status, _) = server
        .call_raw(
            Method::GET,
            &format!("/api/items/{ITEM_ID}"),
            None,
            Some(&other),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, sync) = server
        .call_raw(Method::GET, "/api/sync?since=0", None, Some(&other))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(sync["items"].as_array().unwrap().is_empty());
    assert!(sync["rules"].as_array().unwrap().is_empty());

    // Another account cannot overwrite A's UUID via REST or sync.
    let (status, _) = server
        .call_raw(
            Method::PUT,
            &format!("/api/items/{ITEM_ID}"),
            Some(json!({"body": "hijacked"})),
            Some(&other),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, sync) = server
        .call_raw(
            Method::POST,
            "/api/sync",
            Some(json!({
                "since": 0,
                "mutations": [upsert_item(ITEM_ID, None, json!({"body": "hijacked"}))]
            })),
            Some(&other),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sync["results"][0]["outcome"], "conflict");
    let (_, a_item) = server.get(&format!("/api/items/{ITEM_ID}")).await;
    assert_eq!(a_item["title"], "A only");

    // B can create its own entity with a different UUID.
    let (status, b_push) = server
        .call_raw(
            Method::POST,
            "/api/sync",
            Some(json!({
                "since": 0,
                "mutations": [upsert_item(ITEM_ID_2, None, json!({"title": "B only"}))]
            })),
            Some(&other),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(b_push["results"][0]["outcome"], "applied");
    let (_, a_items) = server.get("/api/items").await;
    assert_eq!(a_items.as_array().unwrap().len(), 1);
    assert_eq!(a_items[0]["id"], ITEM_ID);

    // Reminders fire per owner and notifications never leak across accounts.
    let past = ts(Utc::now() - Duration::minutes(2));
    server
        .sync_push(
            0,
            vec![upsert_item(
                "33333333-3333-4333-8333-333333333333",
                None,
                json!({"title": "A reminder", "status": "todo", "remind_at": past}),
            )],
        )
        .await;
    let (_, b_push) = server
        .call_raw(
            Method::POST,
            "/api/sync",
            Some(json!({
                "since": 2,
                "mutations": [upsert_item(
                    "44444444-4444-4444-8444-444444444444",
                    None,
                    json!({"title": "B reminder", "status": "todo", "remind_at": past})
                )]
            })),
            Some(&other),
        )
        .await;
    assert_eq!(b_push["results"][0]["outcome"], "applied");
    run_scheduler_tick(&server.pool, Utc::now()).await.unwrap();

    let (_, a_notifications) = server.get("/api/notifications").await;
    let a_list = a_notifications.as_array().unwrap();
    assert_eq!(a_list.len(), 1);
    assert_eq!(a_list[0]["title"], "Reminder: A reminder");
    let (status, b_notifications) = server
        .call_raw(Method::GET, "/api/notifications", None, Some(&other))
        .await;
    assert_eq!(status, StatusCode::OK);
    let b_list = b_notifications.as_array().unwrap();
    assert_eq!(b_list.len(), 1);
    assert_eq!(b_list[0]["title"], "Reminder: B reminder");

    // B cannot mark A's notification read.
    let a_notification_id = a_list[0]["id"].as_str().unwrap();
    let (status, _) = server
        .call_raw(
            Method::PATCH,
            &format!("/api/notifications/{a_notification_id}"),
            Some(json!({"read": true})),
            Some(&other),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn settings_sync_roundtrip_conflict_and_isolation() {
    let server = TestServer::new().await;
    let other = server.register_user("settings-other@example.com").await;

    let initial = server.sync_pull(0).await;
    assert!(initial.settings.is_none());

    let created = server
        .sync_push(0, vec![upsert_settings(None, "dark", "rose")])
        .await;
    assert_eq!(
        created.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );
    assert_eq!(
        created.results[0].entity,
        kernote_core::SyncEntity::Settings
    );
    assert_eq!(created.results[0].version, Some(1));
    let settings = created.settings.expect("created settings returned");
    assert_eq!(settings.version, 1);
    assert_eq!(settings.theme, kernote_core::ThemePreference::Dark);
    assert_eq!(settings.accent, kernote_core::AccentColor::Rose);

    // Incremental pull with the cursor from the applied push returns no change.
    let unchanged = server.sync_pull(created.cursor).await;
    assert!(unchanged.settings.is_none());

    // Matching base_version updates the singleton and increments its version.
    let updated = server
        .sync_push(
            created.cursor,
            vec![upsert_settings(Some(1), "light", "blue")],
        )
        .await;
    assert_eq!(
        updated.results[0].outcome,
        kernote_core::SyncOutcome::Applied
    );
    assert_eq!(updated.results[0].version, Some(2));
    let settings = updated.settings.expect("updated settings returned");
    assert_eq!(settings.version, 2);
    assert_eq!(settings.theme, kernote_core::ThemePreference::Light);
    assert_eq!(settings.accent, kernote_core::AccentColor::Blue);

    // Stale base_version conflicts and force-includes the authoritative value.
    let conflict = server
        .sync_push(
            updated.cursor,
            vec![upsert_settings(Some(1), "dark", "amber")],
        )
        .await;
    assert_eq!(
        conflict.results[0].outcome,
        kernote_core::SyncOutcome::Conflict
    );
    assert_eq!(conflict.results[0].version, Some(2));
    let settings = conflict.settings.expect("authoritative settings returned");
    assert_eq!(settings.theme, kernote_core::ThemePreference::Light);
    assert_eq!(settings.accent, kernote_core::AccentColor::Blue);

    // A new device cannot overwrite existing account settings without a base_version.
    let missing_base = server
        .sync_push(updated.cursor, vec![upsert_settings(None, "dark", "amber")])
        .await;
    assert_eq!(
        missing_base.results[0].outcome,
        kernote_core::SyncOutcome::Conflict
    );
    assert_eq!(
        missing_base
            .settings
            .expect("authoritative settings")
            .version,
        2
    );

    // Invalid base_version is rejected and still returns authoritative settings.
    let rejected = server
        .sync_push(
            updated.cursor,
            vec![upsert_settings(Some(0), "dark", "amber")],
        )
        .await;
    assert_eq!(
        rejected.results[0].outcome,
        kernote_core::SyncOutcome::Rejected
    );
    assert_eq!(
        rejected.settings.expect("authoritative settings").version,
        2
    );

    // Settings are account-scoped.
    let (status, other_sync) = server
        .call_raw(Method::GET, "/api/sync?since=0", None, Some(&other))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(other_sync["settings"].is_null());
}
