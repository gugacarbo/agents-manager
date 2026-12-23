//! Refresh and sign-in flows against fake API, keyring and store directory.

use std::path::Path;
use std::sync::{Mutex, mpsc};

use super::super::add::add_with;
use super::super::env::MetaEnv;
use super::super::refresh::refresh_with;
use super::super::*;
use crate::provider_failure::ProviderFailure;
use crate::secret_store::SecretIo;

pub(super) type Gate = (mpsc::Sender<()>, mpsc::Receiver<()>);

#[derive(Default)]
pub(super) struct FakeApi {
    pub(super) mint_error: Mutex<Option<ProviderFailure>>,
    pub(super) validate_gate: Mutex<Option<Gate>>,
    pub(super) renew_gate: Mutex<Option<Gate>>,
}

impl MetaApi for FakeApi {
    fn validate_api_key(&self, _: &str) -> Result<(), ProviderFailure> {
        if let Some((entered, release)) = self.validate_gate.lock().unwrap().as_ref() {
            entered.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        Ok(())
    }
    fn start_device_flow(&self) -> Result<(String, String, String, u64, u64), String> {
        Err("unused".into())
    }
    fn poll_device_token(&self, _: &str) -> Result<DevicePoll, String> {
        Err("unused".into())
    }
    fn refresh_access_token(&self, _: &str) -> Result<DevicePoll, String> {
        if let Some((entered, release)) = self.renew_gate.lock().unwrap().take() {
            entered.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        Ok(DevicePoll::Approved {
            access_token: "new-access".into(),
            refresh_token: Some("new-refresh".into()),
            expires_in: Some(3600),
        })
    }
    fn mint_key(&self, _: &str) -> Result<(String, MetaUsageSnapshot), ProviderFailure> {
        if let Some(error) = self.mint_error.lock().unwrap().clone() {
            return Err(error);
        }
        let mut usage = payg_usage();
        usage.email = Some("person@example.com".into());
        Ok(("key".into(), usage))
    }
}

#[derive(Default)]
pub(super) struct MemorySecrets(
    pub(super) Mutex<HashMap<String, String>>,
    pub(super) Mutex<bool>,
    pub(super) Mutex<bool>,
    /// Refuses to store refresh tokens only.
    pub(super) Mutex<bool>,
);

impl SecretIo for MemorySecrets {
    fn lookup_optional(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn store(&self, key: &str, _: &str, secret: &str) -> Result<(), String> {
        if *self.1.lock().unwrap() || (*self.3.lock().unwrap() && key.ends_with("-refresh")) {
            return Err("System keyring is locked.".into());
        }
        self.0.lock().unwrap().insert(key.into(), secret.into());
        Ok(())
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        if *self.2.lock().unwrap() {
            return Err("System keyring is locked.".into());
        }
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

pub(super) fn env<'a>(dir: &Path, api: &'a FakeApi, secrets: &'a MemorySecrets) -> MetaEnv<'a> {
    MetaEnv {
        dir: dir.to_path_buf(),
        api,
        secrets,
    }
}

pub(super) fn sign_in(env: &MetaEnv<'_>, state: &MetaAccountsState) -> MetaAccount {
    sign_in_with(env, state, "access", "refresh")
}

pub(super) fn sign_in_with(
    env: &MetaEnv<'_>,
    state: &MetaAccountsState,
    access: &str,
    refresh: &str,
) -> MetaAccount {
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
    let completion = state
        .commit_login(env, &attempt, access.into(), Some(refresh.into()), None)
        .unwrap();
    match completion {
        MetaLoginCompletion::Completed { account } => *account,
        other => panic!("unexpected completion: {other:?}"),
    }
}

#[test]
fn successful_oauth_refresh_returns_and_leaves_the_registry_usable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let api = FakeApi::default();
        let secrets = MemorySecrets::default();
        let env = env(&path, &api, &secrets);
        let state = MetaAccountsState::default();
        let account = sign_in(&env, &state);
        let refreshed = refresh_with(&env, &state, &account.id, true).unwrap();
        sender.send((refreshed, env.list().unwrap().len())).unwrap();
    });
    let (refreshed, listed) = receiver
        .recv_timeout(Duration::from_secs(10))
        .expect("refresh deadlocked");
    assert_eq!(refreshed.status, MetaAccountStatus::Ready);
    assert!(refreshed.usage.is_some() && !refreshed.stale);
    assert_eq!(listed, 1);
}

#[test]
fn listing_is_not_blocked_while_a_new_key_is_being_validated() {
    let dir = tempfile::tempdir().unwrap();
    let (entered_tx, entered) = mpsc::channel();
    let (release, release_rx) = mpsc::channel();
    let api = FakeApi::default();
    *api.validate_gate.lock().unwrap() = Some((entered_tx, release_rx));
    let secrets = MemorySecrets::default();
    let path = dir.path();
    std::thread::scope(|scope| {
        let adding = scope.spawn(|| {
            add_with(
                &env(path, &api, &secrets),
                None,
                MetaCredentialInput::Pasted {
                    credential: "test-key".into(),
                },
            )
        });
        entered.recv_timeout(Duration::from_secs(10)).unwrap();
        let (listed_tx, listed) = mpsc::channel();
        let list_path = path.to_path_buf();
        std::thread::spawn(move || {
            let api = FakeApi::default();
            let secrets = MemorySecrets::default();
            let _ = listed_tx.send(env(&list_path, &api, &secrets).list());
        });
        let listed = listed.recv_timeout(Duration::from_secs(5));
        release.send(()).unwrap();
        assert!(
            listed
                .expect("list waited for the network")
                .unwrap()
                .is_empty()
        );
        adding.join().unwrap().unwrap();
    });
}

#[test]
fn signing_in_again_discards_the_cached_rejection() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let env = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    let account = sign_in(&env, &state);
    *api.mint_error.lock().unwrap() = Some(ProviderFailure::auth_rejected(
        "Meta rejected this sign-in. Start sign-in again.",
    ));
    let rejected = refresh_with(&env, &state, &account.id, true).unwrap();
    assert_eq!(rejected.status, MetaAccountStatus::LoginRequired);

    *api.mint_error.lock().unwrap() = None;
    assert_eq!(sign_in(&env, &state).id, account.id);
    let refreshed = refresh_with(&env, &state, &account.id, false).unwrap();

    assert_eq!(refreshed.status, MetaAccountStatus::Ready);
    assert_eq!(refreshed.error, None);
}

#[test]
fn renewed_tokens_that_cannot_be_saved_are_reported_and_keep_the_expiry() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let env = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    let account = sign_in(&env, &state);
    let expired = "2000-01-01T00:00:00+00:00";
    env.update(|registry| {
        registry.accounts[0].oauth_expires_at = Some(expired.into());
        Ok(())
    })
    .unwrap();
    *secrets.1.lock().unwrap() = true;

