//! libsql embedded replicas against a real sqld: can a replica take a new auth
//! token without reopening `org.db` (oxHive/mynd#226), and does one open and
//! migrate through `open_database` (oxHive/mynd#236), also when several devices do
//! it at once? Runs sqld in podman:
//! `cargo test --test libsql_token_swap -- --ignored`
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use std::future::Future;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const IMAGE: &str = "ghcr.io/tursodatabase/libsql-server:latest";

/// An sqld container that checks Ed25519 JWTs; removed on drop.
struct Sqld {
    id: String,
    url: String,
}

impl Sqld {
    async fn start(jwt_key_b64: &str) -> Sqld {
        // shortcut: podman only, add docker when someone without podman runs this
        let key_env = format!("SQLD_AUTH_JWT_KEY={jwt_key_b64}");
        let id = podman(&[
            "run",
            "-d",
            "--rm",
            "-p",
            "127.0.0.1::8080",
            "-e",
            "SQLD_HTTP_LISTEN_ADDR=0.0.0.0:8080",
            "-e",
            &key_env,
            IMAGE,
        ]);
        let mut sqld = Sqld {
            id: id.trim().to_string(),
            url: String::new(),
        };
        let addr = podman(&["port", &sqld.id, "8080/tcp"]);
        sqld.url = format!("http://{}", addr.lines().next().unwrap_or_default().trim());
        // Any HTTP answer means sqld is listening; the port forward alone accepts earlier.
        for _ in 0..150 {
            if reqwest::get(format!("{}/health", sqld.url)).await.is_ok() {
                return sqld;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let logs = Command::new("podman")
            .args(["logs", &sqld.id])
            .output()
            .unwrap();
        panic!(
            "sqld did not answer on {} within 30 s:\n{}{}",
            sqld.url,
            String::from_utf8_lossy(&logs.stdout),
            String::from_utf8_lossy(&logs.stderr)
        );
    }
}

impl Drop for Sqld {
    fn drop(&mut self) {
        let _ = Command::new("podman").args(["rm", "-f", &self.id]).output();
    }
}

fn podman(args: &[&str]) -> String {
    let out = Command::new("podman")
        .args(args)
        .output()
        .expect("podman is not installed");
    assert!(
        out.status.success(),
        "podman {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn key() -> SigningKey {
    SigningKey::from_bytes(&[7u8; 32])
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// A token shaped like Wardn's (oxHive/wardn#29): `{"a": "ro" | "rw", "exp": ...}`.
fn jwt(key: &SigningKey, access: &str, exp: i64) -> String {
    let claims = serde_json::json!({ "a": access, "exp": exp }).to_string();
    let input = format!(
        "{}.{}",
        b64(br#"{"alg":"EdDSA","typ":"JWT"}"#),
        b64(claims.as_bytes())
    );
    let signature = b64(&key.sign(input.as_bytes()).to_bytes());
    format!("{input}.{signature}")
}

fn token(s: String) -> Arc<RwLock<String>> {
    Arc::new(RwLock::new(s))
}

/// Opens a replica the way `src/db.rs` does, plus a callback that sends
/// whatever `token` holds at the time of each request.
async fn replica(path: &Path, url: &str, token: &Arc<RwLock<String>>) -> libsql::Database {
    let initial = token.read().unwrap().clone();
    let t = token.clone();
    libsql::Builder::new_remote_replica(path, url.to_string(), initial)
        // The default (Auto) probes GET /info in build() with the builder's token,
        // bypassing the callback, and switches to a path without it on a 2xx
        // (libsql builder.rs:389-450). V1 keeps build() offline.
        .sync_protocol(libsql::SyncProtocol::V1)
        // Overwrites the interceptor's x-authorization (libsql client.rs:197) on every request.
        .http_request_callback(move |req| {
            let bearer = format!("Bearer {}", t.read().unwrap());
            req.headers_mut()
                .insert("x-authorization", bearer.parse().unwrap());
        })
        .build()
        .await
        .unwrap()
}

async fn within<T>(f: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(15), f)
        .await
        .expect("hung for 15 s: libsql retries instead of failing")
}

async fn count(conn: &libsql::Connection, sql: &str) -> i64 {
    let mut rows = conn.query(sql, ()).await.unwrap();
    rows.next().await.unwrap().unwrap().get(0).unwrap()
}

#[tokio::test]
#[ignore = "needs podman and the ghcr.io/tursodatabase/libsql-server image"]
async fn sqld_rejects_expired_jwt() {
    let key = key();
    let sqld = Sqld::start(&b64(key.verifying_key().as_bytes())).await;
    let dir = tempfile::tempdir().unwrap();

    let ok = replica(
        &dir.path().join("ok.db"),
        &sqld.url,
        &token(jwt(&key, "rw", now() + 3600)),
    )
    .await;
    within(ok.sync()).await.expect("a valid token syncs");

    let stale = replica(
        &dir.path().join("stale.db"),
        &sqld.url,
        &token(jwt(&key, "rw", now() - 3600)),
    )
    .await;
    // sync() reports any client error, sqld down included, as a handshake timeout
    // (libsql-0.10.0 src/replication/mod.rs:193): only a forwarded write names the refusal.
    within(stale.sync())
        .await
        .expect_err("an expired token does not sync");
    let err = within(
        stale
            .connect()
            .unwrap()
            .execute("CREATE TABLE t (v TEXT)", ()),
    )
    .await
    .expect_err("sqld must refuse an expired token, or the swap test proves nothing");
    assert!(err.to_string().contains("JWT has expired"), "{err:#}");
}

#[tokio::test]
#[ignore = "needs podman and the ghcr.io/tursodatabase/libsql-server image"]
async fn live_replica_takes_a_new_token_without_reopening() {
    let key = key();
    let sqld = Sqld::start(&b64(key.verifying_key().as_bytes())).await;
    let dir = tempfile::tempdir().unwrap();
    let expired = jwt(&key, "rw", now() - 3600);

    // Built with the expired token: only the callback can make it work.
    let tok = token(expired.clone());
    let db = replica(&dir.path().join("org.db"), &sqld.url, &tok).await;
    let conn = db.connect().unwrap();
    assert!(within(db.sync()).await.is_err(), "expired token refused");

    *tok.write().unwrap() = jwt(&key, "rw", now() + 3600);
    within(db.sync()).await.expect("sync works after the swap");
    within(conn.execute("CREATE TABLE t (v TEXT)", ()))
        .await
        .expect("forwarded write works after the swap");
    within(conn.execute("INSERT INTO t VALUES ('a')", ()))
        .await
        .unwrap();

    *tok.write().unwrap() = expired.clone();
    assert!(
        within(db.sync()).await.is_err(),
        "sqld checks the token on every sync, not once per session"
    );
    let err = within(conn.execute("INSERT INTO t VALUES ('b')", ()))
        .await
        .expect_err("and on every forwarded write");
    assert!(err.to_string().contains("JWT has expired"), "{err:#}");

    *tok.write().unwrap() = jwt(&key, "rw", now() + 3600);
    within(conn.execute("INSERT INTO t VALUES ('c')", ()))
        .await
        .expect("same Connection recovers");
    within(db.sync()).await.expect("same Database recovers");
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM t").await, 2);

    // wardn#29's premise for #228: an "ro" token syncs but cannot write.
    *tok.write().unwrap() = jwt(&key, "ro", now() + 3600);
    within(db.sync()).await.expect("ro token syncs");
    let err = within(conn.execute("INSERT INTO t VALUES ('d')", ()))
        .await
        .expect_err("ro token cannot write");
    assert!(err.to_string().contains("PermissionDenied"), "{err:#}");
}

#[tokio::test]
#[ignore = "needs podman and the ghcr.io/tursodatabase/libsql-server image"]
async fn reopened_replica_with_expired_token() {
    let key = key();
    let sqld = Sqld::start(&b64(key.verifying_key().as_bytes())).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("org.db");
    {
        let tok = token(jwt(&key, "rw", now() + 3600));
        let db = replica(&path, &sqld.url, &tok).await;
        let conn = db.connect().unwrap();
        within(oxmynd::db::run_migrations(&conn)).await.unwrap();
        within(conn.execute("CREATE TABLE t (v TEXT)", ()))
            .await
            .unwrap();
        within(conn.execute("INSERT INTO t VALUES ('a')", ()))
            .await
            .unwrap();
        within(db.sync()).await.unwrap();
    } // shutdown

    // Restart offline, sqld unreachable too: nothing listens on port 1.
    {
        let tok = token(jwt(&key, "rw", now() - 3600));
        let db = replica(&path, "http://127.0.0.1:1", &tok).await;
        assert_eq!(
            count(&db.connect().unwrap(), "SELECT COUNT(*) FROM t").await,
            1,
            "org.db opens and reads with sqld down"
        );
    }

    // Restart while Wardn is unreachable: only an expired token is left.
    let tok = token(jwt(&key, "rw", now() - 3600));
    let db = replica(&path, &sqld.url, &tok).await;
    let conn = db.connect().unwrap();
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM t").await,
        1,
        "last synced rows stay readable"
    );
    // run_migrations' first statement is a forwarded write, so a stale token fails it (#226 skips migrations while stale).
    let err = within(oxmynd::db::run_migrations(&conn))
        .await
        .expect_err("migrations need a valid token at startup");
    assert!(err.to_string().contains("JWT has expired"), "{err:#}");

    *tok.write().unwrap() = jwt(&key, "rw", now() + 3600);
    within(db.sync())
        .await
        .expect("a reopened replica recovers once a fresh token arrives");
}

#[tokio::test]
#[ignore = "needs podman and the ghcr.io/tursodatabase/libsql-server image"]
async fn open_database_and_run_migrations_on_a_replica() {
    let key = key();
    let sqld = Sqld::start(&b64(key.verifying_key().as_bytes())).await;
    let dir = tempfile::tempdir().unwrap();
    let sync = oxmynd::config::SyncSettings {
        enabled: true,
        remote_url: sqld.url.clone(),
        api_key: jwt(&key, "rw", now() + 3600),
        ..Default::default()
    };
    let path = dir.path().join("memories.db");
    let db = within(oxmynd::db::open_database(&sync, path.to_str().unwrap()))
        .await
        .unwrap();
    let conn = db.connect().unwrap();
    within(oxmynd::db::run_migrations(&conn)).await.unwrap();
    within(oxmynd::db::run_migrations(&conn))
        .await
        .expect("idempotent on a replica too");

    // sqld cascades on forwarded writes, as local files do with foreign_keys=ON.
    within(conn.execute_batch(
        "INSERT INTO memories (id, title, content, created_at, updated_at) VALUES ('mem_a', 't', 'c', 0, 0); \
         INSERT INTO memory_tags (memory_id, tag) VALUES ('mem_a', 'topic:x'); \
         DELETE FROM memories WHERE id = 'mem_a';",
    ))
    .await
    .unwrap();
    within(db.sync()).await.unwrap();
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM memory_tags").await, 0);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs podman and the ghcr.io/tursodatabase/libsql-server image"]
async fn devices_opening_a_new_org_database_at_once_all_migrate_it() {
    let key = key();
    for round in 0..5 {
        let sqld = Sqld::start(&b64(key.verifying_key().as_bytes())).await;
        let start = Arc::new(tokio::sync::Barrier::new(4));
        let mut devices = Vec::new();
        for _ in 0..4 {
            let sync = oxmynd::config::SyncSettings {
                enabled: true,
                remote_url: sqld.url.clone(),
                api_key: jwt(&key, "rw", now() + 3600),
                ..Default::default()
            };
            let start = start.clone();
            devices.push(tokio::spawn(async move {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("org.db");
                let db = oxmynd::db::open_database(&sync, path.to_str().unwrap()).await?;
                let conn = db.connect()?;
                start.wait().await;
                oxmynd::db::run_migrations(&conn).await?;
                let twice = "SELECT COUNT(*) - COUNT(DISTINCT name) FROM _migrations";
                assert_eq!(count(&conn, twice).await, 0);
                // The column the slower device used to trip over.
                count(&conn, "SELECT COUNT(hive_content_hash) FROM memories").await;
                anyhow::Ok(())
            }));
        }
        for (i, device) in devices.into_iter().enumerate() {
            within(device)
                .await
                .unwrap()
                .unwrap_or_else(|e| panic!("round {round}, device {i}: {e:#}"));
        }
    }
}
