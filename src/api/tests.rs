use super::*;
use crate::{config::SyncSettings, db, store::SqliteStore};
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use std::sync::Arc;
use tempfile::TempDir;
use tower::ServiceExt;

async fn test_store() -> (Arc<SqliteStore>, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let sync = SyncSettings::default();
    let database = db::open_database(&sync, path.to_str().unwrap())
        .await
        .unwrap();
    let conn = database.connect().unwrap();
    db::run_migrations(&conn).await.unwrap();
    (Arc::new(SqliteStore::new(conn)), dir)
}

/// Writes a stub agent script that mirrors audit_session's test stub:
/// it echoes a fake `claude -p --output-format json` result so a real
/// process gets spawned but nothing calls out to a real agent.
fn write_stub_agent(dir: &std::path::Path) -> String {
    let script = dir.join("stub-agent.sh");
    std::fs::write(
        &script,
        "#!/bin/sh\necho '{\"type\":\"result\",\"session_id\":\"stub-1\",\"result\":\"done\",\"is_error\":false}'\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script.to_string_lossy().into_owned()
}

fn test_audit_manager(
    store: Arc<SqliteStore>,
    dir: &std::path::Path,
    events: Events,
) -> Arc<crate::audit_session::AuditSessionManager> {
    let script = write_stub_agent(dir);
    let agent = crate::config::AgentSettings {
        command: script,
        args: vec![],
        kind: crate::config::AgentKind::Claude,
    };
    crate::audit_session::AuditSessionManager::new(
        store,
        None,
        events,
        agent,
        "http://127.0.0.1:3456/mcp".into(),
    )
}

fn test_update_state() -> SharedUpdateState {
    Arc::new(tokio::sync::RwLock::new(
        crate::update::UpdateState::new_idle(),
    ))
}

fn test_agent_settings() -> crate::config::AgentSettings {
    crate::config::AgentSettings::default()
}

async fn test_router() -> (Router, TempDir) {
    test_router_with_guard(true).await
}

async fn test_router_with_guard(guard_predefined_namespaces: bool) -> (Router, TempDir) {
    let (store, dir) = test_store().await;
    test_router_over_store(store, dir, guard_predefined_namespaces).await
}

async fn test_router_over_store(
    store: Arc<SqliteStore>,
    dir: TempDir,
    guard_predefined_namespaces: bool,
) -> (Router, TempDir) {
    let (events, _) = broadcast::channel(16);
    let audit = test_audit_manager(Arc::clone(&store), dir.path(), events.clone());
    let r = router(
        store,
        None,
        SyncSettings::default(),
        None,
        "http://127.0.0.1:3457",
        events,
        audit,
        test_update_state(),
        test_agent_settings(),
        guard_predefined_namespaces,
        false,
        None,
        Arc::new(crate::hive::pairing::PairingCodeStore::new()),
        None,
        crate::api::HiveSyncPort(0),
    );
    (r, dir)
}

async fn test_router_with_update_state(update_state: SharedUpdateState) -> (Router, TempDir) {
    let (store, dir) = test_store().await;
    let (events, _) = broadcast::channel(16);
    let audit = test_audit_manager(Arc::clone(&store), dir.path(), events.clone());
    let r = router(
        store,
        None,
        SyncSettings::default(),
        None,
        "http://127.0.0.1:3457",
        events,
        audit,
        update_state,
        test_agent_settings(),
        true,
        false,
        None,
        Arc::new(crate::hive::pairing::PairingCodeStore::new()),
        None,
        crate::api::HiveSyncPort(0),
    );
    (r, dir)
}

async fn test_router_with_events() -> (Router, broadcast::Receiver<Value>, TempDir) {
    let (store, dir) = test_store().await;
    let (events, rx) = broadcast::channel(16);
    let audit = test_audit_manager(Arc::clone(&store), dir.path(), events.clone());
    let r = router(
        store,
        None,
        SyncSettings::default(),
        None,
        "http://127.0.0.1:3457",
        events,
        audit,
        test_update_state(),
        test_agent_settings(),
        true,
        false,
        None,
        Arc::new(crate::hive::pairing::PairingCodeStore::new()),
        None,
        crate::api::HiveSyncPort(0),
    );
    (r, rx, dir)
}

async fn test_router_with_store() -> (Router, Arc<SqliteStore>, TempDir) {
    let (store, dir) = test_store().await;
    let (events, _) = broadcast::channel(16);
    let audit = test_audit_manager(Arc::clone(&store), dir.path(), events.clone());
    let r = router(
        Arc::clone(&store),
        None,
        SyncSettings::default(),
        None,
        "http://127.0.0.1:3457",
        events,
        audit,
        test_update_state(),
        test_agent_settings(),
        true,
        false,
        None,
        Arc::new(crate::hive::pairing::PairingCodeStore::new()),
        None,
        crate::api::HiveSyncPort(0),
    );
    (r, store, dir)
}

/// Like `test_router_with_store`, but with hive enabled and `identity` wired
/// through as the `Extension<Arc<DeviceIdentity>>`/`HivePushConfig` -- needed
/// by handlers (`hive_status`) that read `hive.identity` rather than degrading
/// to the "disabled, no identity" branch `test_router_with_store` exercises.
async fn test_router_with_hive_identity(
    identity: crate::hive::identity::DeviceIdentity,
) -> (Router, Arc<SqliteStore>, TempDir) {
    let (store, dir) = test_store().await;
    let (events, _) = broadcast::channel(16);
    let audit = test_audit_manager(Arc::clone(&store), dir.path(), events.clone());
    let r = router(
        Arc::clone(&store),
        None,
        SyncSettings::default(),
        None,
        "http://127.0.0.1:3457",
        events,
        audit,
        test_update_state(),
        test_agent_settings(),
        true,
        true,
        Some(identity),
        Arc::new(crate::hive::pairing::PairingCodeStore::new()),
        None,
        crate::api::HiveSyncPort(4570),
    );
    (r, store, dir)
}

async fn test_router_with_org() -> (Router, TempDir, TempDir) {
    let (store, dir) = test_store().await;
    let (org_store, org_dir) = test_store().await;
    let (events, _) = broadcast::channel(16);
    let audit = test_audit_manager(Arc::clone(&store), dir.path(), events.clone());
    let r = router(
        store,
        Some(org_store),
        SyncSettings::default(),
        Some(SyncSettings {
            enabled: true,
            remote_url: "https://gateway.example/org".into(),
            api_key: "hm_org_x".into(),
            interval_seconds: 60,
            sync_on_store: true,
            sync_on_startup: true,
            wardn_url: None,
        }),
        "http://127.0.0.1:3457",
        events,
        audit,
        test_update_state(),
        test_agent_settings(),
        true,
        false,
        None,
        Arc::new(crate::hive::pairing::PairingCodeStore::new()),
        None,
        crate::api::HiveSyncPort(0),
    );
    (r, dir, org_dir)
}

async fn test_router_with_pairing_code(dir: &std::path::Path) -> (Router, String) {
    let (store, _dir) = test_store().await;
    let _ = dir; // kept for call-site compatibility; test_store() makes its own tempdir
    let pairing_codes = Arc::new(crate::hive::pairing::PairingCodeStore::new());
    // hive_pair validates against chrono::Utc::now() (real wall-clock time),
    // so the code must be issued relative to that same clock, not `0` --
    // otherwise it reads as already-expired against any real epoch timestamp.
    let issued = pairing_codes.issue(chrono::Utc::now().timestamp());
    // `/pair` now lives on the server-TLS-only pairing router (Finding C1).
    let r = hive_pairing_router(store, pairing_codes);
    (r, issued.code)
}

/// The mandatory-mTLS sync router (roster/manifest/memories/settings/
/// tag-namespaces/push). `/pair` and `/pairing-code` are NOT here — they moved
/// to `hive_pairing_router` and the plaintext `router()` respectively.
async fn test_hive_router() -> (Router, Arc<crate::hive::pairing::PairingCodeStore>, TempDir) {
    let (store, dir) = test_store().await;
    let pairing_codes = Arc::new(crate::hive::pairing::PairingCodeStore::new());
    let r = hive_sync_router(store);
    (r, pairing_codes, dir)
}

/// Like `test_hive_router`, but also hands back the underlying store so
/// tests can seed state or assert on it directly.
async fn test_hive_router_with_store() -> (Router, Arc<SqliteStore>, TempDir) {
    let (store, dir) = test_store().await;
    let r = hive_sync_router(Arc::clone(&store));
    (r, store, dir)
}

/// A pairing router (server-TLS-only `/pair`) sharing a fresh code store, for
/// the pairing-rejection test that doesn't need a pre-issued valid code.
async fn test_pairing_router() -> (Router, Arc<crate::hive::pairing::PairingCodeStore>, TempDir) {
    let (store, dir) = test_store().await;
    let pairing_codes = Arc::new(crate::hive::pairing::PairingCodeStore::new());
    let r = hive_pairing_router(store, pairing_codes.clone());
    (r, pairing_codes, dir)
}

async fn req(app: Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let builder = Request::builder().method(method).uri(uri);
    // `.oneshot()` bypasses `into_make_service_with_connect_info` entirely
    // (no real accepted connection), so `ConnectInfo` would otherwise be
    // absent for every test request. Attach a loopback address by default --
    // matching how every real dashboard/local request actually arrives -- so
    // ordinary tests don't need to know about `require_loopback` at all; the
    // one test that needs a non-loopback address builds its own request.
    let loopback = axum::extract::ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 0)));
    let request = match body {
        Some(v) => builder
            .header("content-type", "application/json")
            .extension(loopback)
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => builder.extension(loopback).body(Body::empty()).unwrap(),
    };
    let resp = app.oneshot(request).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let val = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, val)
}

fn memory_body(title: &str, content: &str, tags: &[&str]) -> Value {
    json!({ "title": title, "content": content, "tags": tags })
}