    let refreshed = refresh_with(&env, &state, &account.id, true).unwrap();

    assert!(refreshed.error.unwrap().contains("could not be saved"));
    assert_eq!(refreshed.status, MetaAccountStatus::Ready);
    let registry = env.read().unwrap();
    assert_eq!(
        registry.accounts[0].oauth_expires_at.as_deref(),
        Some(expired)
    );
}

#[test]
fn renewal_in_flight_does_not_overwrite_a_newer_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let env = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    let account = sign_in(&env, &state);
    // An expired access token makes the refresh renew it through the API.
    env.update(|registry| {
        registry.accounts[0].oauth_expires_at = Some("2000-01-01T00:00:00+00:00".into());
        Ok(())
    })
    .unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *api.renew_gate.lock().unwrap() = Some((entered_tx, release_rx));
    std::thread::scope(|scope| {
        let refresh = scope.spawn(|| refresh_with(&env, &state, &account.id, true));
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("refresh did not reach the renewal call");
        sign_in_with(&env, &state, "fresh-access", "fresh-refresh");
        release_tx.send(()).unwrap();
        refresh.join().unwrap().unwrap();
    });
    let stored = secrets.0.lock().unwrap();
    assert_eq!(
        stored.get(&account.id).map(String::as_str),
        Some("fresh-access")
    );
    assert_eq!(
        stored
            .get(&refresh_secret_key(&account.id))
            .map(String::as_str),
        Some("fresh-refresh")
    );
}

