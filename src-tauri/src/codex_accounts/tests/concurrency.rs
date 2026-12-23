//! Registry and sign-in races, driven by a fake app server that can be paused.

use std::{os::unix::fs::PermissionsExt, thread};

use super::super::*;

/// Pauses on a `hold-<method>` file in the profile until it (or the profile)
/// disappears; a paused `account/read` then reports a signed-out session.
const FAKE_CODEX: &str = r##"#!/usr/bin/python3
import json, os, sys, time
from pathlib import Path
profile = Path(os.environ["CODEX_HOME"])
def pause(name):
    held = (profile / ("hold-" + name)).exists()
    if held:
        (profile / ("entered-" + name)).write_text("")
        while (profile / ("hold-" + name)).exists():
            time.sleep(0.01)
    return held
for line in sys.stdin:
    request = json.loads(line)
    method = request.get("method")
    request_id = request.get("id")
    if request_id is None:
        continue
    result = {}
    if method == "account/login/start":
        print(json.dumps({"id": request_id, "result": {"authUrl": "https://auth.openai.com/a", "loginId": "login-1"}}), flush=True)
        print(json.dumps({"method": "account/login/completed", "params": {"loginId": "login-1", "success": True}}), flush=True)
        continue
    elif method == "account/read":
        if pause("read"):
            result = {"account": None}
        else:
            identity = json.loads((profile / "identity.json").read_text())
            result = {"account": {"type": "chatgpt", "email": identity["email"]}}
    elif method == "account/rateLimits/read":
        if "excludeResetCreditDetails" in (request.get("params") or {}):
            pause("quota")
        identity = json.loads((profile / "identity.json").read_text())
        result = {"accountId": identity["workspaceId"], "rateLimits": {"primary": {"usedPercent": 77}}}
    print(json.dumps({"id": request_id, "result": result}), flush=True)
"##;

struct Fixture {
    _directory: tempfile::TempDir,
    root: PathBuf,
    service: CodexAccountsState,
}

fn fixture() -> Fixture {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("store");
    let executable = directory.path().join("fake-codex");
    fs::write(&executable, FAKE_CODEX).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let accounts = ["one", "two"].map(|name| {
        let profile = root.join("profiles").join(name);
        create_private_dir(&profile).unwrap();
        write_identity(&profile, name);
        StoredAccount {
            id: name.to_owned(),
            profile_id: name.to_owned(),
            identity: CodexIdentity {
                email: Some(format!("{name}@example.com")),
                plan: None,
                workspace_id: Some(name.to_owned()),
            },
            status: CodexAccountStatus::Ready,
            quota: None,
            stale: false,
            error: None,
            retry_after: None,
        }
    });
    let registry = Registry {
        accounts: accounts.into(),
    };
    save_registry(&root, &registry).unwrap();
    let service = CodexAccountsState::with_runtime(root.clone(), executable.into(), false);
    Fixture {
        _directory: directory,
        root,
        service,
    }
}

fn write_identity(profile: &Path, name: &str) {
    let identity = json!({"email": format!("{name}@example.com"), "workspaceId": name});
    fs::write(profile.join("identity.json"), identity.to_string()).unwrap();
}

