//! Can libsql's embedded replica take a new auth token without reopening
//! `org.db`? (oxHive/mynd#226). Runs against a real sqld in podman:
//! `cargo test --test libsql_token_swap -- --ignored --nocapture`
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
        let logs = Command::new("podman").args(["logs", &sqld.id]).output().unwrap();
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
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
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

/// Opens a replica the way `src/db.rs` does.
async fn replica(path: &Path, url: &str, token: &Arc<RwLock<String>>) -> libsql::Database {
    let initial = token.read().unwrap().clone();
    libsql::Builder::new_remote_replica(path, url.to_string(), initial)
        .build()
        .await
        .unwrap()
}

async fn within<T>(f: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(15), f)
        .await
        .expect("hung for 15 s: libsql retries instead of failing")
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
    let err = within(stale.sync())
        .await
        .expect_err("sqld must refuse an expired token, or the swap test proves nothing");
    eprintln!("expired token: {err:#}");
}