#[test]
fn removal_refused_by_the_keyring_keeps_the_account_for_a_retry() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let env = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    let account = sign_in(&env, &state);

    *secrets.2.lock().unwrap() = true;
    assert!(remove_with(&env, &account.id).is_err());
    assert_eq!(env.list().unwrap().len(), 1);

    *secrets.2.lock().unwrap() = false;
    remove_with(&env, &account.id).unwrap();
    assert!(env.list().unwrap().is_empty());
}

#[test]
fn environment_account_is_removable_without_a_keyring() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    *secrets.2.lock().unwrap() = true;
    let env = env(dir.path(), &api, &secrets);
    env.update(|registry| {
        registry.accounts.push(StoredAccount {
            id: "from-env".into(),
            name: "Meta".into(),
            credential_source: MetaCredentialSource::Environment,
            environment_name: Some("META_API_KEY".into()),
            email: None,
            status: MetaAccountStatus::Ready,
            oauth_expires_at: None,
        });
        Ok(())
    })
    .unwrap();

    super::super::remove::remove_with(&env, "from-env").unwrap();

    assert!(env.list().unwrap().is_empty());
}

/// Records whether each removal ran with the account's credentials locked, and
/// each lookup with the registry locked.
#[derive(Default)]
struct LockProbe {
    account_id: String,
    removals: Mutex<Vec<bool>>,
    lookups: Mutex<Vec<bool>>,
}

impl SecretIo for LockProbe {
    fn lookup_optional(&self, _: &str) -> Result<Option<String>, String> {
        // Other tests hold this lock briefly: only a hold that never ends is
        // the caller's own.
        let until = Instant::now() + Duration::from_secs(2);
        while REGISTRY_LOCKS.changing() && Instant::now() < until {
            std::thread::yield_now();
        }
        let held = REGISTRY_LOCKS.changing();
        self.lookups.lock().unwrap().push(held);
        Ok(None)
    }
    fn store(&self, _: &str, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn remove(&self, _: &str) -> Result<(), String> {
        let held = locks::credentials(&self.account_id).try_lock().is_err();
        self.removals.lock().unwrap().push(held);
        Ok(())
    }
}

#[test]
fn oauth_secrets_are_removed_while_refreshes_cannot_write() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let account = sign_in(
        &env(dir.path(), &api, &secrets),
        &MetaAccountsState::default(),
    );
    let probe = LockProbe {
        account_id: account.id.clone(),
        ..LockProbe::default()
    };

    super::super::remove::remove_with(
        &MetaEnv {
            dir: dir.path().to_path_buf(),
            api: &api,
            secrets: &probe,
        },
        &account.id,
    )
    .unwrap();

    assert_eq!(*probe.removals.lock().unwrap(), [true, true]);
    // The unlock prompt is answered before anyone has to wait for the lock.
    assert_eq!(*probe.lookups.lock().unwrap(), [false]);
}

#[test]
fn a_refused_refresh_token_leaves_no_secret_of_an_unsaved_account() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    *secrets.3.lock().unwrap() = true;
    let env = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    state.inner.lock().unwrap().attempts.insert(
        "attempt".into(),
        DeviceAttempt {
            device_code: "device".into(),
            interval_secs: 5,
            deadline: Instant::now() + Duration::from_secs(60),
            next_poll: Instant::now(),
        },
    );

    let result = state.commit_login(
        &env,
        "attempt",
        "access".into(),
        Some("refresh".into()),
        None,
    );

    assert!(result.is_err());
    assert!(secrets.0.lock().unwrap().is_empty());
    assert!(env.list().unwrap().is_empty());
}