fn wait_for(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !path.exists() {
        assert!(Instant::now() < deadline, "fake codex never paused");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Starts a sign-in for `name` whose quota read is held until released.
fn held_login(fixture: &Fixture, reconnect: Option<&str>, name: &str) -> (String, PathBuf) {
    let attempt = fixture
        .service
        .start_login(reconnect.map(str::to_owned))
        .unwrap()
        .attempt_id;
    let profile = fixture.root.join("profiles").join(&attempt);
    write_identity(&profile, name);
    fs::write(profile.join("hold-quota"), "").unwrap();
    (attempt, profile)
}

#[test]
fn login_does_not_revert_a_quota_refreshed_while_it_completed() {
    let fixture = fixture();
    let (attempt, profile) = held_login(&fixture, Some("one"), "one");
    thread::scope(|scope| {
        let login = scope.spawn(|| fixture.service.complete_login(&attempt, false));
        wait_for(&profile.join("entered-quota"));
        fixture.service.refresh_one_forced("two").unwrap();
        fs::remove_file(profile.join("hold-quota")).unwrap();
        login.join().unwrap().unwrap();
    });
    let registry = load_registry(&fixture.root).unwrap();
    assert!(registry.accounts[1].quota.is_some());
    assert_eq!(registry.accounts[0].profile_id, attempt);
}

#[test]
fn cancel_during_completion_creates_no_account() {
    let fixture = fixture();
    let (attempt, profile) = held_login(&fixture, None, "three");
    let completion = thread::scope(|scope| {
        let login = scope.spawn(|| fixture.service.complete_login(&attempt, false));
        wait_for(&profile.join("entered-quota"));
        fixture.service.cancel_login(&attempt).unwrap();
        fs::remove_file(profile.join("hold-quota")).unwrap();
        login.join().unwrap().unwrap()
    });
    assert!(matches!(completion, CodexLoginCompletion::Failed { .. }));
    assert_eq!(fixture.service.list().unwrap().len(), 2);
    assert!(!profile.exists());
}

#[test]
fn late_refresh_of_a_replaced_profile_is_discarded() {
    let fixture = fixture();
    let old = fixture.root.join("profiles/one");
    fs::write(old.join("hold-read"), "").unwrap();
    thread::scope(|scope| {
        let refresh = scope.spawn(|| fixture.service.refresh_one_forced("one"));
        wait_for(&old.join("entered-read"));
        let (attempt, profile) = held_login(&fixture, Some("one"), "one");
        fs::remove_file(profile.join("hold-quota")).unwrap();
        let service = &fixture.service;
        let login = scope.spawn(move || service.complete_login(&attempt, false));
        // The old profile stays while the refresh is still reading it.
        thread::sleep(Duration::from_millis(500));
        assert!(
            old.join("entered-read").exists(),
            "profile was deleted in use"
        );
        assert!(!login.is_finished());
        fs::remove_file(old.join("hold-read")).unwrap();
        login.join().unwrap().unwrap();
        refresh.join().unwrap().unwrap();
        assert!(!old.exists());
    });
    let account = &fixture.service.list().unwrap()[0];
    assert_eq!(account.status, CodexAccountStatus::Ready);
    assert_eq!(account.error, None);
}

#[test]
fn first_listing_removes_profiles_left_by_an_interrupted_sign_in() {
    let fixture = fixture();
    let profiles = fixture.root.join("profiles");
    let orphan = profiles.join("orphan");
    let recent = profiles.join("recent");
    create_private_dir(&orphan).unwrap();
    create_private_dir(&recent).unwrap();
    fs::write(orphan.join("auth.json"), "{}").unwrap();
    let long_ago = SystemTime::now() - Duration::from_secs(3600);
    for name in ["orphan", "one"] {
        let directory = fs::File::open(profiles.join(name)).unwrap();
        directory.set_modified(long_ago).unwrap();
    }

    fixture.service.list().unwrap();

    assert!(!orphan.exists());
    assert!(recent.exists(), "another instance may still be signing in");
    assert!(profiles.join("one").exists());
}

#[test]
fn unreadable_registry_keeps_every_profile() {
    let fixture = fixture();
    fs::write(fixture.root.join("accounts.json"), "not json").unwrap();
    orphans::sweep(&fixture.root, load_registry(&fixture.root), Duration::ZERO);
    assert!(fixture.root.join("profiles/one").exists());
}

#[test]
fn cancelling_a_slow_service_does_not_hold_the_accounts_state() {
    let directory = tempfile::tempdir().unwrap();
    let executable = directory.path().join("stubborn-codex");
    // Answers the sign-in, then ignores end of input until it is killed.
    let script = FAKE_CODEX.to_owned() + "time.sleep(30)\n";
    fs::write(&executable, script).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let service =
        CodexAccountsState::with_runtime(directory.path().join("store"), executable.into(), false);
    let attempt = service.start_login(None).unwrap().attempt_id;

    thread::scope(|scope| {
        let cancel = scope.spawn(|| service.cancel_login(&attempt));
        let started = Instant::now();
        while !service.lock_inner().unwrap().attempts.is_empty() {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(
            !cancel.is_finished(),
            "the service should still be stopping"
        );
        cancel.join().unwrap().unwrap();
    });
}
