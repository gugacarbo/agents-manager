//! Overlapping refreshes, sign-ins and registrations of the same account.

use std::sync::{Mutex, mpsc};

use super::super::add::add_with;
use super::super::env::MetaEnv;
use super::super::refresh::refresh_with;
use super::super::*;
use super::flows::{FakeApi, Gate, MemorySecrets, env, sign_in};
use crate::secret_store::SecretIo;

/// Blocks the first `store` of one key, like a keyring waiting to be unlocked.
struct GatedStore<'a> {
    secrets: &'a MemorySecrets,
    key: String,
    gate: Mutex<Option<Gate>>,
}

impl SecretIo for GatedStore<'_> {
    fn lookup_optional(&self, key: &str) -> Result<Option<String>, String> {
        self.secrets.lookup_optional(key)
    }
    fn store(&self, key: &str, label: &str, secret: &str) -> Result<(), String> {
        if key == self.key {
            let gate = self.gate.lock().unwrap().take();
            if let Some((entered, release)) = gate {
                entered.send(()).unwrap();
                let _ = release.recv_timeout(Duration::from_secs(10));
            }
        }
        self.secrets.store(key, label, secret)
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        self.secrets.remove(key)
    }
}

fn expire(env: &MetaEnv<'_>) {
    env.update(|registry| {
        registry.accounts[0].oauth_expires_at = Some("2000-01-01T00:00:00+00:00".into());
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_second_refresh_waits_for_the_renewal_in_progress() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let env = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    let account = sign_in(&env, &state);
    expire(&env);
    let (entered_tx, entered) = mpsc::channel();
    let (release, release_rx) = mpsc::channel();
    *api.renew_gate.lock().unwrap() = Some((entered_tx, release_rx));
    std::thread::scope(|scope| {
        let first = scope.spawn(|| refresh_with(&env, &state, &account.id, true));
        entered.recv_timeout(Duration::from_secs(10)).unwrap();
        let (done_tx, done) = mpsc::channel();
        let (env, state, id) = (&env, &state, &account.id);
        scope.spawn(move || {
            let _ = done_tx.send(refresh_with(env, state, id, true).map(|_| ()));
        });
        let overtook = done.recv_timeout(Duration::from_millis(500)).is_ok();
        release.send(()).unwrap();
        first.join().unwrap().unwrap();
        assert!(!overtook, "a second refresh ran during a renewal");
    });
}

#[test]
fn a_keyring_write_of_a_renewal_does_not_block_other_registry_changes() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let setup = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    let account = sign_in(&setup, &state);
    expire(&setup);
    let (entered_tx, entered) = mpsc::channel();
    let (release, release_rx) = mpsc::channel();
    let gated = GatedStore {
        secrets: &secrets,
        key: account.id.clone(),
        gate: Mutex::new(Some((entered_tx, release_rx))),
    };
    let env_gated = MetaEnv {
        dir: dir.path().to_path_buf(),
        api: &api,
        secrets: &gated,
    };
    std::thread::scope(|scope| {
        let renewing = scope.spawn(|| refresh_with(&env_gated, &state, &account.id, true));
        entered.recv_timeout(Duration::from_secs(10)).unwrap();
        let (added_tx, added) = mpsc::channel();
        let (path, api, secrets) = (dir.path(), &api, &secrets);
        scope.spawn(move || {
            let _ = added_tx.send(add_with(
                &env(path, api, secrets),
                None,
                MetaCredentialInput::Pasted {
                    credential: "other-key".into(),
                },
            ));
        });
        let added = added.recv_timeout(Duration::from_secs(5));
        release.send(()).unwrap();
        renewing.join().unwrap().unwrap();
        added.expect("adding waited for the keyring").unwrap();
    });
}

fn sign_in_without_refresh_token(env: &MetaEnv<'_>, state: &MetaAccountsState) {
    let attempt = uuid::Uuid::new_v4().to_string();
    state.inner.lock().unwrap().attempts.insert(
        attempt.clone(),
        DeviceAttempt {
            device_code: "device".into(),
            interval_secs: 5,
            deadline: Instant::now() + Duration::from_secs(60),
            next_poll: Instant::now(),
        },
    );
    state
        .commit_login(env, &attempt, "access-2".into(), None, None)
        .unwrap();
}

#[test]
fn signing_in_again_without_a_refresh_token_drops_the_old_one() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let env = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    let account = sign_in(&env, &state);

    sign_in_without_refresh_token(&env, &state);

    let stored = secrets.0.lock().unwrap();
    assert_eq!(stored[&account.id], "access-2");
    assert!(!stored.contains_key(&refresh_secret_key(&account.id)));
}

/// Refuses one `store` of one key.
struct RefusesOnce<'a> {
    secrets: &'a MemorySecrets,
    key: String,
    armed: Mutex<bool>,
}

impl SecretIo for RefusesOnce<'_> {
    fn lookup_optional(&self, key: &str) -> Result<Option<String>, String> {
        self.secrets.lookup_optional(key)
    }
    fn store(&self, key: &str, label: &str, secret: &str) -> Result<(), String> {
        if key == self.key && std::mem::take(&mut *self.armed.lock().unwrap()) {
            return Err("System keyring is locked.".into());
        }
        self.secrets.store(key, label, secret)
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        self.secrets.remove(key)
    }
}