#[test]
fn renewed_tokens_the_keyring_refused_are_saved_by_the_next_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let env = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    let account = sign_in(&env, &state);
    env.update(|registry| {
        registry.accounts[0].oauth_expires_at = Some("2000-01-01T00:00:00Z".into());
        Ok(())
    })
    .unwrap();
    *secrets.1.lock().unwrap() = true;
    let failed = refresh_with(&env, &state, &account.id, true).unwrap();
    assert!(failed.error.is_some());

    *secrets.1.lock().unwrap() = false;
    let recovered = refresh_with(&env, &state, &account.id, true).unwrap();

    assert!(recovered.error.is_none(), "{:?}", recovered.error);
    let stored = secrets.0.lock().unwrap();
    assert_eq!(stored[&refresh_secret_key(&account.id)], "new-refresh");
    assert_eq!(stored[&account.id], "new-access");
}

/// Blocks inside `store`, like a keyring waiting for the user to unlock it.
struct GatedSecrets(Mutex<Option<Gate>>);

impl SecretIo for GatedSecrets {
    fn lookup_optional(&self, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn store(&self, _: &str, _: &str, _: &str) -> Result<(), String> {
        if let Some((entered, release)) = self.0.lock().unwrap().take() {
            entered.send(()).unwrap();
            let _ = release.recv_timeout(Duration::from_secs(10));
        }
        Ok(())
    }
    fn remove(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn listing_does_not_wait_for_a_keyring_write_in_progress() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let secrets = GatedSecrets(Mutex::new(Some((entered_tx, release_rx))));
    let env = MetaEnv {
        dir: dir.path().to_path_buf(),
        api: &api,
        secrets: &secrets,
    };
    let state = MetaAccountsState::default();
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
    std::thread::scope(|scope| {
        let sign_in =
            scope.spawn(|| state.commit_login(&env, &attempt, "access".into(), None, None));
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("sign-in did not reach the keyring");
        let (listed_tx, listed_rx) = mpsc::channel();
        let env = &env;
        scope.spawn(move || listed_tx.send(env.list().map(|accounts| accounts.len())));
        let listed = listed_rx.recv_timeout(Duration::from_secs(5));
        release_tx.send(()).unwrap();
        assert_eq!(listed.expect("listing waited for the keyring"), Ok(0));
        sign_in.join().unwrap().unwrap();
    });
    assert_eq!(env.list().unwrap().len(), 1);
}

/// Runs a whole new sign-in at the first credential read, after the refresh
/// has already read the registry.
struct SignInDuringLookup<'a> {
    secrets: &'a MemorySecrets,
    api: &'a FakeApi,
    dir: &'a Path,
    state: &'a MetaAccountsState,
    armed: Mutex<bool>,
}

impl SecretIo for SignInDuringLookup<'_> {
    fn lookup_optional(&self, key: &str) -> Result<Option<String>, String> {
        if std::mem::take(&mut *self.armed.lock().unwrap()) {
            let env = env(self.dir, self.api, self.secrets);
            sign_in_with(&env, self.state, "fresh-access", "fresh-refresh");
        }
        self.secrets.lookup_optional(key)
    }
    fn store(&self, key: &str, label: &str, secret: &str) -> Result<(), String> {
        self.secrets.store(key, label, secret)
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        self.secrets.remove(key)
    }
}

#[test]
fn a_superseded_refresh_does_not_spend_the_new_refresh_token() {
    let dir = tempfile::tempdir().unwrap();
    let api = FakeApi::default();
    let secrets = MemorySecrets::default();
    let setup = env(dir.path(), &api, &secrets);
    let state = MetaAccountsState::default();
    let account = sign_in(&setup, &state);
    setup
        .update(|registry| {
            registry.accounts[0].oauth_expires_at = Some("2000-01-01T00:00:00+00:00".into());
            Ok(())
        })
        .unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    release_tx.send(()).unwrap();
    *api.renew_gate.lock().unwrap() = Some((entered_tx, release_rx));
    let interrupted = SignInDuringLookup {
        secrets: &secrets,
        api: &api,
        dir: dir.path(),
        state: &state,
        armed: Mutex::new(true),
    };
    let env = MetaEnv {
        dir: dir.path().to_path_buf(),
        api: &api,
        secrets: &interrupted,
    };

    refresh_with(&env, &state, &account.id, true).unwrap();

    assert!(
        entered_rx.try_recv().is_err(),
        "the new session was renewed"
    );
}
