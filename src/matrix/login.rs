use crate::config::write_matrix_login;
use crate::matrix::keyring_store::SessionStore;
use anyhow::{Context, Result};
use std::path::Path;

/// Persists a matrix-sdk session (already-obtained, JSON-serialized) and the
/// homeserver/user_id pair. Split out from the actual `matrix_sdk::Client`
/// login call so this — the part with real logic worth testing — doesn't
/// need a live or mocked homeserver to test.
pub fn persist_login(
    homeserver_url: &str,
    user_id: &str,
    session_json: &str,
    store: &dyn SessionStore,
    global_config_path: &Path,
) -> Result<()> {
    store.save(user_id, session_json)?;
    write_matrix_login(global_config_path, homeserver_url, user_id)?;
    Ok(())
}

/// Puts the crypto store of a completed login in place of the previous one.
/// Every login gets a new device ID, and matrix-sdk rejects a store that
/// belongs to another device, so the old store cannot be reused.
pub fn replace_store(fresh: &Path, store: &Path) -> Result<()> {
    remove_store(store)?;
    std::fs::rename(fresh, store)
        .with_context(|| format!("moving {} to {}", fresh.display(), store.display()))
}

/// Deletes a store directory; one that does not exist is fine.
pub fn remove_store(store: &Path) -> Result<()> {
    match std::fs::remove_dir_all(store) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("removing {}", store.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::keyring_store::FakeSessionStore;

    #[test]
    fn persists_session_and_writes_config() {
        let tmp = tempfile::tempdir().unwrap();
        let config_path = tmp.path().join("config.toml");
        let store = FakeSessionStore::new();
        persist_login(
            "https://matrix.org",
            "@bot:matrix.org",
            "{\"access_token\":\"abc\"}",
            &store,
            &config_path,
        )
        .unwrap();
        assert_eq!(
            store.load("@bot:matrix.org").unwrap(),
            Some("{\"access_token\":\"abc\"}".to_string())
        );
        let settings = crate::config::load_matrix_settings(&config_path)
            .unwrap()
            .unwrap();
        assert_eq!(settings.homeserver_url, "https://matrix.org");
        assert_eq!(settings.user_id, "@bot:matrix.org");
    }

    #[test]
    fn replace_store_drops_the_old_store_and_works_without_one() {
        let tmp = tempfile::tempdir().unwrap();
        let fresh = tmp.path().join("matrix-store.new");
        let store = tmp.path().join("matrix-store");
        for content in ["first", "second"] {
            std::fs::create_dir_all(&fresh).unwrap();
            std::fs::write(fresh.join(content), "").unwrap();
            replace_store(&fresh, &store).unwrap();
            assert!(store.join(content).exists());
            assert!(!fresh.exists());
        }
        assert!(!store.join("first").exists());
    }
}