#[tokio::test]
async fn memories_crud_roundtrip() {
    let (app, _dir) = test_router().await;
    let (st, created) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body(
            "golang preferences",
            "uber/zap, sqlc, pgx v5",
            &["golang"],
        )),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let id = created["id"].as_str().unwrap().to_string();
    assert!(id.starts_with("mem_"));

    let (st, list) = req(app.clone(), "GET", "/api/v1/memories", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(list["count"], 1);
    assert_eq!(list["memories"][0]["title"], "golang preferences");

    let (st, one) = req(app.clone(), "GET", &format!("/api/v1/memories/{id}"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(one["content"], "uber/zap, sqlc, pgx v5");

    let (st, patched) = req(
        app.clone(),
        "PATCH",
        &format!("/api/v1/memories/{id}"),
        Some(json!({ "content": "now pgx v6" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(patched["content"], "now pgx v6");

    let (st, _) = req(
        app.clone(),
        "DELETE",
        &format!("/api/v1/memories/{id}"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = req(app.clone(), "GET", &format!("/api/v1/memories/{id}"), None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn patch_memory_updates_title_and_returns_full_entry() {
    let (app, _dir) = test_router().await;
    let (_, created) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("old", "content", &[])),
    )
    .await;
    let id = created["id"].as_str().unwrap().to_string();
    let (st, body) = req(
        app.clone(),
        "PATCH",
        &format!("/api/v1/memories/{id}"),
        Some(json!({ "title": "renamed" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(body["title"], "renamed");
    assert_eq!(body["content"], "content");
    assert!(body["updated_at"].is_i64());
}

#[tokio::test]
async fn add_memory_tags_merges_into_existing() {
    let (app, _dir) = test_router().await;
    let (_, created) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("T", "C", &["a"])),
    )
    .await;
    let id = created["id"].as_str().unwrap().to_string();
    let (status, body) = req(
        app.clone(),
        "POST",
        &format!("/api/v1/memories/{id}/tags/add"),
        Some(json!({ "tags": ["b"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let mut tags: Vec<String> = body["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    tags.sort();
    assert_eq!(tags, vec!["a".to_string(), "b".to_string()]);
}

#[tokio::test]
async fn remove_memory_tags_drops_named_tags() {
    let (app, _dir) = test_router().await;
    let (_, created) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("T", "C", &["a", "b"])),
    )
    .await;
    let id = created["id"].as_str().unwrap().to_string();
    let (status, body) = req(
        app.clone(),
        "POST",
        &format!("/api/v1/memories/{id}/tags/remove"),
        Some(json!({ "tags": ["a"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["tags"], json!(["b"]));
}

#[tokio::test]
async fn add_memory_tags_404s_for_missing_memory() {
    let (app, _dir) = test_router().await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/memories/mem_missing/tags/add",
        Some(json!({ "tags": ["a"] })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn search_dispatches_tag_expression() {
    let (app, _dir) = test_router().await;
    req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("Findable", "content", &["lang:rust"])),
    )
    .await;
    let (status, body) = req(app, "GET", "/api/v1/search?q=tag%3Alang%3Arust", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["count"], 1);
    assert_eq!(body["results"][0]["title"], "Findable");
}

#[tokio::test]
async fn status_reports_version_and_count() {
    let (app, _dir) = test_router().await;
    req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("m", "x", &[])),
    )
    .await;
    let (st, status) = req(app.clone(), "GET", "/api/v1/status", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(status["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(status["memory_count"], 1);
    assert_eq!(status["sync"]["enabled"], false);
    assert_eq!(status["agent"]["kind"], "claude");
    assert_eq!(status["agent"]["command"], "claude");
}

#[tokio::test]
async fn status_reports_org_not_configured_when_absent() {
    let (app, _dir) = test_router().await;
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["org"]["configured"], false);
    assert!(json["org"].get("last_synced_at").is_none() || json["org"]["last_synced_at"].is_null());
}

#[tokio::test]
async fn status_reports_org_configured_and_counts_when_present() {
    let (app, _dir, _org_dir) = test_router_with_org().await;
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["org"]["configured"], true);
    assert_eq!(json["org"]["enabled"], true);
    assert_eq!(json["org"]["conflict_count"], 0);
    assert_eq!(json["org"]["count"], 0);
}

#[tokio::test]
async fn status_degrades_gracefully_when_org_store_is_broken() {
    let (app, _dir, org_dir) = test_router_with_org().await;
    // Break the org db out from under the router's already-open connection
    // by dropping tables that server_status's org block queries depend on.
    let org_path = org_dir.path().join("test.db");
    let sync = SyncSettings::default();
    let database = db::open_database(&sync, org_path.to_str().unwrap())
        .await
        .unwrap();
    let conn = database.connect().unwrap();
    conn.execute_batch("DROP TABLE _meta; DROP TABLE conflicts; DROP TABLE memories;")
        .await
        .unwrap();

    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["org"]["configured"], true);
    assert_eq!(json["org"]["conflict_count"], 0);
    assert_eq!(json["org"]["count"], 0);
}

#[tokio::test]
async fn settings_sync_returns_defaults() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(app, "GET", "/api/v1/settings/sync", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["enabled"], false);
    assert_eq!(body["interval_seconds"], 300);
}

#[tokio::test]
async fn sync_settings_reports_org_sync_null_when_absent() {
    let (app, _dir) = test_router().await;
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/settings/sync")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert!(json["org_sync"].is_null());
}

#[tokio::test]
async fn sync_settings_reports_org_sync_fields_when_present() {
    let (app, _dir, _org_dir) = test_router_with_org().await;
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/settings/sync")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["org_sync"]["enabled"], true);
    assert_eq!(
        json["org_sync"]["remote_url"],
        "https://gateway.example/org"
    );
}

#[tokio::test]
async fn delete_memory_returns_404_when_not_found() {
    let (app, _dir) = test_router().await;
    let (status, _) = req(app, "DELETE", "/api/v1/memories/mem_nonexistent", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn get_memory_falls_back_to_org_store() {
    let (app, _dir, org_dir) = test_router_with_org().await;
    // Reopen the same org.db this router was built with, to seed a memory
    // directly — router() takes ownership of the Arc<SqliteStore>, so the
    // test writes through a fresh connection to the same file.
    let org_path = org_dir.path().join("test.db");
    let sync = SyncSettings::default();
    let database = db::open_database(&sync, org_path.to_str().unwrap())
        .await
        .unwrap();
    let conn = database.connect().unwrap();
    db::run_migrations(&conn).await.unwrap(); // idempotent — also sets this connection's pragmas
    let org_store = SqliteStore::new(conn);
    org_store
        .store(&crate::store::NewMemoryRow {
            id: "mem_org1",
            title: "org title",
            content: "org content",
            tags: &[],
            token_count: None,
            layer: "org",
            memory_type: "project",
        })
        .await
        .unwrap();

    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/memories/mem_org1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["title"], "org title");
}

#[tokio::test]
async fn list_conflicts_returns_empty() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(app, "GET", "/api/v1/conflicts", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["count"], 0);
}

#[tokio::test]
async fn loopback_routes_send_cors_headers_to_the_dashboard() {
    // The dashboard runs on its own origin, so the browser drops any
    // response from these routes that lacks Access-Control-Allow-Origin.
    let (app, _dir) = test_router().await;
    let loopback = axum::extract::ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 0)));
    for (method, uri) in [
        ("GET", "/api/v1/hive/status"),
        ("OPTIONS", "/api/v1/settings/config"),
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .header("origin", "http://127.0.0.1:3457")
                    .header("access-control-request-method", "POST")
                    .extension(loopback)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok()),
            Some("http://127.0.0.1:3457"),
            "{method} {uri}"
        );
    }
}

#[tokio::test]
async fn restart_signals_restart_notify() {
    let (app, _store, _dir) = test_router_with_store().await;
    let restart_notify = Arc::new(tokio::sync::Notify::new());
    let app = app.layer(axum::extract::Extension(restart_notify.clone()));
    let notified = restart_notify.notified();
    let (status, body) = req(app, "POST", "/api/v1/restart", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["restarting"], true);
    tokio::time::timeout(std::time::Duration::from_secs(1), notified)
        .await
        .expect("restart must signal the restart Notify");
}

#[tokio::test]
async fn save_tag_settings_rejects_malformed_body() {
    let (app, _dir) = test_router().await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/settings/tags",
        Some(json!({ "area": { "color": 5 } })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn save_tag_settings_rejects_missing_values_array() {
    let (app, _dir) = test_router().await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/settings/tags",
        Some(json!({ "area": { "color": "#fff" } })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn save_tag_settings_rejects_non_bool_single_value() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/settings/tags",
        Some(json!({ "area": { "color": "#fff", "values": [], "single_value": "yes" } })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["error"].as_str().unwrap().contains("single_value"));
}

#[tokio::test]
async fn save_tag_settings_rejects_non_string_description() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/settings/tags",
        Some(json!({ "area": { "color": "#fff", "values": [], "description": 5 } })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["error"].as_str().unwrap().contains("description"));
}

#[tokio::test]
async fn save_tag_settings_rejects_invalid_values_mode() {
    let (app, _dir) = test_router().await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/settings/tags",
        Some(json!({ "status": { "color": "#fff", "values": [], "values_mode": "strict" } })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn save_tag_settings_accepts_fixed_values_mode() {
    // Guard disabled — this test is about format acceptance for a custom
    // namespace shape, not about the predefined-namespace guard.
    let (app, _dir) = test_router_with_guard(false).await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/settings/tags",
        Some(json!({ "status": { "color": "#fff", "values": ["idea", "done"], "values_mode": "fixed" } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn get_tag_settings_returns_seeded_defaults_when_unset() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(app, "GET", "/api/v1/settings/tags", None).await;
    assert_eq!(status, StatusCode::OK);
    let ns = &body["namespaces"];
    assert!(ns["project"]["color"].is_string());
    assert!(ns["lang"]["color"].is_string());
    assert!(ns["topic"]["color"].is_string());
    assert!(ns["status"]["color"].is_string());
    assert!(ns["project"]["description"].is_string());
    assert_eq!(ns["project"]["values"], json!([]));
    assert_eq!(ns["part"]["values"], json!(["index", "fragment"]));
    assert_eq!(ns["part"]["values_mode"], "fixed");
    assert_eq!(ns["role"]["values"], json!(["root", "index"]));
    assert_eq!(ns["role"]["single_value"], true);

    let predefined = body["predefined"].as_array().unwrap();
    for name in [
        "project", "topic", "status", "lang", "kind", "scope", "part", "role", "space",
    ] {
        assert!(
            predefined.iter().any(|v| v == name),
            "{name} should be listed as predefined"
        );
    }
    assert_eq!(body["guard_predefined_namespaces"], true);
}

#[tokio::test]
async fn tag_settings_round_trip_passes_the_guard_with_a_stale_stored_part_entry() {
    // A registry saved before the `part` description changed still holds the
    // old entry. The guard accepts the stored copy, so the dashboard's
    // unchanged re-save is not a 422 and nothing stored is silently dropped.
    let (store, dir) = test_store().await;
    let stale = json!({ "part": {
        "color": "#f0883e",
        "values": ["index", "fragment"],
        "values_mode": "fixed",
        "single_value": true,
        "description": "Marks a memory's role when content was too large for one memory and got split: index (the short entry point whose content links to each fragment via [phrase](child:mem_xxx)) or fragment (one piece of the split content). Absent on ordinary, unsplit memories.",
    }});
    store
        .set_meta("tag_namespaces", &stale.to_string())
        .await
        .unwrap();
    let (app, _dir) = test_router_over_store(store, dir, true).await;

    let (status, body) = req(app.clone(), "GET", "/api/v1/settings/tags", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["namespaces"]["part"], stale["part"]);

    let (status, _) = req(
        app.clone(),
        "POST",
        "/api/v1/settings/tags",
        Some(body["namespaces"].clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Resetting it to the current default passes too; any other edit doesn't.
    let mut namespaces = body["namespaces"].clone();
    namespaces["part"] = crate::store::default_tag_namespaces()["part"].clone();
    let (status, _) = req(
        app.clone(),
        "POST",
        "/api/v1/settings/tags",
        Some(namespaces.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    namespaces["part"]["color"] = json!("#000000");
    let (status, _) = req(app, "POST", "/api/v1/settings/tags", Some(namespaces)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn save_tag_settings_rejects_deleting_a_predefined_namespace() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(app, "GET", "/api/v1/settings/tags", None).await;
    assert_eq!(status, StatusCode::OK);
    let mut namespaces = body["namespaces"].clone();
    namespaces.as_object_mut().unwrap().remove("project");

    let (app, _dir2) = test_router().await;
    let (status, _) = req(app, "POST", "/api/v1/settings/tags", Some(namespaces)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn save_tag_settings_rejects_modifying_a_predefined_namespace() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(app.clone(), "GET", "/api/v1/settings/tags", None).await;
    assert_eq!(status, StatusCode::OK);
    let mut namespaces = body["namespaces"].clone();
    namespaces["project"]["color"] = json!("#000000");

    let (status, _) = req(app, "POST", "/api/v1/settings/tags", Some(namespaces)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn save_tag_settings_allows_editing_a_custom_namespace() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(app.clone(), "GET", "/api/v1/settings/tags", None).await;
    assert_eq!(status, StatusCode::OK);
    let mut namespaces = body["namespaces"].clone();
    namespaces["mycustomns"] = json!({ "color": "#123456", "values": ["a"] });

    let (status, _) = req(app, "POST", "/api/v1/settings/tags", Some(namespaces)).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn save_tag_settings_allows_predefined_edits_when_guard_disabled() {
    let (app, _dir) = test_router_with_guard(false).await;
    let (status, body) = req(app.clone(), "GET", "/api/v1/settings/tags", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["guard_predefined_namespaces"], false);
    let mut namespaces = body["namespaces"].clone();
    namespaces["project"]["color"] = json!("#000000");

    let (status, _) = req(app, "POST", "/api/v1/settings/tags", Some(namespaces)).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn count_tokens_returns_zero_for_empty_input() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/memories/count-tokens",
        Some(json!({ "title": "", "content": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["tokens"], 0);
    assert_eq!(body["max_content_tokens"], 1500);
}

#[tokio::test]
async fn count_tokens_counts_title_and_content_together() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/memories/count-tokens",
        Some(json!({ "title": "a short title", "content": "some body content here" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["tokens"].as_i64().unwrap() > 0);
}

#[tokio::test]
async fn count_tokens_reflects_custom_max_content_tokens() {
    let (app, _dir) = test_router().await;
    let (status, _) = req(
        app.clone(),
        "POST",
        "/api/v1/settings/content-limits",
        Some(json!({ "max_content_tokens": 42 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = req(
        app,
        "POST",
        "/api/v1/memories/count-tokens",
        Some(json!({ "title": "", "content": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["max_content_tokens"], 42);
}

#[tokio::test]
async fn save_tag_settings_persists_and_get_returns_it() {
    // Guard disabled — this test is about the persist/round-trip mechanics,
    // not the predefined-namespace guard, so it's free to replace project/lang.
    let (app, _dir) = test_router_with_guard(false).await;
    let custom = json!({
        "project": { "color": "#4a9eff", "values": ["mynd", "oxhive"] },
        "lang": { "color": "#e0607e", "values": ["rust"] },
    });
    let (status, saved) = req(
        app.clone(),
        "POST",
        "/api/v1/settings/tags",
        Some(custom.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["saved"], true);

    let (status, body) = req(app, "GET", "/api/v1/settings/tags", None).await;
    assert_eq!(status, StatusCode::OK);
    // The registry backfills any default namespace missing from the stored
    // blob (see tag_namespace_registry's merge), so it's a superset of what
    // was submitted, not an exact match — check the submitted keys survived
    // as-is rather than asserting the whole object.
    assert_eq!(body["namespaces"]["project"], custom["project"]);
    assert_eq!(body["namespaces"]["lang"], custom["lang"]);
}

#[tokio::test]
async fn get_content_limit_settings_returns_default_when_unset() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(app, "GET", "/api/v1/settings/content-limits", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["max_content_tokens"], 1500);
}

#[tokio::test]
async fn save_content_limit_settings_rejects_non_positive_value() {
    let (app, _dir) = test_router().await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/settings/content-limits",
        Some(json!({ "max_content_tokens": 0 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn save_content_limit_settings_rejects_missing_field() {
    let (app, _dir) = test_router().await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/settings/content-limits",
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn save_content_limit_settings_persists_and_get_returns_it() {
    let (app, _dir) = test_router().await;
    let (status, saved) = req(
        app.clone(),
        "POST",
        "/api/v1/settings/content-limits",
        Some(json!({ "max_content_tokens": 800 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["saved"], true);

    let (status, body) = req(app, "GET", "/api/v1/settings/content-limits", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["max_content_tokens"], 800);
}

#[test]
fn localhost_origins_with_localhost_url() {
    let result = localhost_origins("http://localhost:3457");
    // Should produce two origins: localhost and 127.0.0.1 sibling
    // We just verify the call succeeds and returns something
    let _ = result;
}

#[test]
fn localhost_origins_with_unrecognized_origin() {
    let result = localhost_origins("https://example.com");
    let _ = result;
}

#[test]
fn localhost_origins_with_empty_string() {
    let result = localhost_origins("");
    let _ = result;
}

#[tokio::test]
async fn get_memory_returns_404_for_missing_id() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(app, "GET", "/api/v1/memories/mem_missing", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body["error"].as_str().unwrap().contains("no memory"));
}

#[tokio::test]
async fn rest_create_and_patch_enforce_max_content_tokens() {
    let (app, store, _dir) = test_router_with_store().await;
    store.set_meta("max_content_tokens", "5").await.unwrap();
    let long = "word ".repeat(50);
    let (status, body) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(json!({ "title": "t", "content": long })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("max_content_tokens")
    );
    assert_eq!(store.count().await.unwrap(), 0, "nothing stored");

    let (status, body) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(json!({ "title": "t", "content": "ok" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = body["id"].as_str().unwrap().to_string();
    let (status, _) = req(
        app,
        "PATCH",
        &format!("/api/v1/memories/{id}"),
        Some(json!({ "content": "word ".repeat(50) })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        store.recall_by_id(&id).await.unwrap().unwrap().content,
        "ok",
        "patch must not have applied"
    );
}

#[tokio::test]
async fn import_rejects_invalid_entries_without_writing_anything() {
    let (app, store, _dir) = test_router_with_store().await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/import",
        Some(json!({ "memories": [
            { "id": "mem_good", "title": "a", "content": "b" },
            { "id": "mem_bad", "title": "a", "content": "b", "layer": "galactic" },
            { "id": "mem_bad2", "title": "a", "content": "b", "memory_type": "rumour" },
        ] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let err = body["error"].as_str().unwrap();
    assert!(
        err.contains("mem_bad:") && err.contains("mem_bad2:"),
        "got: {err}"
    );
    assert_eq!(
        store.count().await.unwrap(),
        0,
        "valid entries must not be written either"
    );
}

#[tokio::test]
async fn create_memory_rejects_invalid_memory_type() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/memories",
        Some(json!({ "title": "t", "content": "c", "memory_type": "bogus" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["error"].as_str().is_some());
}

#[tokio::test]
async fn create_feedback_404s_for_unknown_memory() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/feedback",
        Some(json!({ "memory_id": "mem_nope", "signal": "incorrect" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body["error"].as_str().unwrap().contains("no memory"));
}

#[tokio::test]
async fn create_and_list_feedback() {
    let (app, _dir) = test_router().await;

    let (st, created_mem) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("ref mem", "content", &[])),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let mem_id = created_mem["id"].as_str().unwrap().to_string();

    let (st, fb) = req(
        app.clone(),
        "POST",
        "/api/v1/feedback",
        Some(serde_json::json!({"memory_id": mem_id, "signal": "positive", "note": "great"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert!(fb["id"].as_str().unwrap().starts_with("fb_"));

    let (st, list) = req(app, "GET", "/api/v1/feedback", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(list["count"], 1);
}

#[tokio::test]
async fn list_edges_filtered() {
    let (app, _dir) = test_router().await;

    let (_, ma) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("A", "a", &[])),
    )
    .await;
    let (_, mb) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("B", "b", &[])),
    )
    .await;
    let id_a = ma["id"].as_str().unwrap().to_string();
    let id_b = mb["id"].as_str().unwrap().to_string();

    let (st, _) = req(
        app.clone(),
        "POST",
        "/api/v1/edges",
        Some(serde_json::json!({"source_id": id_a, "target_id": id_b, "relationship": "sibling"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, filtered) = req(app, "GET", &format!("/api/v1/edges?memory_id={id_a}"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(filtered["count"], 1);
}

#[tokio::test]
async fn create_edge_retries_against_org_on_missing_endpoint() {
    let (app, _dir, _org_dir) = test_router_with_org().await;
    // Two org-layer memories — primary store has neither, so primary's
    // create_edge returns MissingEndpoint and this should retry in org.
    let mut ids = vec![];
    for title in ["a", "b"] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/memories")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "title": title, "content": "c", "layer": "org" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        let json: Value = serde_json::from_slice(&body).unwrap();
        ids.push(json["id"].as_str().unwrap().to_string());
    }

    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/edges")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "source_id": ids[0],
                        "target_id": ids[1],
                        "relationship": "sibling"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn list_edges_includes_org_edges_when_configured() {
    let (app, _dir, _org_dir) = test_router_with_org().await;
    let mut ids = vec![];
    for title in ["a", "b"] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/memories")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "title": title, "content": "c", "layer": "org" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        let json: Value = serde_json::from_slice(&body).unwrap();
        ids.push(json["id"].as_str().unwrap().to_string());
    }
    app.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/edges")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "source_id": ids[0], "target_id": ids[1], "relationship": "sibling" })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/edges")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["count"], 1);
}

#[tokio::test]
async fn create_edge_rejects_duplicate_missing_endpoint_and_bad_relationship() {
    let (app, _dir) = test_router().await;
    let (_, ma) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("A", "a", &[])),
    )
    .await;
    let (_, mb) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("B", "b", &[])),
    )
    .await;
    let id_a = ma["id"].as_str().unwrap().to_string();
    let id_b = mb["id"].as_str().unwrap().to_string();

    let (st, _) = req(
        app.clone(),
        "POST",
        "/api/v1/edges",
        Some(json!({"source_id": id_a, "target_id": id_b, "relationship": "sibling"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    // Duplicate
    let (st, _) = req(
        app.clone(),
        "POST",
        "/api/v1/edges",
        Some(json!({"source_id": id_a, "target_id": id_b, "relationship": "sibling"})),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // Missing endpoint (no org configured to retry against)
    let (st, _) = req(
        app.clone(),
        "POST",
        "/api/v1/edges",
        Some(
            json!({"source_id": id_a, "target_id": "mem_does_not_exist", "relationship": "parent"}),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);

    // Invalid relationship
    let (st, body) = req(
        app,
        "POST",
        "/api/v1/edges",
        Some(json!({"source_id": id_a, "target_id": id_b, "relationship": "bogus"})),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("invalid relationship")
    );
}

#[tokio::test]
async fn patch_edge_status_not_found_when_no_org_configured() {
    let (app, _dir) = test_router().await;
    let (st, body) = req(
        app,
        "PATCH",
        "/api/v1/edges/edge_does_not_exist",
        Some(json!({"status": "active"})),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    assert!(body["error"].as_str().unwrap().contains("no edge"));
}

#[tokio::test]
async fn resolve_conflict_success() {
    let (app, store, _dir) = test_router_with_store().await;

    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_rc",
            title: "RC Memory",
            content: "content",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let conflict = store
        .write_conflict("mem_rc", "remote content", "content", 2, 1, None)
        .await
        .unwrap();

    let (status, body) = req(
        app,
        "POST",
        &format!("/api/v1/conflicts/{}/resolve", conflict.id),
        Some(serde_json::json!({"resolution": "keep_local"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["resolved"], true);
    assert_eq!(body["resolution"], "keep_local");
}

#[tokio::test]
async fn resolve_conflict_rejects_invalid_resolution() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/conflicts/cfl_whatever/resolve",
        Some(json!({ "resolution": "bogus" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["error"].as_str().unwrap().contains("keep_local"));
}

#[tokio::test]
async fn patch_feedback_rejects_invalid_status_and_missing_id() {
    let (app, _dir) = test_router().await;
    let (_, ma) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("A", "a", &[])),
    )
    .await;
    let (_, fb) = req(
        app.clone(),
        "POST",
        "/api/v1/feedback",
        Some(json!({ "memory_id": ma["id"], "signal": "outdated" })),
    )
    .await;

    let (st, body) = req(
        app.clone(),
        "PATCH",
        &format!("/api/v1/feedback/{}", fb["id"].as_str().unwrap()),
        Some(json!({"status": "bogus"})),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("pending|resolved|dismissed")
    );

    let (st, body) = req(
        app,
        "PATCH",
        "/api/v1/feedback/fb_missing",
        Some(json!({"status": "resolved"})),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    assert!(body["error"].as_str().unwrap().contains("no feedback"));
}

#[tokio::test]
async fn resolve_conflict_returns_404_for_missing() {
    let (app, _dir) = test_router().await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/conflicts/cfl_missing/resolve",
        Some(json!({ "resolution": "keep_local" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn resolve_conflict_retries_against_org_when_not_found_in_primary() {
    let (app, _dir, org_dir) = test_router_with_org().await;

    let org_path = org_dir.path().join("test.db");
    let sync = SyncSettings::default();
    let database = db::open_database(&sync, org_path.to_str().unwrap())
        .await
        .unwrap();
    let conn = database.connect().unwrap();
    db::run_migrations(&conn).await.unwrap();
    let org_store = SqliteStore::new(conn);
    org_store
        .store(&crate::store::NewMemoryRow {
            id: "mem_org_resolve",
            title: "org resolve memory",
            content: "content",
            tags: &[],
            token_count: None,
            layer: "org",
            memory_type: "project",
        })
        .await
        .unwrap();
    let conflict = org_store
        .write_conflict(
            "mem_org_resolve",
            "remote content",
            "local content",
            2,
            1,
            None,
        )
        .await
        .unwrap();

    let (status, body) = req(
        app,
        "POST",
        &format!("/api/v1/conflicts/{}/resolve", conflict.id),
        Some(json!({ "resolution": "keep_local" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["resolved"], true);
}

#[tokio::test]
async fn list_conflicts_includes_org_conflicts_stamped_with_layer() {
    let (app, _dir, org_dir) = test_router_with_org().await;

    // Seed a conflict directly into the org db (router() already holds the
    // org store; this reopens a fresh connection to the same file, same
    // pattern as get_memory_falls_back_to_org_store).
    let org_path = org_dir.path().join("test.db");
    let sync = SyncSettings::default();
    let database = db::open_database(&sync, org_path.to_str().unwrap())
        .await
        .unwrap();
    let conn = database.connect().unwrap();
    db::run_migrations(&conn).await.unwrap();
    let org_store = SqliteStore::new(conn);
    org_store
        .store(&crate::store::NewMemoryRow {
            id: "mem_org_conflict",
            title: "org conflict memory",
            content: "content",
            tags: &[],
            token_count: None,
            layer: "org",
            memory_type: "project",
        })
        .await
        .unwrap();
    org_store
        .write_conflict(
            "mem_org_conflict",
            "remote content",
            "local content",
            2,
            1,
            None,
        )
        .await
        .unwrap();

    let (status, body) = req(app, "GET", "/api/v1/conflicts", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["count"], 1);
    assert_eq!(body["conflicts"][0]["layer"], "org");
}

#[tokio::test]
async fn list_conflicts_primary_entries_have_no_layer_field() {
    let (app, store, _dir) = test_router_with_store().await;
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_primary_conflict",
            title: "primary conflict memory",
            content: "content",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    store
        .write_conflict(
            "mem_primary_conflict",
            "remote content",
            "local content",
            2,
            1,
            None,
        )
        .await
        .unwrap();

    let (status, body) = req(app, "GET", "/api/v1/conflicts", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["count"], 1);
    assert!(body["conflicts"][0].get("layer").is_none());
}

#[tokio::test]
async fn delete_all_memories_clears_store() {
    let (app, _dir) = test_router().await;
    req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("a", "x", &[])),
    )
    .await;
    req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("b", "y", &[])),
    )
    .await;
    let (st, body) = req(app.clone(), "DELETE", "/api/v1/memories/all", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(body["deleted"], 2);
    let (_, list) = req(app, "GET", "/api/v1/memories", None).await;
    assert_eq!(list["count"], 0);
}

#[tokio::test]
async fn export_import_roundtrip() {
    let (app, _dir) = test_router().await;
    req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("m1", "c1", &["t"])),
    )
    .await;
    let (st, dump) = req(app.clone(), "GET", "/api/v1/export", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(dump["memories"].as_array().unwrap().len(), 1);
    // The stored name: a Mynd from before spaces refuses a file that says "space".
    assert_eq!(dump["memories"][0]["layer"], "workspace");

    let (app2, _dir2) = test_router().await;
    let (st, res) = req(app2.clone(), "POST", "/api/v1/import", Some(dump)).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(res["imported_memories"], 1);
    let (_, list) = req(app2, "GET", "/api/v1/memories", None).await;
    assert_eq!(list["memories"][0]["title"], "m1");
}

/// Imports one memory (`mem_x`) and returns it as the API then shows it.
async fn import_one(app: &Router, created_at: Option<i64>) -> Value {
    let mut memory = json!({ "id": "mem_x", "title": "X", "content": "imported" });
    if let Some(created_at) = created_at {
        memory["created_at"] = json!(created_at);
    }
    let body = json!({ "memories": [memory] });
    let (st, _) = req(app.clone(), "POST", "/api/v1/import", Some(body)).await;
    assert_eq!(st, StatusCode::OK);
    let (_, mem) = req(app.clone(), "GET", "/api/v1/memories/mem_x", None).await;
    mem
}

#[tokio::test]
async fn import_keeps_created_at() {
    let (app, _dir) = test_router().await;
    let before = crate::store::chrono_now();
    let mem = import_one(&app, Some(1_700_000_000)).await;
    assert_eq!(mem["created_at"], 1_700_000_000);
    // Hive compares updated_at: an old one would let a peer's tombstone win.
    assert!(mem["updated_at"].as_i64().unwrap() >= before);
}

#[tokio::test]
async fn import_without_created_at_uses_now() {
    let (app, _dir) = test_router().await;
    let before = crate::store::chrono_now();
    let mem = import_one(&app, None).await;
    assert!(mem["created_at"].as_i64().unwrap() >= before);
}

#[tokio::test]
async fn import_clamps_created_at() {
    let (app, _dir) = test_router().await;
    assert_eq!(import_one(&app, Some(-5)).await["created_at"], 0);

    let (app, _dir) = test_router().await;
    let before = crate::store::chrono_now();
    let mem = import_one(&app, Some(before + 86_400)).await;
    let created_at = mem["created_at"].as_i64().unwrap();
    assert!((before..=crate::store::chrono_now()).contains(&created_at));
}

#[tokio::test]
async fn import_over_an_existing_memory_keeps_its_created_at() {
    let (app, _dir) = test_router().await;
    import_one(&app, Some(1_700_000_000)).await;
    let mem = import_one(&app, Some(1)).await;
    assert_eq!(mem["created_at"], 1_700_000_000);
}

#[tokio::test]
async fn import_applies_defaults_for_omitted_layer_type_and_edge_status() {
    let (app, _dir) = test_router().await;
    let (st, res) = req(
        app.clone(),
        "POST",
        "/api/v1/import",
        Some(json!({
            "memories": [
                { "id": "mem_a", "title": "A", "content": "a" },
                { "id": "mem_b", "title": "B", "content": "b" }
            ],
            "edges": [
                { "source_id": "mem_a", "target_id": "mem_b", "relationship": "sibling" }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(res["imported_memories"], 2);
    assert_eq!(res["imported_edges"], 1);

    let (_, mem) = req(app.clone(), "GET", "/api/v1/memories/mem_a", None).await;
    assert_eq!(mem["layer"], "space");
    assert_eq!(mem["memory_type"], "project");

    let (_, edges) = req(app, "GET", "/api/v1/edges", None).await;
    assert_eq!(edges["edges"][0]["status"], "active");
}

#[tokio::test]
async fn export_import_roundtrip_preserves_edge_status_and_link_text() {
    let (app, store, _dir) = test_router_with_store().await;
    let tags: Vec<String> = vec![];
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_a",
            title: "A",
            content: "a",
            tags: &tags,
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_b",
            title: "B",
            content: "b",
            tags: &tags,
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    store
        .create_edge_with_status(
            "mem_a",
            "mem_b",
            "sibling",
            "pending",
            Some("the phrase"),
            None,
        )
        .await
        .unwrap();

    let (st, dump) = req(app, "GET", "/api/v1/export", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(dump["edges"][0]["status"], "pending");
    assert_eq!(dump["edges"][0]["link_text"], "the phrase");

    let (app2, _dir2) = test_router().await;
    let (st, res) = req(app2.clone(), "POST", "/api/v1/import", Some(dump)).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(res["imported_edges"], 1);

    let (_, edges) = req(app2, "GET", "/api/v1/edges", None).await;
    assert_eq!(edges["edges"][0]["status"], "pending");
    assert_eq!(edges["edges"][0]["link_text"], "the phrase");
}

#[tokio::test]
async fn patch_edge_and_feedback_status() {
    let (app, store, _dir) = test_router_with_store().await;
    let tags: Vec<String> = vec![];
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_a",
            title: "A",
            content: "a",
            tags: &tags,
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_b",
            title: "B",
            content: "b",
            tags: &tags,
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let crate::model::EdgeCreate::Created(edge_id) = store
        .create_edge("mem_a", "mem_b", "sibling")
        .await
        .unwrap()
    else {
        panic!()
    };
    let (st, body) = req(
        app.clone(),
        "PATCH",
        &format!("/api/v1/edges/{edge_id}"),
        Some(json!({"status": "rejected"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(body["status"], "rejected");
    let (st, _) = req(
        app.clone(),
        "PATCH",
        &format!("/api/v1/edges/{edge_id}"),
        Some(json!({"status": "bogus"})),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);

    let fb = store
        .create_feedback("mem_a", "outdated", None)
        .await
        .unwrap()
        .unwrap();
    let (st, body) = req(
        app,
        "PATCH",
        &format!("/api/v1/feedback/{}", fb.id),
        Some(json!({"status": "dismissed"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(body["status"], "dismissed");
}

#[tokio::test]
async fn edge_patch_broadcasts_typed_changed_event() {
    let (app, mut rx, _dir) = test_router_with_events().await;
    let (_, ma) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("A", "a", &[])),
    )
    .await;
    let (_, mb) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(memory_body("B", "b", &[])),
    )
    .await;
    let id_a = ma["id"].as_str().unwrap().to_string();
    let id_b = mb["id"].as_str().unwrap().to_string();
    let (_, edge) = req(
        app.clone(),
        "POST",
        "/api/v1/edges",
        Some(json!({"source_id": id_a, "target_id": id_b, "relationship": "sibling"})),
    )
    .await;
    let edge_id = edge["id"].as_str().unwrap().to_string();

    // Drain events emitted so far (memory creates, edge create) so we
    // observe the one from the PATCH below.
    while rx.try_recv().is_ok() {}

    let (st, _) = req(
        app,
        "PATCH",
        &format!("/api/v1/edges/{edge_id}"),
        Some(json!({"status": "rejected"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let evt = rx.recv().await.unwrap();
    assert_eq!(evt["type"], "changed");
}

#[tokio::test]
async fn status_includes_sync_details() {
    let (app, store, _dir) = test_router_with_store().await;
    store
        .set_meta("last_synced_at", "1751600000")
        .await
        .unwrap();
    let (st, body) = req(app, "GET", "/api/v1/status", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(body["sync"]["last_synced_at"], 1751600000_i64);
    assert_eq!(body["sync"]["conflict_count"], 0);
}

#[tokio::test]
async fn audit_session_start_status_end_roundtrip() {
    let (app, _dir) = test_router().await;

    let (st, body) = req(
        app.clone(),
        "POST",
        "/api/v1/audit-sessions",
        Some(json!({ "project": "mynd" })),
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    assert_eq!(body["started"], true);

    let (st, _) = req(
        app.clone(),
        "POST",
        "/api/v1/audit-sessions",
        Some(json!({ "project": "mynd" })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    let (st, status) = req(app.clone(), "GET", "/api/v1/audit-sessions/current", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(status["active"], true);
    assert_eq!(status["project"], "mynd");

    let (st, ended) = req(
        app.clone(),
        "DELETE",
        "/api/v1/audit-sessions/current",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ended["ended"], true);
}

#[tokio::test]
async fn revise_validates_session_and_proposal() {
    // The manager checks the proposal is pending before checking session
    // state (see audit_session::revise), so exercising the "no active
    // session" 409 needs a real proposal; a bogus id would 404 either way.
    let (app, store, _dir) = test_router_with_store().await;
    put_leaf(&store, "mem_0000000000000000000000000000a001", "old").await;
    let id = propose(
        &store,
        vec![update("mem_0000000000000000000000000000a001", "new")],
        "workspace",
    )
    .await;

    let (st, _) = req(
        app.clone(),
        "POST",
        "/api/v1/audit-sessions/current/revise",
        Some(json!({ "proposal_id": id, "feedback": "word it better" })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    let (st, _) = req(
        app.clone(),
        "POST",
        "/api/v1/audit-sessions",
        Some(json!({ "project": "mynd" })),
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);

    let (st, _) = req(
        app.clone(),
        "POST",
        "/api/v1/audit-sessions/current/revise",
        Some(json!({ "proposal_id": "prop_bogus", "feedback": "word it better" })),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn hive_pair_rejects_unknown_code() {
    let (app, _codes, _dir) = test_pairing_router().await;
    // A genuinely valid join record, so the only thing wrong with this
    // request is the code: the signature is checked first (it's stateless),
    // then the single-use code is consumed.
    let identity = crate::hive::identity::generate();
    let join_record = crate::hive::roster::create_join_record(&identity, "x", 1000);
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/hive/pair",
        Some(json!({
            "code": "NOTAREALCODE",
            "join_record": {
                "device_id": join_record.device_id, "public_key": join_record.public_key,
                "name": join_record.name, "joined_at": join_record.joined_at,
                "signature": join_record.signature,
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn hive_pair_does_not_burn_the_code_on_a_bad_join_record() {
    let (app, code) = test_router_with_pairing_code(std::path::Path::new(".")).await;
    let (status, _) = req(
        app.clone(),
        "POST",
        "/api/v1/hive/pair",
        Some(json!({
            "code": code,
            "join_record": { "device_id": "hive_x", "public_key": "00", "name": "x", "joined_at": 0, "signature": "00" }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // The same code still redeems with a proper record -- the malformed
    // attempt must not have consumed it.
    let identity = crate::hive::identity::generate();
    let join_record = crate::hive::roster::create_join_record(&identity, "x", 1000);
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/hive/pair",
        Some(json!({
            "code": code,
            "join_record": {
                "device_id": join_record.device_id, "public_key": join_record.public_key,
                "name": join_record.name, "joined_at": join_record.joined_at,
                "signature": join_record.signature,
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn hive_pair_accepts_valid_code_and_join_record() {
    let identity = crate::hive::identity::generate();
    let join_record = crate::hive::roster::create_join_record(&identity, "bob-phone", 1000);

    let (app, code) = test_router_with_pairing_code(std::path::Path::new(".")).await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/hive/pair",
        Some(json!({
            "code": code,
            "join_record": {
                "device_id": join_record.device_id,
                "public_key": join_record.public_key,
                "name": join_record.name,
                "joined_at": join_record.joined_at,
                "signature": join_record.signature,
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body["roster"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["device_id"] == join_record.device_id)
    );
}

#[tokio::test]
async fn hive_roster_lists_current_members() {
    let (app, _codes, _dir) = test_hive_router().await;
    let (status, body) = req(app, "GET", "/api/v1/hive/roster", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["roster"], json!([]));
}

#[tokio::test]
async fn hive_manifest_endpoint_reports_stored_memories() {
    let (app, _codes, _dir) = test_hive_router().await;
    // test_hive_router's underlying store is empty; this test only checks
    // the endpoint's shape, not specific content, since seeding a memory
    // requires the store handle test_hive_router doesn't currently expose --
    // if a later task needs a seeded variant, extend test_hive_router rather
    // than duplicating its setup here.
    let (status, body) = req(app, "GET", "/api/v1/hive/manifest", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["memories"], json!({}));
    assert_eq!(body["tombstones"], json!({}));
    assert!(body["settings"]["hash"].is_string());
    assert!(body["tag_namespaces"]["hash"].is_string());
}

#[tokio::test]
async fn hive_pairing_code_endpoint_issues_a_redeemable_code() {
    // `/pairing-code` moved onto the plaintext app router (it's a local,
    // dashboard-triggered action, Finding C1) and issuing a code now also
    // opens the pairing-window listener. Build a minimal router exposing just
    // that endpoint with the extensions the handler needs, sharing the same
    // PairingCodeStore with the pairing router used to redeem below.
    let (store, _dir) = test_store().await;
    let pairing_codes = Arc::new(crate::hive::pairing::PairingCodeStore::new());
    let identity = crate::hive::identity::generate();
    let identity_public_key = crate::hive::identity::public_key_hex(&identity);
    // Port 0 → the OS assigns an ephemeral port, so opening the window binds a
    // real (throwaway) listener without clashing with anything.
    let pairing_window = Arc::new(crate::hive::pairing_window::PairingWindow::new(
        "127.0.0.1".to_string(),
        0,
        identity.clone(),
        crate::api::hive_pairing_router(Arc::clone(&store), pairing_codes.clone()),
    ));
    let issue_app = Router::new()
        .route(
            "/api/v1/hive/pairing-code",
            axum::routing::post(hive_issue_pairing_code),
        )
        .layer(Extension(pairing_codes.clone()))
        .layer(Extension(pairing_window))
        .layer(Extension(Arc::new(identity)));

    let (status, body) = req(issue_app, "POST", "/api/v1/hive/pairing-code", None).await;
    assert_eq!(status, StatusCode::OK);
    let code = body["code"].as_str().unwrap().to_string();
    assert_eq!(code.len(), 8);
    assert_eq!(body["public_key"].as_str().unwrap(), identity_public_key);
    assert_eq!(
        body["qr_svg"].as_str().unwrap(),
        crate::hive::pairing::pairing_qr_svg(&code, &identity_public_key)
    );

    let pair_app = hive_pairing_router(store, pairing_codes);
    let identity = crate::hive::identity::generate();
    let join_record = crate::hive::roster::create_join_record(&identity, "carol-tablet", 1000);
    let (status2, _) = req(
        pair_app,
        "POST",
        "/api/v1/hive/pair",
        Some(json!({
            "code": code,
            "join_record": {
                "device_id": join_record.device_id,
                "public_key": join_record.public_key,
                "name": join_record.name,
                "joined_at": join_record.joined_at,
                "signature": join_record.signature,
            }
        })),
    )
    .await;
    assert_eq!(
        status2,
        StatusCode::OK,
        "a code issued by the new endpoint must be redeemable via /pair"
    );
}

#[tokio::test]
async fn hive_get_memory_returns_404_for_unknown_id() {
    let (app, _codes, _dir) = test_hive_router().await;
    let (status, _) = req(
        app,
        "GET",
        "/api/v1/hive/memories/mem_doesnotexist00000000000001",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn hive_push_memory_applies_a_brand_new_memory() {
    let (app, _codes, _dir) = test_hive_router().await;
    let (status, body) = req(
        app.clone(),
        "POST",
        "/api/v1/hive/push",
        Some(json!({
            "kind": "memory", "id": "mem_pushtest00000000000000000001",
            "title": "from peer", "content": "pushed content", "tags": [],
            "layer": "workspace", "memory_type": "project",
            "updated_at": 1000,
            "hive_content_hash": crate::store::compute_hive_content_hash("from peer", "pushed content", &[], "workspace", "project"),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["outcome"], "Applied");

    let (status2, body2) = req(
        app,
        "GET",
        "/api/v1/hive/memories/mem_pushtest00000000000000000001",
        None,
    )
    .await;
    assert_eq!(status2, StatusCode::OK);
    assert_eq!(body2["title"], "from peer");
}

#[tokio::test]
async fn hive_status_reports_disabled_with_no_identity() {
    // test_router_with_store() builds the router with hive disabled (its
    // `hive_enabled` arg is `false`, `hive_identity` is `None`) -- confirms
    // the endpoint degrades gracefully rather than 500ing on a missing
    // Extension when hive was never turned on.
    let (app, _store, _dir) = test_router_with_store().await;
    let (status, body) = req(app, "GET", "/api/v1/hive/status", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["enabled"], false);
    assert!(body["identity"].is_null());
    assert_eq!(body["roster"], json!([]));
    assert_eq!(body["pending_conflict_count"], 0);
}

#[tokio::test]
async fn trusted_networks_crud_roundtrip() {
    let (app, _store, _dir) = test_router_with_store().await;

    let (status, body) = req(app.clone(), "GET", "/api/v1/hive/trusted-networks", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["trusted"], json!([]));

    let (status, body) = req(
        app.clone(),
        "POST",
        "/api/v1/hive/trusted-networks",
        Some(json!({ "id": "ssid:home-wifi", "label": "Home" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["trusted"][0]["id"], "ssid:home-wifi");
    assert_eq!(body["trusted"][0]["label"], "Home");

    let (status, body) = req(app.clone(), "GET", "/api/v1/hive/trusted-networks", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["trusted"].as_array().unwrap().len(), 1);

    let (status, body) = req(
        app.clone(),
        "DELETE",
        "/api/v1/hive/trusted-networks/ssid:home-wifi",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["trusted"], json!([]));
}

#[tokio::test]
async fn trusted_networks_endpoint_rejects_non_loopback_peer() {
    // Issue #27: these routes control the auto-pause safety feature itself,
    // so they must not be reachable by whatever reached the plaintext API
    // over a non-loopback bind -- unlike `req()`'s default loopback
    // ConnectInfo, this builds the request with a real LAN-looking peer
    // address to prove `require_loopback` actually rejects it.
    let (app, _store, _dir) = test_router_with_store().await;
    let non_loopback =
        axum::extract::ConnectInfo(std::net::SocketAddr::from(([192, 168, 1, 50], 54321)));
    let request = Request::builder()
        .method("GET")
        .uri("/api/v1/hive/trusted-networks")
        .extension(non_loopback)
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(request).await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn hive_join_rejects_non_loopback_peer() {
    // A remote caller must not be able to make this device dial an
    // attacker-chosen peer_address/peer_public_key and merge in whatever
    // roster it returns -- see the security review that flagged `hive_join`
    // being reachable without `require_loopback`, unlike its sibling
    // hive-sensitive routes.
    let identity = crate::hive::identity::generate();
    let (app, _store, _dir) = test_router_with_hive_identity(identity).await;
    let non_loopback =
        axum::extract::ConnectInfo(std::net::SocketAddr::from(([192, 168, 1, 50], 54321)));
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/hive/join")
        .header("content-type", "application/json")
        .extension(non_loopback)
        .body(Body::from(
            json!({
                "peer_address": "127.0.0.1:1", "pairing_code": "ABCDEF",
                "peer_public_key": "00".repeat(32),
            })
            .to_string(),
        ))
        .unwrap();
    let resp = app.oneshot(request).await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn revoke_device_flips_roster_entry_to_revoked() {
    let (app, store, _dir) = test_router_with_store().await;
    let identity = crate::hive::identity::generate();
    let other = crate::hive::identity::generate();
    // Seed the local device as an Active roster member -- production always
    // does this via `network_guard::spawn_hive_stack`'s idempotent self-join
    // before any revoke can be issued. `merge_roster` only applies a
    // revocation when the *revoker* (this local identity) is a currently-Active
    // roster member in the pre-merge snapshot, so this precondition must hold
    // for the handler's gossip-based revoke to take effect.
    let self_join = crate::hive::roster::create_join_record(&identity, &identity.device_id, 900);
    store
        .hive_upsert_roster_entry(&crate::hive::roster::RosterEntry {
            device_id: identity.device_id.clone(),
            public_key: crate::hive::identity::public_key_hex(&identity),
            name: identity.device_id.clone(),
            status: crate::hive::roster::RosterStatus::Active,
            joined_at: 900,
            revoked_at: None,
            revoked_by: None,
            join_record: self_join,
            revocation_record: None,
        })
        .await
        .unwrap();
    let join = crate::hive::roster::create_join_record(&other, "bob-phone", 1000);
    store
        .hive_upsert_roster_entry(&crate::hive::roster::RosterEntry {
            device_id: other.device_id.clone(),
            public_key: crate::hive::identity::public_key_hex(&other),
            name: "bob-phone".to_string(),
            status: crate::hive::roster::RosterStatus::Active,
            joined_at: 1000,
            revoked_at: None,
            revoked_by: None,
            join_record: join,
            revocation_record: None,
        })
        .await
        .unwrap();

    // This handler needs a local identity Extension to sign the revocation
    // as -- test_router_with_store() builds with hive disabled (no
    // identity), so this test builds its own tiny router the same way
    // test_router_with_pairing_code does for a hive-specific extension need.
    let app = app.layer(axum::extract::Extension(std::sync::Arc::new(identity)));

    let (status, body) = req(
        app,
        "POST",
        &format!("/api/v1/hive/roster/{}/revoke", other.device_id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["revoked"], true);

    let roster = store.hive_list_roster().await.unwrap();
    let entry = roster
        .iter()
        .find(|e| e.device_id == other.device_id)
        .unwrap();
    assert_eq!(entry.status, crate::hive::roster::RosterStatus::Revoked);
}

#[tokio::test]
async fn revoke_device_404s_for_unknown_device() {
    let (app, _store, _dir) = test_router_with_store().await;
    let identity = crate::hive::identity::generate();
    let app = app.layer(axum::extract::Extension(std::sync::Arc::new(identity)));
    let (status, _) = req(app, "POST", "/api/v1/hive/roster/hive_unknown/revoke", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn revoke_device_errors_when_local_device_not_yet_active_member() {
    let (app, store, _dir) = test_router_with_store().await;
    let identity = crate::hive::identity::generate();
    let other = crate::hive::identity::generate();
    // Deliberately do NOT seed the local identity as an Active roster member
    // -- this mirrors production before `network_guard::spawn_hive_stack`'s
    // self-join has run (e.g. hive started paused on an untrusted network).
    // `merge_roster` requires the revoker to already be Active in the
    // pre-merge snapshot, so the revocation below must be silently rejected.
    let join = crate::hive::roster::create_join_record(&other, "bob-phone", 1000);
    store
        .hive_upsert_roster_entry(&crate::hive::roster::RosterEntry {
            device_id: other.device_id.clone(),
            public_key: crate::hive::identity::public_key_hex(&other),
            name: "bob-phone".to_string(),
            status: crate::hive::roster::RosterStatus::Active,
            joined_at: 1000,
            revoked_at: None,
            revoked_by: None,
            join_record: join,
            revocation_record: None,
        })
        .await
        .unwrap();

    let app = app.layer(axum::extract::Extension(std::sync::Arc::new(identity)));

    let (status, body) = req(
        app,
        "POST",
        &format!("/api/v1/hive/roster/{}/revoke", other.device_id),
        None,
    )
    .await;
    // Must NOT be the false-success 200 `{"revoked": true}` -- the merge
    // silently no-oped because the local device isn't a trusted revoker yet.
    assert_eq!(status, StatusCode::CONFLICT);
    assert_ne!(body["revoked"], true);

    let roster = store.hive_list_roster().await.unwrap();
    let entry = roster
        .iter()
        .find(|e| e.device_id == other.device_id)
        .unwrap();
    assert_eq!(entry.status, crate::hive::roster::RosterStatus::Active);
}

#[tokio::test]
async fn revoke_device_404s_for_already_revoked_device() {
    let (app, store, _dir) = test_router_with_store().await;
    let identity = crate::hive::identity::generate();
    let other = crate::hive::identity::generate();
    // Seed the local device as an Active roster member, same as
    // `revoke_device_flips_roster_entry_to_revoked`.
    let self_join = crate::hive::roster::create_join_record(&identity, &identity.device_id, 900);
    store
        .hive_upsert_roster_entry(&crate::hive::roster::RosterEntry {
            device_id: identity.device_id.clone(),
            public_key: crate::hive::identity::public_key_hex(&identity),
            name: identity.device_id.clone(),
            status: crate::hive::roster::RosterStatus::Active,
            joined_at: 900,
            revoked_at: None,
            revoked_by: None,
            join_record: self_join,
            revocation_record: None,
        })
        .await
        .unwrap();

    // Seed the second device already in Revoked state, set directly on the
    // roster entry -- no need to go through a real revoke first.
    let join = crate::hive::roster::create_join_record(&other, "bob-phone", 1000);
    let revocation =
        crate::hive::roster::create_revocation_record(&identity, &other.device_id, 1100);
    store
        .hive_upsert_roster_entry(&crate::hive::roster::RosterEntry {
            device_id: other.device_id.clone(),
            public_key: crate::hive::identity::public_key_hex(&other),
            name: "bob-phone".to_string(),
            status: crate::hive::roster::RosterStatus::Revoked,
            joined_at: 1000,
            revoked_at: Some(1100),
            revoked_by: Some(identity.device_id.clone()),
            join_record: join,
            revocation_record: Some(revocation),
        })
        .await
        .unwrap();

    let app = app.layer(axum::extract::Extension(std::sync::Arc::new(identity)));

    let (status, _) = req(
        app,
        "POST",
        &format!("/api/v1/hive/roster/{}/revoke", other.device_id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn set_hive_enabled_persists_override_and_signals_restart() {
    let (app, store, _dir) = test_router_with_store().await;
    let restart_notify = Arc::new(tokio::sync::Notify::new());
    let app = app.layer(axum::extract::Extension(restart_notify.clone()));

    let notified = restart_notify.notified();
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/hive/enabled",
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["restarting"], true);
    assert_eq!(store.hive_enabled_override().await.unwrap(), Some(true));

    // The handler must have called .notify_one() -- this resolves
    // immediately rather than hanging if it did.
    tokio::time::timeout(std::time::Duration::from_secs(1), notified)
        .await
        .expect("hive_set_enabled must signal the restart Notify");
}

#[tokio::test]
async fn hive_pair_rejects_invalid_join_record_signature() {
    let (app, code) = test_router_with_pairing_code(std::path::Path::new(".")).await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/hive/pair",
        Some(json!({
            "code": code,
            // A well-formed but forged record: real device_id/public_key
            // shape, but a signature that cannot verify against it.
            "join_record": {
                "device_id": "hive_forged", "public_key": "00".repeat(32),
                "name": "forged", "joined_at": 1000, "signature": "00".repeat(64),
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn hive_get_settings_returns_defaults_then_reflects_override() {
    let (app, store, _dir) = test_hive_router_with_store().await;
    let (status, body) = req(app.clone(), "GET", "/api/v1/hive/settings", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["sync_interval_seconds"], 300);
    assert_eq!(body["ping_interval_seconds"], 60);
    assert_eq!(body["updated_at"], 0);

    store
        .set_hive_settings_override(120, 30, 5000)
        .await
        .unwrap();
    let (status, body) = req(app, "GET", "/api/v1/hive/settings", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["sync_interval_seconds"], 120);
    assert_eq!(body["ping_interval_seconds"], 30);
    assert_eq!(body["updated_at"], 5000);
}

#[tokio::test]
async fn hive_get_tag_namespaces_returns_registry_and_updated_at() {
    let (app, store, _dir) = test_hive_router_with_store().await;
    store
        .set_meta("tag_namespaces_updated_at", "1234")
        .await
        .unwrap();
    let (status, body) = req(app, "GET", "/api/v1/hive/tag-namespaces", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["updated_at"], 1234);
    assert!(body["namespaces"].is_object());
}

#[tokio::test]
async fn hive_push_tombstone_deletes_a_staler_local_copy() {
    let (app, store, _dir) = test_hive_router_with_store().await;
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_tombtest0000000000000000001",
            title: "will be tombstoned",
            content: "c",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    // Newer than the local row, but inside the clock-skew tolerance -- a
    // deletion further in the future than that is rejected (see
    // `hive_push_rejects_tombstone_with_implausible_future_timestamp`).
    let slightly_ahead = chrono::Utc::now().timestamp() + 100;

    let (status, body) = req(
        app,
        "POST",
        "/api/v1/hive/push",
        Some(json!({
            "kind": "tombstone",
            "memory_id": "mem_tombtest0000000000000000001",
            "deleted_at": slightly_ahead,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["outcome"], "tombstone_processed");
    assert!(
        store
            .recall_by_id("mem_tombtest0000000000000000001")
            .await
            .unwrap()
            .is_none()
    );
    // The peer's deletion time is what gets recorded, not "when we heard".
    assert_eq!(
        store
            .hive_tombstone_for("mem_tombtest0000000000000000001")
            .await
            .unwrap(),
        Some(slightly_ahead)
    );
}

#[tokio::test]
async fn hive_push_tombstone_for_unknown_id_records_the_tombstone() {
    // Nothing to delete, but the tombstone is still recorded so a later push
    // of that memory from a peer that hasn't caught up can't resurrect it.
    let (app, store, _dir) = test_hive_router_with_store().await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/hive/push",
        Some(json!({
            "kind": "tombstone",
            "memory_id": "mem_doesnotexist00000000000002",
            "deleted_at": 9999,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["outcome"], "tombstone_processed");
    assert_eq!(
        store
            .hive_tombstone_for("mem_doesnotexist00000000000002")
            .await
            .unwrap(),
        Some(9999)
    );
}

#[tokio::test]
async fn hive_push_rejects_tombstone_with_implausible_future_timestamp() {
    let (app, store, _dir) = test_hive_router_with_store().await;
    let far_future = chrono::Utc::now().timestamp() + 10_000;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/hive/push",
        Some(json!({
            "kind": "tombstone",
            "memory_id": "mem_futuretomb000000000000001",
            "deleted_at": far_future,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        store
            .hive_tombstone_for("mem_futuretomb000000000000001")
            .await
            .unwrap()
            .is_none(),
        "a far-future tombstone must not be recorded -- it would block every later re-creation"
    );
}

#[tokio::test]
async fn hive_push_rejects_settings_with_implausible_timestamp_or_interval() {
    let (app, store, _dir) = test_hive_router_with_store().await;
    let far_future = chrono::Utc::now().timestamp() + 10_000;
    let (status, _) = req(
        app.clone(),
        "POST",
        "/api/v1/hive/push",
        Some(json!({
            "kind": "settings", "sync_interval_seconds": 90, "ping_interval_seconds": 15,
            "updated_at": far_future,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // A zero interval would turn the sync/ping loops into a busy-spin; an
    // enormous ping interval would freeze the roster-verifier hot-reload
    // (and so revocations) on every device that accepted it.
    for (sync_s, ping_s) in [(0, 60), (300, 0), (300, 10_000_000)] {
        let (status, _) = req(
            app.clone(),
            "POST",
            "/api/v1/hive/push",
            Some(json!({
                "kind": "settings", "sync_interval_seconds": sync_s,
                "ping_interval_seconds": ping_s, "updated_at": 5000,
            })),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "intervals ({sync_s}, {ping_s}) must be rejected"
        );
    }
    assert_eq!(store.hive_settings_override().await.unwrap(), None);
}

#[tokio::test]
async fn hive_push_rejects_malformed_tag_namespaces() {
    let (app, store, _dir) = test_hive_router_with_store().await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/hive/push",
        Some(json!({
            "kind": "tag_namespaces",
            // `values` must be an array of strings; this would previously
            // have been persisted verbatim.
            "namespaces": { "project": { "color": "#000", "values": "not-an-array" } },
            "updated_at": 5000,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        store
            .get_meta("tag_namespaces_updated_at")
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn hive_push_settings_applies_when_newer_keeps_local_when_older() {
    let (app, store, _dir) = test_hive_router_with_store().await;

    let (status, body) = req(
        app.clone(),
        "POST",
        "/api/v1/hive/push",
        Some(json!({
            "kind": "settings", "sync_interval_seconds": 90, "ping_interval_seconds": 15,
            "updated_at": 5000,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["outcome"], "applied");
    assert_eq!(
        store.hive_settings_override().await.unwrap(),
        Some((90, 15, 5000))
    );

    // An older update must not overwrite the newer local one.
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/hive/push",
        Some(json!({
            "kind": "settings", "sync_interval_seconds": 999, "ping_interval_seconds": 999,
            "updated_at": 1,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["outcome"], "kept_local");
    assert_eq!(
        store.hive_settings_override().await.unwrap(),
        Some((90, 15, 5000))
    );
}

#[tokio::test]
async fn hive_push_tag_namespaces_applies_when_newer_keeps_local_when_older() {
    let (app, store, _dir) = test_hive_router_with_store().await;

    let (status, body) = req(
        app.clone(),
        "POST",
        "/api/v1/hive/push",
        Some(json!({
            "kind": "tag_namespaces",
            "namespaces": { "project": { "color": "#000", "values": ["x"] } },
            "updated_at": 5000,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["outcome"], "applied");
    assert_eq!(
        store
            .get_meta("tag_namespaces_updated_at")
            .await
            .unwrap()
            .unwrap(),
        "5000"
    );

    let (status, body) = req(
        app,
        "POST",
        "/api/v1/hive/push",
        Some(json!({
            "kind": "tag_namespaces", "namespaces": {}, "updated_at": 1,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["outcome"], "kept_local");
    assert_eq!(
        store
            .get_meta("tag_namespaces_updated_at")
            .await
            .unwrap()
            .unwrap(),
        "5000"
    );
}

#[tokio::test]
async fn hive_push_roster_merges_incoming_entries() {
    let (app, store, _dir) = test_hive_router_with_store().await;
    let peer = crate::hive::identity::generate();
    let join = crate::hive::roster::create_join_record(&peer, "peer-device", 1000);
    let entry = crate::hive::roster::RosterEntry {
        device_id: peer.device_id.clone(),
        public_key: crate::hive::identity::public_key_hex(&peer),
        name: "peer-device".to_string(),
        status: crate::hive::roster::RosterStatus::Active,
        joined_at: 1000,
        revoked_at: None,
        revoked_by: None,
        join_record: join,
        revocation_record: None,
    };

    let (status, body) = req(
        app,
        "POST",
        "/api/v1/hive/push",
        Some(json!({ "kind": "roster", "roster": [entry] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["outcome"], "merged");
    let roster = store.hive_list_roster().await.unwrap();
    assert!(roster.iter().any(|e| e.device_id == peer.device_id));
}

#[tokio::test]
async fn hive_status_reports_identity_and_roster_member_fields() {
    let identity = crate::hive::identity::generate();
    let other = crate::hive::identity::generate();
    let (app, store, _dir) = test_router_with_hive_identity(identity.clone()).await;

    let join = crate::hive::roster::create_join_record(&other, "bob-phone", 1000);
    store
        .hive_upsert_roster_entry(&crate::hive::roster::RosterEntry {
            device_id: other.device_id.clone(),
            public_key: crate::hive::identity::public_key_hex(&other),
            name: "bob-phone".to_string(),
            status: crate::hive::roster::RosterStatus::Active,
            joined_at: 1000,
            revoked_at: None,
            revoked_by: None,
            join_record: join,
            revocation_record: None,
        })
        .await
        .unwrap();
    store
        .hive_upsert_peer_status(&other.device_id, true, Some(2000))
        .await
        .unwrap();

    let (status, body) = req(app, "GET", "/api/v1/hive/status", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["enabled"], true);
    assert_eq!(body["identity"]["device_id"], identity.device_id);
    assert_eq!(body["sync_port"], 4570);
    let roster = body["roster"].as_array().unwrap();
    let entry = roster
        .iter()
        .find(|e| e["device_id"] == other.device_id)
        .expect("pushed roster entry must be present");
    assert_eq!(entry["status"], "active");
    assert_eq!(entry["online"], true);
    assert_eq!(entry["last_synced_at"], 2000);
}

#[tokio::test]
async fn hive_join_rejects_malformed_peer_public_key() {
    let identity = crate::hive::identity::generate();
    let (app, _store, _dir) = test_router_with_hive_identity(identity).await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/hive/join",
        Some(json!({
            "peer_address": "127.0.0.1:1", "pairing_code": "ABCDEF",
            "peer_public_key": "not-hex",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn hive_join_reports_bad_gateway_when_peer_unreachable() {
    let identity = crate::hive::identity::generate();
    let target = crate::hive::identity::generate();
    let (app, _store, _dir) = test_router_with_hive_identity(identity).await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/hive/join",
        Some(json!({
            // Port 1 on loopback: nothing listens there, so this exercises
            // the "could not reach peer" BAD_GATEWAY branch without needing
            // a real peer TLS listener.
            "peer_address": "127.0.0.1:1", "pairing_code": "ABCDEF",
            "peer_public_key": crate::hive::identity::public_key_hex(&target),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn pairing_code_endpoint_rejects_non_loopback_peer() {
    // Issuing a code returns everything needed to pair an attacker-owned
    // device into the hive (the code AND this device's public key) and opens
    // the pairing listener -- so on a non-loopback bind it must be as
    // unreachable to LAN callers as `hive_join`/revoke/enabled are.
    let identity = crate::hive::identity::generate();
    let (app, _store, _dir) = test_router_with_hive_identity(identity).await;
    let non_loopback =
        axum::extract::ConnectInfo(std::net::SocketAddr::from(([192, 168, 1, 50], 54321)));
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/hive/pairing-code")
        .extension(non_loopback)
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(request).await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn require_loopback_accepts_ipv4_mapped_ipv6_loopback() {
    // A 127.0.0.1 client arriving on a server bound to `::` shows up as
    // `::ffff:127.0.0.1`; the local dashboard must not be locked out of its
    // own hive controls by a dual-stack bind.
    let (app, _store, _dir) = test_router_with_store().await;
    let mapped = axum::extract::ConnectInfo(std::net::SocketAddr::from((
        std::net::Ipv4Addr::LOCALHOST.to_ipv6_mapped(),
        54321,
    )));
    let request = Request::builder()
        .method("GET")
        .uri("/api/v1/hive/trusted-networks")
        .extension(mapped)
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(request).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn revoke_device_refuses_to_revoke_self() {
    let identity = crate::hive::identity::generate();
    let (app, store, _dir) = test_router_with_hive_identity(identity.clone()).await;
    let self_join = crate::hive::roster::create_join_record(&identity, "self", 1000);
    store
        .hive_upsert_roster_entry(&crate::hive::roster::RosterEntry {
            device_id: identity.device_id.clone(),
            public_key: crate::hive::identity::public_key_hex(&identity),
            name: "self".to_string(),
            status: crate::hive::roster::RosterStatus::Active,
            joined_at: 1000,
            revoked_at: None,
            revoked_by: None,
            join_record: self_join,
            revocation_record: None,
        })
        .await
        .unwrap();

    let (status, _) = req(
        app,
        "POST",
        &format!("/api/v1/hive/roster/{}/revoke", identity.device_id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let roster = store.hive_list_roster().await.unwrap();
    assert_eq!(roster[0].status, crate::hive::roster::RosterStatus::Active);
}

#[tokio::test]
async fn hive_status_marks_this_devices_own_roster_entry() {
    let identity = crate::hive::identity::generate();
    let other = crate::hive::identity::generate();
    let (app, store, _dir) = test_router_with_hive_identity(identity.clone()).await;
    for (who, name) in [(&identity, "self"), (&other, "other")] {
        store
            .hive_upsert_roster_entry(&crate::hive::roster::RosterEntry {
                device_id: who.device_id.clone(),
                public_key: crate::hive::identity::public_key_hex(who),
                name: name.to_string(),
                status: crate::hive::roster::RosterStatus::Active,
                joined_at: 1000,
                revoked_at: None,
                revoked_by: None,
                join_record: crate::hive::roster::create_join_record(who, name, 1000),
                revocation_record: None,
            })
            .await
            .unwrap();
    }
    let (status, body) = req(app, "GET", "/api/v1/hive/status", None).await;
    assert_eq!(status, StatusCode::OK);
    let roster = body["roster"].as_array().unwrap();
    let flag_for = |id: &str| {
        roster.iter().find(|e| e["device_id"] == id).unwrap()["is_self"]
            .as_bool()
            .unwrap()
    };
    assert!(flag_for(&identity.device_id));
    assert!(!flag_for(&other.device_id));
}

#[tokio::test]
async fn set_hive_enabled_refuses_when_cloud_sync_is_enabled() {
    // config.toml already refuses [sync] + [hive]; the DB override must not
    // be a way around that.
    let (store, dir) = test_store().await;
    let (events, _) = broadcast::channel(16);
    let audit = test_audit_manager(Arc::clone(&store), dir.path(), events.clone());
    let app = router(
        Arc::clone(&store),
        None,
        SyncSettings {
            enabled: true,
            ..SyncSettings::default()
        },
        None,
        "http://127.0.0.1:3457",
        events,
        audit,
        test_update_state(),
        test_agent_settings(),
        true,
        false,
        None,
        Arc::new(crate::hive::pairing::PairingCodeStore::new()),
        None,
        crate::api::HiveSyncPort(0),
    )
    .layer(axum::extract::Extension(Arc::new(
        tokio::sync::Notify::new(),
    )));

    let (status, _) = req(
        app,
        "POST",
        "/api/v1/hive/enabled",
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(store.hive_enabled_override().await.unwrap(), None);
}

#[tokio::test]
async fn hive_pair_refuses_a_revoked_device_and_keeps_it_revoked() {
    let (store, _dir) = test_store().await;
    let pairing_codes = Arc::new(crate::hive::pairing::PairingCodeStore::new());
    let issued = pairing_codes.issue(chrono::Utc::now().timestamp());
    let app = hive_pairing_router(Arc::clone(&store), pairing_codes);

    let revoked = crate::hive::identity::generate();
    let join_record = crate::hive::roster::create_join_record(&revoked, "revoked-laptop", 1000);
    store
        .hive_upsert_roster_entry(&crate::hive::roster::RosterEntry {
            device_id: revoked.device_id.clone(),
            public_key: crate::hive::identity::public_key_hex(&revoked),
            name: "revoked-laptop".to_string(),
            status: crate::hive::roster::RosterStatus::Revoked,
            joined_at: 1000,
            revoked_at: Some(2000),
            revoked_by: Some("hive_someoneelse".to_string()),
            join_record: join_record.clone(),
            revocation_record: None,
        })
        .await
        .unwrap();

    let (status, _) = req(
        app,
        "POST",
        "/api/v1/hive/pair",
        Some(json!({
            "code": issued.code,
            "join_record": {
                "device_id": join_record.device_id, "public_key": join_record.public_key,
                "name": join_record.name, "joined_at": join_record.joined_at,
                "signature": join_record.signature,
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let roster = store.hive_list_roster().await.unwrap();
    assert_eq!(roster[0].status, crate::hive::roster::RosterStatus::Revoked);
}

#[tokio::test]
async fn create_memory_with_org_layer_routes_to_org_store_when_configured() {
    let (app, _dir, _org_dir) = test_router_with_org().await;
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/memories")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "title": "t", "content": "c", "layer": "org" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    let id = json["id"].as_str().unwrap().to_string();

    // Confirm it landed in org, not primary, by checking it's retrievable
    // (get_memory's org fallback from Task 3 makes this ambiguous on its
    // own, so this test instead directly inspects the response's layer).
    let get_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/memories/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let get_body = get_resp.into_body().collect().await.unwrap().to_bytes();
    let get_json: Value = serde_json::from_slice(&get_body).unwrap();
    assert_eq!(get_json["layer"], "org");
}

#[tokio::test]
async fn create_memory_with_org_layer_errors_when_not_configured() {
    let (app, _dir) = test_router().await;
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/memories")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "title": "t", "content": "c", "layer": "org" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        json["error"],
        "org layer not configured — set [org_sync] in the global config"
    );
}

#[tokio::test]
async fn list_memories_includes_org_entries_when_configured() {
    let (app, _dir, _org_dir) = test_router_with_org().await;
    // Create one workspace memory and one org memory via the API itself.
    for layer in ["workspace", "org"] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/memories")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "title": layer, "content": "c", "layer": layer }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);
    }

    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/memories")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    let titles: Vec<&str> = json["memories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["title"].as_str().unwrap())
        .collect();
    assert!(titles.contains(&"workspace"));
    assert!(titles.contains(&"org"));
}

#[tokio::test]
async fn search_includes_org_entries_when_configured() {
    let (app, _dir, _org_dir) = test_router_with_org().await;
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/memories")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "title": "orgsearchable", "content": "unique org content", "layer": "org" })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/search?q=orgsearchable")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["count"], 1);
    assert_eq!(json["results"][0]["title"], "orgsearchable");
}

// POST /api/v1/update/apply runs the real install script + process-replacing
// restart on success (see update::do_update), which must never run inside a
// test — only its refusal paths are exercised here.
#[tokio::test]
async fn apply_update_refuses_without_explicit_confirmation() {
    let (app, _dir) = test_router().await;
    // No body at all: the Json extractor rejects it before the handler runs.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/update/apply")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        resp.status().is_client_error(),
        "bodyless apply must fail, got {}",
        resp.status()
    );
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/update/apply",
        Some(json!({ "confirm": false })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["error"].as_str().unwrap().contains("confirm"));
}

#[tokio::test]
async fn apply_update_refuses_when_disabled_in_config() {
    let update_state = test_update_state();
    update_state.write().await.apply_enabled = false;
    let (app, _dir) = test_router_with_update_state(update_state).await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/update/apply",
        Some(json!({ "confirm": true })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("allow_apply_from_api")
    );
}

#[tokio::test]
async fn get_update_state_reports_idle_by_default() {
    let (app, _dir) = test_router().await;
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/update")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "idle");
    assert_eq!(json["available"], false);
}

#[tokio::test]
async fn sse_events_endpoint_responds_with_event_stream_headers() {
    let (app, _dir) = test_router().await;
    // Only check status/headers — the body is an infinite keep-alive stream,
    // so it must never be collected/awaited to completion in a test.
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/events")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers()["content-type"], "text/event-stream");
}

#[tokio::test]
async fn import_moves_a_root_claim_within_one_batch() {
    let (app, store, _dir) = test_router_with_store().await;
    let root_tags = ["role:root".to_string(), "project:mynd".to_string()];
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_root_a",
            title: "root a",
            content: "c",
            tags: &root_tags,
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/import",
        Some(json!({ "memories": [
            { "id": "mem_root_b", "title": "root b", "content": "c", "tags": ["role:root", "project:mynd"] },
            { "id": "mem_root_a", "title": "root a", "content": "c", "tags": ["project:mynd"] },
        ] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        store.find_root(Some("mynd")).await.unwrap().unwrap().id,
        "mem_root_b"
    );
}

#[tokio::test]
async fn import_accepts_an_index_oversized_by_its_pointer_lines() {
    let (app, store, _dir) = test_router_with_store().await;
    store.set_meta("max_content_tokens", "12").await.unwrap();
    let pointers: Vec<String> = (0..5)
        .map(|n| format!("- [a pointer describing child number {n} in words](child:mem_{n:032x})"))
        .collect();
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/import",
        Some(json!({ "memories": [
            { "id": "mem_index", "title": "index", "content": format!("intro\n{}", pointers.join("\n")) },
        ] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn import_keeps_two_roots_for_one_project_like_sync() {
    let (app, store, _dir) = test_router_with_store().await;
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_r0",
            title: "r0",
            content: "c",
            tags: &["role:root".to_string(), "project:mynd".to_string()],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/import",
        Some(json!({ "memories": [
            { "id": "mem_r1", "title": "r1", "content": "c", "tags": ["role:root", "project:mynd"] },
            { "id": "mem_r2", "title": "r2", "content": "c", "tags": ["role:root", "project:other"] },
            { "id": "mem_r3", "title": "r3", "content": "c", "tags": ["role:root", "project:other"] },
        ] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(store.count().await.unwrap(), 4);
}

#[tokio::test]
async fn import_restores_the_status_of_a_content_link_edge() {
    let (app, store, _dir) = test_router_with_store().await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/import",
        Some(json!({
            "memories": [
                { "id": "mem_0000000000000000000000000000000a", "title": "a", "content": "[see b](mem_0000000000000000000000000000000b)" },
                { "id": "mem_0000000000000000000000000000000b", "title": "b", "content": "c" },
            ],
            "edges": [
                { "source_id": "mem_0000000000000000000000000000000a", "target_id": "mem_0000000000000000000000000000000b", "relationship": "sibling",
                  "status": "rejected", "link_text": "see b", "reason": "not related" },
            ],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let edges = store.list_edges(None).await.unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].status, "rejected");
    assert_eq!(edges[0].reason.as_deref(), Some("not related"));
}

#[tokio::test]
async fn rest_create_and_patch_report_a_second_root_as_422() {
    let (app, _store, _dir) = test_router_with_store().await;
    let tags = json!(["role:root", "project:mynd"]);
    let (status, _) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(json!({ "title": "root", "content": "c", "tags": tags })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(json!({ "title": "second", "content": "c", "tags": tags })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = req(
        app.clone(),
        "POST",
        "/api/v1/memories",
        Some(json!({ "title": "plain", "content": "c" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = body["id"].as_str().unwrap();
    let (status, _) = req(
        app,
        "PATCH",
        &format!("/api/v1/memories/{id}"),
        Some(json!({ "tags": tags })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn import_rejects_a_bad_tag_without_writing_anything() {
    let (app, store, _dir) = test_router_with_store().await;
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/import",
        Some(json!({ "memories": [
            { "id": "mem_ok", "title": "ok", "content": "c" },
            { "id": "mem_bad", "title": "bad", "content": "c", "tags": ["role:bogus"] },
        ] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(
        body["error"].as_str().unwrap().contains("mem_bad:"),
        "{body}"
    );
    assert_eq!(store.count().await.unwrap(), 0);
}

#[tokio::test]
async fn import_restores_an_edge_whose_reverse_came_from_a_content_link() {
    let (app, store, _dir) = test_router_with_store().await;
    let (a, b) = (
        "mem_0000000000000000000000000000000a",
        "mem_0000000000000000000000000000000b",
    );
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/import",
        Some(json!({
            "memories": [
                { "id": a, "title": "a", "content": format!("[see b]({b})") },
                { "id": b, "title": "b", "content": "c" },
            ],
            "edges": [
                { "source_id": b, "target_id": a, "relationship": "sibling", "status": "rejected" },
            ],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let edges = store.list_edges(None).await.unwrap();
    let reverse = edges.iter().find(|e| e.source_id == b).unwrap();
    assert_eq!(reverse.status, "rejected");
}

#[tokio::test]
async fn tag_endpoints_report_a_root_conflict_as_422() {
    let (app, store, _dir) = test_router_with_store().await;
    for (id, tags) in [
        ("mem_org", vec!["role:root"]),
        ("mem_root", vec!["role:root", "project:mynd"]),
        ("mem_leaf", vec!["project:mynd"]),
    ] {
        let tags: Vec<String> = tags.into_iter().map(String::from).collect();
        store
            .store(&crate::store::NewMemoryRow {
                id,
                title: id,
                content: "c",
                tags: &tags,
                token_count: None,
                layer: "workspace",
                memory_type: "project",
            })
            .await
            .unwrap();
    }
    let (status, body) = req(
        app.clone(),
        "POST",
        "/api/v1/memories/mem_leaf/tags/add",
        Some(json!({ "tags": ["role:root"] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, body) = req(
        app,
        "POST",
        "/api/v1/memories/mem_root/tags/remove",
        Some(json!({ "tags": ["project:mynd"] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
}

#[tokio::test]
async fn project_tree_returns_the_workspace_tree_without_content() {
    let (app, store, _dir) = test_router_with_store().await;
    let root = "mem_0000000000000000000000000000a001";
    store
        .store(&crate::store::NewMemoryRow {
            id: root,
            title: "root",
            content: "# r",
            tags: &["role:root".to_string(), "project:mynd".to_string()],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    store
        .store_with_parent(
            &crate::store::NewMemoryRow {
                id: "mem_0000000000000000000000000000a002",
                title: "leaf",
                content: "secret body",
                tags: &["project:mynd".to_string()],
                token_count: None,
                layer: "workspace",
                memory_type: "project",
            },
            root,
            "leaf: what it holds",
        )
        .await
        .unwrap();

    let (status, body) = req(app, "GET", "/api/v1/projects/Mynd/tree", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["project"], "mynd");
    assert_eq!(body["root_id"], root);
    assert_eq!(body["nodes"][1]["title"], "leaf");
    assert_eq!(
        body["nodes"][0]["pointers"][0]["text"],
        "leaf: what it holds"
    );
    assert!(!body.to_string().contains("secret body"));
}

#[tokio::test]
async fn project_tree_for_the_org_layer_without_an_org_store_is_422() {
    let (app, _dir) = test_router().await;
    let (status, body) = req(app, "GET", "/api/v1/projects/mynd/tree?layer=org", None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("org layer not configured")
    );
}

async fn propose(
    store: &SqliteStore,
    ops: Vec<crate::proposals::ProposalOp>,
    layer: &str,
) -> String {
    let base = store.validate_proposal_ops(&ops).await.unwrap();
    store
        .create_proposal(
            &crate::proposals::NewProposal {
                project: "mynd",
                layer,
                kind: "stale-pointer",
                summary: "fix",
                reason: "because",
                ops: &ops,
            },
            &base,
        )
        .await
        .unwrap()
}

async fn put_leaf(store: &SqliteStore, id: &str, content: &str) {
    store
        .store(&crate::store::NewMemoryRow {
            id,
            title: "leaf",
            content,
            tags: &["project:mynd".to_string()],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
}

fn update(id: &str, content: &str) -> crate::proposals::ProposalOp {
    crate::proposals::ProposalOp::Update {
        id: id.to_string(),
        content: Some(content.to_string()),
        tags: None,
    }
}

#[tokio::test]
async fn audit_proposals_list_apply_and_reject() {
    let (app, store, _dir) = test_router_with_store().await;
    put_leaf(&store, "mem_0000000000000000000000000000a001", "old").await;
    let id = propose(
        &store,
        vec![update("mem_0000000000000000000000000000a001", "new")],
        "workspace",
    )
    .await;

    let (status, body) = req(
        app.clone(),
        "GET",
        "/api/v1/audit-proposals?project=mynd",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["proposals"][0]["id"], id.as_str());

    let (status, body) = req(
        app.clone(),
        "POST",
        &format!("/api/v1/audit-proposals/{id}/apply"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["touched"][0], "mem_0000000000000000000000000000a001");
    assert_eq!(
        store
            .recall_by_id("mem_0000000000000000000000000000a001")
            .await
            .unwrap()
            .unwrap()
            .content,
        "new"
    );

    let (status, _) = req(
        app.clone(),
        "POST",
        &format!("/api/v1/audit-proposals/{id}/apply"),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "an applied proposal cannot apply twice"
    );

    let other = propose(
        &store,
        vec![update("mem_0000000000000000000000000000a001", "newer")],
        "workspace",
    )
    .await;
    let (status, _) = req(
        app.clone(),
        "POST",
        &format!("/api/v1/audit-proposals/{other}/reject"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        store
            .list_proposals(Some("mynd"), "pending")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn applying_a_stale_proposal_is_409_and_writes_nothing() {
    let (app, store, _dir) = test_router_with_store().await;
    put_leaf(&store, "mem_0000000000000000000000000000a001", "old").await;
    let id = propose(
        &store,
        vec![update(
            "mem_0000000000000000000000000000a001",
            "from proposal",
        )],
        "workspace",
    )
    .await;
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    store
        .update(
            "mem_0000000000000000000000000000a001",
            "leaf",
            "hand edit",
            &["project:mynd".to_string()],
        )
        .await
        .unwrap();
    let (status, body) = req(
        app,
        "POST",
        &format!("/api/v1/audit-proposals/{id}/apply"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(body["error"].as_str().unwrap().contains("stale"), "{body}");
    assert_eq!(
        store
            .recall_by_id("mem_0000000000000000000000000000a001")
            .await
            .unwrap()
            .unwrap()
            .content,
        "hand edit"
    );
}

#[tokio::test]
async fn approving_a_create_only_proposal_twice_at_once_applies_it_once() {
    let (app, store, _dir) = test_router_with_store().await;
    let ops = vec![crate::proposals::ProposalOp::Create {
        r#ref: "note".into(),
        title: "new note".into(),
        content: "body".into(),
        tags: vec!["project:mynd".into()],
        parent: None,
        pointer: None,
    }];
    let id = propose(&store, ops, "workspace").await;
    let path = format!("/api/v1/audit-proposals/{id}/apply");
    let (a, b) = tokio::join!(
        req(app.clone(), "POST", &path, None),
        req(app.clone(), "POST", &path, None),
    );
    let mut codes = [a.0, b.0];
    codes.sort();
    assert_eq!(codes, [StatusCode::OK, StatusCode::CONFLICT]);
    assert_eq!(store.count().await.unwrap(), 1, "one memory, not two");
}

#[tokio::test]
async fn applying_an_org_proposal_without_an_org_store_is_422() {
    let (app, store, _dir) = test_router_with_store().await;
    let base = std::collections::HashMap::new();
    let id = store
        .create_proposal(
            &crate::proposals::NewProposal {
                project: "mynd",
                layer: "org",
                kind: "orphan",
                summary: "s",
                reason: "r",
                ops: &[update("mem_0000000000000000000000000000c001", "x")],
            },
            &base,
        )
        .await
        .unwrap();
    let (status, body) = req(
        app,
        "POST",
        &format!("/api/v1/audit-proposals/{id}/apply"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("org layer not configured")
    );
}

#[tokio::test]
async fn audit_session_requires_a_project() {
    let (app, _dir) = test_router().await;
    let (status, _) = req(
        app,
        "POST",
        "/api/v1/audit-sessions",
        Some(json!({ "project": "  " })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

// --- #227: org identity and Wardn state on /status, and org members ---

fn wardn_for(
    fake: &crate::wardn::fake::FakeWardn,
    dir: &TempDir,
    key: Option<&str>,
) -> crate::wardn::SharedWardn {
    crate::wardn::Wardn::new(
        fake.url.clone(),
        key.map(String::from),
        dir.path().join("wardn-cache.json"),
    )
}

fn recent(t: &Value) -> bool {
    t.as_i64()
        .is_some_and(|t| (chrono::Utc::now().timestamp() - t).abs() <= 5)
}

#[tokio::test]
async fn status_has_no_wardn_fields_without_wardn() {
    let (app, _dir, _org_dir) = test_router_with_org().await;
    let (status, json) = req(app, "GET", "/api/v1/status", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["org"]["configured"], true);
    for k in ["id", "name", "account", "role", "wardn"] {
        assert!(json["org"].get(k).is_none(), "{k} should be absent");
    }
}

#[tokio::test]
async fn status_reports_wardn_identity() {
    let fake = crate::wardn::fake::FakeWardn::start().await;
    let dir = tempfile::tempdir().unwrap();
    let wardn = wardn_for(&fake, &dir, Some(crate::wardn::fake::KEY));
    assert!(wardn.refresh().await);
    let (app, _dir, _org_dir) = test_router_with_org().await;
    let (status, json) = req(app.layer(Extension(wardn)), "GET", "/api/v1/status", None).await;
    assert_eq!(status, StatusCode::OK);
    let org = &json["org"];
    assert_eq!(org["configured"], true);
    assert_eq!(org["count"], 0);
    assert_eq!(org["id"], "org_1");
    assert_eq!(org["name"], "Northwind Labs");
    assert_eq!(org["account"], "a@n.dev");
    assert_eq!(org["role"], "writer");
    assert_eq!(org["wardn"]["connected"], true);
    assert_eq!(org["wardn"]["url"], fake.url.as_str());
    assert!(!json.to_string().contains(crate::wardn::fake::KEY));
}

#[tokio::test]
async fn status_reports_last_values_when_wardn_down() {
    let fake = crate::wardn::fake::FakeWardn::start().await;
    let dir = tempfile::tempdir().unwrap();
    let wardn = wardn_for(&fake, &dir, Some(crate::wardn::fake::KEY));
    assert!(wardn.refresh().await);
    fake.answer_me(503, "down");
    assert!(!wardn.refresh().await);
    let (app, _dir, _org_dir) = test_router_with_org().await;
    let (_, json) = req(app.layer(Extension(wardn)), "GET", "/api/v1/status", None).await;
    assert_eq!(json["org"]["name"], "Northwind Labs");
    assert_eq!(json["org"]["wardn"]["connected"], false);
}

#[tokio::test]
async fn status_without_org_store_ignores_wardn() {
    let fake = crate::wardn::fake::FakeWardn::start().await;
    let dir = tempfile::tempdir().unwrap();
    let wardn = wardn_for(&fake, &dir, Some(crate::wardn::fake::KEY));
    assert!(wardn.refresh().await);
    let (app, _dir) = test_router().await;
    let (_, json) = req(app.layer(Extension(wardn)), "GET", "/api/v1/status", None).await;
    assert_eq!(json["org"], json!({ "configured": false }));
}

#[tokio::test]
async fn org_members_404_without_wardn() {
    let (app, _dir) = test_router().await;
    let (status, json) = req(app, "GET", "/api/v1/org/members", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["error"], "org is not connected to Wardn");
}

#[tokio::test]
async fn org_members_lists_members() {
    let fake = crate::wardn::fake::FakeWardn::start().await;
    let dir = tempfile::tempdir().unwrap();
    let wardn = wardn_for(&fake, &dir, Some(crate::wardn::fake::KEY));
    let (app, _dir) = test_router().await;
    let (status, json) = req(
        app.layer(Extension(wardn)),
        "GET",
        "/api/v1/org/members",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let members = json["members"].as_array().unwrap();
    assert_eq!(members.len(), 3);
    let roles: Vec<_> = members.iter().map(|m| m["role"].clone()).collect();
    assert_eq!(roles, [json!("writer"), json!("admin"), json!("reader")]);
    assert_eq!(members[1]["email"], "mira@n.dev");
    assert_eq!(members[0]["joined_at"], 1797000000);
    assert!(recent(&json["as_of"]));
    assert!(!json.to_string().contains(crate::wardn::fake::KEY));
}

#[tokio::test]
async fn org_members_serves_cache_when_wardn_down() {
    let fake = crate::wardn::fake::FakeWardn::start().await;
    let dir = tempfile::tempdir().unwrap();
    let wardn = wardn_for(&fake, &dir, Some(crate::wardn::fake::KEY));
    assert!(wardn.refresh().await);
    let (_, as_of) = wardn.members().await.unwrap();
    fake.answer_me(503, "down");
    let (app, _dir) = test_router().await;
    let (status, json) = req(
        app.layer(Extension(wardn)),
        "GET",
        "/api/v1/org/members",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["members"].as_array().unwrap().len(), 3);
    assert_eq!(json["as_of"], as_of);
}

#[tokio::test]
async fn org_members_503_when_never_fetched() {
    let fake = crate::wardn::fake::FakeWardn::start().await;
    let dir = tempfile::tempdir().unwrap();
    let wardn = wardn_for(&fake, &dir, None);
    let (app, _dir) = test_router().await;
    let (status, json) = req(
        app.layer(Extension(wardn)),
        "GET",
        "/api/v1/org/members",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(json["error"], "Wardn has not answered yet");
}

#[tokio::test]
async fn spaced_project_tag_shows_in_the_tree() {
    let (app, _dir) = test_router().await;
    let body = memory_body("With space", "a", &["project: demo"]);
    let (status, _) = req(app.clone(), "POST", "/api/v1/memories", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED);
    let uri = "/api/v1/projects/demo/tree?layer=workspace";
    let (_, tree) = req(app, "GET", uri, None).await;
    assert_eq!(tree["nodes"].as_array().unwrap().len(), 1, "{tree}");
}

#[tokio::test]
async fn import_trims_tags_and_keeps_what_it_cannot_trim() {
    let (app, store, _dir) = test_router_with_store().await;
    let body = json!({ "memories": [
        { "id": "mem_root", "title": "a", "content": "b", "tags": ["role:root", "project: demo"] },
        { "id": "mem_two", "title": "a", "content": "b", "tags": [" project:a", "project:b"] },
    ] });
    let (status, _) = req(app, "POST", "/api/v1/import", Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    let root = store.find_root(Some("demo")).await.unwrap().unwrap();
    assert_eq!(root.id, "mem_root");
    let two = store.recall_by_id("mem_two").await.unwrap().unwrap();
    assert_eq!(two.tags, [" project:a", "project:b"]);
}

#[tokio::test]
async fn removing_a_spaced_tag_checks_the_root_first() {
    let (app, _dir) = test_router().await;
    let org = memory_body("Org root", "a", &["role:root"]);
    req(app.clone(), "POST", "/api/v1/memories", Some(org)).await;
    let root = memory_body("Root", "a", &["role:root", "project:demo"]);
    let (_, created) = req(app.clone(), "POST", "/api/v1/memories", Some(root)).await;
    let uri = format!(
        "/api/v1/memories/{}/tags/remove",
        created["id"].as_str().unwrap()
    );
    let body = json!({ "tags": ["project: demo"] });
    let (status, _) = req(app, "POST", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn rest_create_accepts_both_layer_names_and_returns_space() {
    let (app, _d) = test_router().await;
    for layer in ["space", "workspace"] {
        let body = json!({ "title": layer, "content": "c", "layer": layer });
        let (st, b) = req(app.clone(), "POST", "/api/v1/memories", Some(body)).await;
        assert_eq!(st, StatusCode::CREATED);
        let path = format!("/api/v1/memories/{}", b["id"].as_str().unwrap());
        let (_, got) = req(app.clone(), "GET", &path, None).await;
        assert_eq!(got["layer"], "space");
    }
}

#[tokio::test]
async fn import_accepts_workspace_layer() {
    let (app, _d) = test_router().await;
    let body = json!({ "memories": [
        { "id": "mem_a", "title": "a", "content": "c", "layer": "workspace" },
        { "id": "mem_b", "title": "b", "content": "c" },
        { "id": "mem_c", "title": "c", "content": "c", "layer": "space" },
    ] });
    let (st, _) = req(app.clone(), "POST", "/api/v1/import", Some(body)).await;
    assert_eq!(st, StatusCode::OK);
    for id in ["mem_a", "mem_b", "mem_c"] {
        let (_, got) = req(app.clone(), "GET", &format!("/api/v1/memories/{id}"), None).await;
        assert_eq!(got["layer"], "space");
        assert_eq!(got["tags"], json!([]));
    }
}

#[tokio::test]
async fn an_audit_started_with_space_sees_workspace_proposals() {
    let (store, dir) = test_store().await;
    let entry = crate::proposals::NewProposal {
        project: "mynd",
        layer: "workspace",
        kind: "duplicate",
        summary: "a and b say the same",
        reason: "same facts",
        ops: &[],
    };
    store
        .create_proposal(&entry, &Default::default())
        .await
        .unwrap();
    // Keeps the prompt it was given.
    let log = dir.path().join("args.log");
    std::fs::write(dir.path().join("args.log"), "").unwrap();
    let (events, _) = broadcast::channel(16);
    let mgr = test_audit_manager(Arc::clone(&store), dir.path(), events.clone());
    std::fs::write(
        dir.path().join("stub-agent.sh"),
        format!(
            "#!/bin/sh\necho \"$@\" >> {}\necho '{{\"type\":\"result\",\"session_id\":\"s\",\"result\":\"done\",\"is_error\":false}}'\n",
            log.display()
        ),
    )
    .unwrap();
    let app = router(
        store,
        None,
        SyncSettings::default(),
        None,
        "http://127.0.0.1:3457",
        events,
        mgr,
        test_update_state(),
        test_agent_settings(),
        true,
        false,
        None,
        Arc::new(crate::hive::pairing::PairingCodeStore::new()),
        None,
        crate::api::HiveSyncPort(0),
    );
    let body = json!({ "project": "mynd", "layer": "galactic" });
    let (st, _) = req(app.clone(), "POST", "/api/v1/audit-sessions", Some(body)).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);

    let body = json!({ "project": "mynd", "layer": "space" });
    let (st, _) = req(app.clone(), "POST", "/api/v1/audit-sessions", Some(body)).await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let mut prompt = String::new();
    for _ in 0..100 {
        prompt = std::fs::read_to_string(&log).unwrap();
        if !prompt.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(prompt.contains("a and b say the same"), "{prompt}");
    let (_, status) = req(app.clone(), "GET", "/api/v1/audit-sessions/current", None).await;
    assert_eq!(status["layer"], "space");
    let (_, list) = req(app, "GET", "/api/v1/audit-proposals", None).await;
    assert_eq!(list["proposals"][0]["layer"], "space");
}

async fn create_in(app: &Router, project: &str, space: Option<&str>) -> String {
    let mut body = json!({ "title": "t", "content": "c", "space": space });
    if !project.is_empty() {
        body["tags"] = json!([format!("project:{project}")]);
    }
    let (st, b) = req(app.clone(), "POST", "/api/v1/memories", Some(body)).await;
    assert_eq!(st, StatusCode::CREATED, "{b}");
    b["id"].as_str().unwrap().to_string()
}

async fn tags_via_rest(app: &Router, id: &str) -> Value {
    let (_, m) = req(app.clone(), "GET", &format!("/api/v1/memories/{id}"), None).await;
    m["tags"].clone()
}

/// Points the global config at `dir` and writes `text` there.
fn config_in(dir: &TempDir, text: &str) -> (crate::test_env_lock::EnvGuard, std::path::PathBuf) {
    let mut env = crate::test_env_lock::lock_env();
    env.set("XDG_CONFIG_HOME", dir.path());
    // The applied `[spaces]` lines go next to it.
    env.set("MYND_DB_PATH", dir.path().join("mynd.db"));
    let path = crate::config::global_config_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    (env, path)
}

// The project names below are used nowhere else: parallel tests share the environment.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn move_retags_and_writes_the_config_line() {
    let (app, dir) = test_router().await;
    let (_env, config) = config_in(&dir, "# mine\n[spaces]\nplanned = \"later\"\n");
    let ids = [
        create_in(&app, "mover", None).await,
        create_in(&app, "mover", None).await,
    ];
    let (_, b) = req(app.clone(), "GET", "/api/v1/spaces", None).await;
    let want = json!({ "spaces": [
        { "name": "default", "projects": ["mover"], "memory_count": 2, "connected": false },
        { "name": "later", "projects": ["planned"], "memory_count": 0, "connected": false },
    ] });
    assert_eq!(b, want);

    let body = json!({ "project": "Mover", "space": "My Space" });
    let (st, b) = req(app.clone(), "POST", "/api/v1/spaces/move", Some(body)).await;
    assert_eq!((st, b), (StatusCode::OK, json!({ "moved": 2 })));
    for id in &ids {
        let tags = tags_via_rest(&app, id).await;
        assert_eq!(tags, json!(["project:mover", "space:my-space"]));
    }
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains("mover = \"my-space\""), "{text}");
    assert!(text.contains("# mine"), "{text}");

    let body = json!({ "from": "my-space", "to": "ours" });
    let (st, b) = req(app.clone(), "POST", "/api/v1/spaces/rename", Some(body)).await;
    assert_eq!((st, b), (StatusCode::OK, json!({ "renamed": 2 })));
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains("mover = \"ours\""), "{text}");

    for (path, body) in [
        ("move", json!({ "project": "mover", "space": "all" })),
        ("move", json!({ "project": " ", "space": "x" })),
        ("rename", json!({ "from": "ours", "to": "" })),
    ] {
        let path = format!("/api/v1/spaces/{path}");
        let (st, _) = req(app.clone(), "POST", &path, Some(body)).await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn rename_onto_an_existing_space_is_409() {
    let (app, dir) = test_router().await;
    let text = "[spaces]\nplanned = \"later\"\n";
    let (_env, config) = config_in(&dir, text);
    let a = create_in(&app, "ren-a", Some("work")).await;
    let b = create_in(&app, "ren-b", Some("ours")).await;
    for to in ["work", "later"] {
        let body = json!({ "from": "ours", "to": to });
        let (st, _) = req(app.clone(), "POST", "/api/v1/spaces/rename", Some(body)).await;
        assert_eq!(st, StatusCode::CONFLICT, "{to}");
    }
    let tags = tags_via_rest(&app, &a).await;
    assert_eq!(tags, json!(["project:ren-a", "space:work"]));
    let tags = tags_via_rest(&app, &b).await;
    assert_eq!(tags, json!(["project:ren-b", "space:ours"]));
    assert_eq!(std::fs::read_to_string(&config).unwrap(), text);
}

#[tokio::test]
async fn create_without_project_uses_the_space_hint() {
    let (app, _d) = test_router().await;
    let id = create_in(&app, "", Some("Work")).await;
    assert_eq!(tags_via_rest(&app, &id).await, json!(["space:work"]));
    let id = create_in(&app, "", None).await;
    assert_eq!(tags_via_rest(&app, &id).await, json!([]));
    let body = json!({ "title": "t", "content": "c", "space": "all" });
    let (st, _) = req(app, "POST", "/api/v1/memories", Some(body)).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn locked_config_refuses_a_move_with_403() {
    let (app, dir) = test_router().await;
    let (_env, _) = config_in(&dir, "[dashboard]\nallow_config_edit = false\n");
    let id = create_in(&app, "locked", None).await;
    for (path, body) in [
        ("move", json!({ "project": "locked", "space": "x" })),
        ("rename", json!({ "from": "default", "to": "x" })),
    ] {
        let path = format!("/api/v1/spaces/{path}");
        let (st, _) = req(app.clone(), "POST", &path, Some(body)).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }
    assert_eq!(tags_via_rest(&app, &id).await, json!(["project:locked"]));
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn space_changes_reject_a_non_loopback_peer() {
    // They write config.toml, like /settings/config.
    let (app, dir) = test_router().await;
    let (_env, _) = config_in(&dir, "");
    for (path, body) in [
        ("move", json!({ "project": "far", "space": "x" })),
        ("rename", json!({ "from": "x", "to": "y" })),
    ] {
        let request = Request::builder()
            .method("POST")
            .uri(format!("/api/v1/spaces/{path}"))
            .header("content-type", "application/json")
            .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((
                [192, 168, 1, 50],
                54321,
            ))))
            .body(Body::from(body.to_string()))
            .unwrap();
        let resp = app.clone().oneshot(request).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "{path}");
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_config_save_during_a_space_change_is_kept() {
    for (path, body) in [
        ("move", json!({ "project": "during", "space": "b" })),
        ("rename", json!({ "from": "a", "to": "b" })),
    ] {
        let (app, store, dir) = test_router_with_store().await;
        let (_env, config) = config_in(&dir, "[spaces]\nduring = \"a\"\n");
        let writing = store.write().await;
        let uri = format!("/api/v1/spaces/{path}");
        let change = tokio::spawn(async move { req(app, "POST", &uri, Some(body)).await });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let text = std::fs::read_to_string(&config).unwrap();
        std::fs::write(&config, text + "other = \"c\"\n").unwrap();
        drop(writing);
        assert_eq!(change.await.unwrap().0, StatusCode::OK, "{path}");
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("during = \"b\""), "{path}: {text}");
        assert!(text.contains("other = \"c\""), "{path}: {text}");
    }
}

#[cfg(unix)]
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_config_that_cannot_be_written_moves_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let (app, dir) = test_router().await;
    let (_env, config) = config_in(&dir, "[spaces]\nstuck = \"old\"\n");
    let id = create_in(&app, "stuck", None).await;
    let folder = config.parent().unwrap();
    let mode = |m| std::fs::set_permissions(folder, std::fs::Permissions::from_mode(m)).unwrap();
    for (path, body) in [
        ("move", json!({ "project": "stuck", "space": "new" })),
        ("rename", json!({ "from": "old", "to": "new" })),
    ] {
        mode(0o500);
        let uri = format!("/api/v1/spaces/{path}");
        let (st, _) = req(app.clone(), "POST", &uri, Some(body)).await;
        mode(0o700);
        assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
        let tags = tags_via_rest(&app, &id).await;
        assert_eq!(tags, json!(["project:stuck", "space:old"]), "{path}");
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_failed_space_change_puts_the_config_back() {
    for (path, body) in [
        ("move", json!({ "project": "broken", "space": "new" })),
        ("rename", json!({ "from": "old", "to": "new" })),
    ] {
        let (app, store, dir) = test_router_with_store().await;
        let text = "[spaces]\nbroken = \"old\"\n";
        let (_env, config) = config_in(&dir, text);
        create_in(&app, "broken", None).await;
        store
            .conn
            .execute("DROP TABLE sync_journal", ())
            .await
            .unwrap();
        let uri = format!("/api/v1/spaces/{path}");
        let (st, _) = req(app, "POST", &uri, Some(body)).await;
        assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
        assert_eq!(std::fs::read_to_string(&config).unwrap(), text, "{path}");
    }
}

// Else the next start would take the dashboard's own line for a hand edit.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_dashboard_move_counts_as_applied() {
    let (app, store, dir) = test_router_with_store().await;
    let (_env, config) = config_in(&dir, "");
    create_in(&app, "moved", None).await;
    for (path, body) in [
        ("move", json!({ "project": "moved", "space": "a" })),
        ("rename", json!({ "from": "a", "to": "b" })),
    ] {
        let uri = format!("/api/v1/spaces/{path}");
        let (st, _) = req(app.clone(), "POST", &uri, Some(body)).await;
        assert_eq!(st, StatusCode::OK, "{path}");
    }
    store.retag_project_space("moved", "c").await.unwrap();
    crate::space::reconcile(&store, &config, &crate::db::spaces_applied_path())
        .await
        .unwrap();
    let space = store.project_space("moved", None).await.unwrap();
    assert_eq!(space.as_deref(), Some("c"));
}

// A line edited by hand since the start has moved nothing yet.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_rename_keeps_a_hand_edited_line_to_apply() {
    let (app, store, dir) = test_router_with_store().await;
    let (_env, config) = config_in(&dir, "");
    create_in(&app, "in-a", Some("a")).await;
    create_in(&app, "by-hand", None).await;
    std::fs::write(&config, "[spaces]\nby-hand = \"a\"\n").unwrap();
    let body = json!({ "from": "a", "to": "b" });
    let (st, _) = req(app, "POST", "/api/v1/spaces/rename", Some(body)).await;
    assert_eq!(st, StatusCode::OK);
    crate::space::reconcile(&store, &config, &crate::db::spaces_applied_path())
        .await
        .unwrap();
    let space = store.project_space("by-hand", None).await.unwrap();
    assert_eq!(space.as_deref(), Some("b"));
}

// The renamed line is as old as before: the other device's move is still newer.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_rename_keeps_a_synced_move() {
    let (app, store, dir) = test_router_with_store().await;
    let (_env, config) = config_in(&dir, "");
    create_in(&app, "in-a", Some("a")).await;
    create_in(&app, "synced", None).await;
    let body = json!({ "project": "synced", "space": "a" });
    let (st, _) = req(app.clone(), "POST", "/api/v1/spaces/move", Some(body)).await;
    assert_eq!(st, StatusCode::OK);
    // The other device's move arrives through sync.
    store.retag_project_space("synced", "work").await.unwrap();
    let body = json!({ "from": "a", "to": "b" });
    let (st, _) = req(app, "POST", "/api/v1/spaces/rename", Some(body)).await;
    assert_eq!(st, StatusCode::OK);
    crate::space::reconcile(&store, &config, &crate::db::spaces_applied_path())
        .await
        .unwrap();
    let space = store.project_space("synced", None).await.unwrap();
    assert_eq!(space.as_deref(), Some("work"));
}

// Else the config would name the new space and the tags the old one.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_space_change_finishes_when_the_client_goes_away() {
    for (path, body) in [
        ("move", json!({ "project": "left", "space": "new" })),
        ("rename", json!({ "from": "old", "to": "new" })),
    ] {
        let (app, store, dir) = test_router_with_store().await;
        let (_env, _) = config_in(&dir, "[spaces]\nleft = \"old\"\n");
        create_in(&app, "left", Some("old")).await;
        let writing = store.write().await;
        let uri = format!("/api/v1/spaces/{path}");
        let change = tokio::spawn(async move { req(app, "POST", &uri, Some(body)).await });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        change.abort();
        assert!(change.await.unwrap_err().is_cancelled(), "{path}");
        drop(writing);
        // Written last; until then the change still reads the environment.
        let applied = crate::db::spaces_applied_path();
        for _ in 0..50 {
            if applied.exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let space = store.project_space("left", None).await.unwrap();
        assert_eq!(space.as_deref(), Some("new"), "{path}");
    }
}