#[test]
fn a_failed_sign_in_again_keeps_the_previous_credentials() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let setup = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    let account = sign_in(&setup, &state);
    // The new refresh token is written before the access token is refused.
    let refusing = RefusesOnce {
        secrets: &secrets,
        key: account.id.clone(),
        armed: Mutex::new(true),
    };
    let env = MetaEnv {
        dir: dir.path().to_path_buf(),
        api: &api,
        secrets: &refusing,
    };
    let attempt = "again".to_owned();
    state.inner.lock().unwrap().attempts.insert(
        attempt.clone(),
        DeviceAttempt {
            device_code: "device".into(),
            interval_secs: 5,
            deadline: Instant::now() + Duration::from_secs(60),
            next_poll: Instant::now(),
        },
    );

    let result = state.commit_login(
        &env,
        &attempt,
        "access-2".into(),
        Some("refresh-2".into()),
        None,
    );

    assert!(result.is_err());
    let stored = secrets.0.lock().unwrap();
    assert_eq!(stored[&account.id], "access");
    assert_eq!(stored[&refresh_secret_key(&account.id)], "refresh");
    assert_eq!(state.sign_in_generation(&account.id), 0);
}

/// Makes the registry impossible to save once the keyring has been written.
struct BreaksRegistry<'a> {
    secrets: &'a MemorySecrets,
    registry: std::path::PathBuf,
}

impl SecretIo for BreaksRegistry<'_> {
    fn lookup_optional(&self, key: &str) -> Result<Option<String>, String> {
        self.secrets.lookup_optional(key)
    }
    fn store(&self, key: &str, label: &str, secret: &str) -> Result<(), String> {
        if self.registry.is_file() {
            std::fs::remove_file(&self.registry).unwrap();
            std::fs::create_dir(&self.registry).unwrap();
        }
        self.secrets.store(key, label, secret)
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        self.secrets.remove(key)
    }
}

#[test]
fn a_sign_in_that_cannot_be_saved_leaves_no_cached_session() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let setup = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    let account = sign_in(&setup, &state);
    session_cache().lock().unwrap().remove(&account.id);
    let breaking = BreaksRegistry {
        secrets: &secrets,
        registry: dir.path().join("accounts.json"),
    };
    assert!(breaking.registry.is_file());
    let env = MetaEnv {
        dir: dir.path().to_path_buf(),
        api: &api,
        secrets: &breaking,
    };
    let attempt = "unsaved".to_owned();
    state.inner.lock().unwrap().attempts.insert(
        attempt.clone(),
        DeviceAttempt {
            device_code: "device".into(),
            interval_secs: 5,
            deadline: Instant::now() + Duration::from_secs(60),
            next_poll: Instant::now(),
        },
    );

    let result = state.commit_login(
        &env,
        &attempt,
        "access-2".into(),
        Some("refresh-2".into()),
        None,
    );

    assert!(result.is_err());
    assert!(!session_cache().lock().unwrap().contains_key(&account.id));
    let stored = secrets.0.lock().unwrap();
    assert_eq!(stored[&account.id], "access");
    assert_eq!(stored[&refresh_secret_key(&account.id)], "refresh");
}

/// Blocks the first `store` of any key.
struct GatedFirstStore<'a> {
    secrets: &'a MemorySecrets,
    gate: Mutex<Option<Gate>>,
}

impl SecretIo for GatedFirstStore<'_> {
    fn lookup_optional(&self, key: &str) -> Result<Option<String>, String> {
        self.secrets.lookup_optional(key)
    }
    fn store(&self, key: &str, label: &str, secret: &str) -> Result<(), String> {
        let gate = self.gate.lock().unwrap().take();
        if let Some((entered, release)) = gate {
            entered.send(()).unwrap();
            let _ = release.recv_timeout(Duration::from_secs(10));
        }
        self.secrets.store(key, label, secret)
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        self.secrets.remove(key)
    }
}

#[test]
fn adding_the_same_key_twice_at_once_registers_it_once() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let (entered_tx, entered) = mpsc::channel();
    let (release, release_rx) = mpsc::channel();
    let gated = GatedFirstStore {
        secrets: &secrets,
        gate: Mutex::new(Some((entered_tx, release_rx))),
    };
    let env_gated = MetaEnv {
        dir: dir.path().to_path_buf(),
        api: &api,
        secrets: &gated,
    };
    let add = || {
        add_with(
            &env_gated,
            None,
            MetaCredentialInput::Pasted {
                credential: "same-key".into(),
            },
        )
    };
    std::thread::scope(|scope| {
        let first = scope.spawn(add);
        entered.recv_timeout(Duration::from_secs(10)).unwrap();
        let second = scope.spawn(add);
        // Long enough for an unguarded second addition to finish.
        std::thread::sleep(Duration::from_millis(500));
        release.send(()).unwrap();
        let first = first.join().unwrap().unwrap();
        assert_eq!(second.join().unwrap().unwrap().id, first.id);
    });
    assert_eq!(env_gated.list().unwrap().len(), 1);
    assert_eq!(secrets.0.lock().unwrap().len(), 1);
}
