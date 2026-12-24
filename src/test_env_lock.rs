//! Serializes tests across the crate that read or mutate process-global env
//! vars (`HOME`, `PATH`, `NO_COLOR`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`,
//! `MYND_DB_PATH`, `HIVEMIND_DB_PATH`, `HIVEMIND_ORG_DB_PATH`,
//! `MYND_UPDATE_CHECK_URL`, `MYND_INSTALL_SCRIPT_URL` and the sync API keys).
//! `cargo test` runs tests in parallel by default, and these vars are process
//! state, not per-thread — without a shared lock, a mutation in cli.rs's
//! tests can race a read in db.rs's or config.rs's, flipping results
//! nondeterministically. Every test that touches one of these vars must hold
//! this lock for the duration of the mutation and the assertion, and change
//! them only through the guard, which restores them on drop, panic included.
use std::{
    ffi::{OsStr, OsString},
    sync::{Mutex, MutexGuard},
};

static ENV_MUTEX: Mutex<()> = Mutex::new(());

/// Holds the env lock and undoes every change made through it on drop.
pub(crate) struct EnvGuard {
    saved: Vec<(&'static str, Option<OsString>)>,
    _lock: MutexGuard<'static, ()>,
}

/// Takes the env lock, recovering it if a previous test panicked while
/// holding it, so one failing env test never fails the others.
pub(crate) fn lock_env() -> EnvGuard {
    EnvGuard {
        saved: Vec::new(),
        _lock: ENV_MUTEX.lock().unwrap_or_else(|e| e.into_inner()),
    }
}

impl EnvGuard {
    pub(crate) fn set(&mut self, name: &'static str, value: impl AsRef<OsStr>) {
        self.saved.push((name, std::env::var_os(name)));
        // SAFETY: test-only env mutation; serialised by ENV_MUTEX.
        unsafe { std::env::set_var(name, value) };
    }

    pub(crate) fn remove(&mut self, name: &'static str) {
        self.saved.push((name, std::env::var_os(name)));
        // SAFETY: as above.
        unsafe { std::env::remove_var(name) };
    }
}

impl Drop for EnvGuard {
    // Runs before the fields drop, so the lock is still held here.
    fn drop(&mut self) {
        // Newest first, so a var changed twice ends at its original value.
        for (name, value) in self.saved.drain(..).rev() {
            // SAFETY: as above.
            match value {
                Some(v) => unsafe { std::env::set_var(name, v) },
                None => unsafe { std::env::remove_var(name) },
            }
        }
    }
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

    #[test]
    fn guard_restores_previous_values_on_drop() {
        // SAFETY: only this test uses these names.
        unsafe { std::env::set_var("MYND_TEST_DROP_SET", "before") };
        let mut env = lock_env();
        env.set("MYND_TEST_DROP_SET", "first");
        env.set("MYND_TEST_DROP_SET", "second");
        env.remove("MYND_TEST_DROP_SET");
        assert_eq!(std::env::var_os("MYND_TEST_DROP_SET"), None);
        env.set("MYND_TEST_DROP_UNSET", "temp");
        assert_eq!(std::env::var("MYND_TEST_DROP_UNSET").unwrap(), "temp");
        drop(env);
        assert_eq!(std::env::var("MYND_TEST_DROP_SET").unwrap(), "before");
        assert_eq!(std::env::var_os("MYND_TEST_DROP_UNSET"), None);
    }

    #[test]
    fn guard_restores_previous_values_on_panic() {
        // SAFETY: only this test uses these names.
        unsafe { std::env::set_var("MYND_TEST_PANIC_SET", "before") };
        let result = std::thread::spawn(|| {
            let mut env = lock_env();
            env.set("MYND_TEST_PANIC_SET", "first");
            env.set("MYND_TEST_PANIC_SET", "second");
            env.set("MYND_TEST_PANIC_UNSET", "temp");
            panic!("leave the variables changed");
        })
        .join();
        assert!(result.is_err());
        assert_eq!(std::env::var("MYND_TEST_PANIC_SET").unwrap(), "before");
        assert_eq!(std::env::var_os("MYND_TEST_PANIC_UNSET"), None);
    }
}
