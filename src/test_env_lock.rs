//! Serializes tests across the crate that read or mutate process-global env
//! vars (`HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `MYND_DB_PATH` /
//! `HIVEMIND_DB_PATH`, `MYND_UPDATE_CHECK_URL`, `MYND_INSTALL_SCRIPT_URL`).
//! `cargo test` runs tests in parallel by default, and these vars are process
//! state, not per-thread — without a shared lock, a mutation in cli.rs's
//! tests can race a read in db.rs's or config.rs's, flipping results
//! nondeterministically. Every test that touches one of these vars must hold
//! this lock for the duration of the mutation and the assertion.
use std::sync::Mutex;

static ENV_MUTEX: Mutex<()> = Mutex::new(());

/// Takes the env lock, recovering it if a previous test panicked while
/// holding it, so one failing env test never fails the others.
pub(crate) fn lock_env() -> std::sync::MutexGuard<'static, ()> {
    ENV_MUTEX.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_env_recovers_a_poisoned_lock() {
        let _ = std::thread::spawn(|| {
            let _g = lock_env();
            panic!("poison the env lock");
        })
        .join();
        assert!(ENV_MUTEX.is_poisoned());
        drop(lock_env());
    }
}
