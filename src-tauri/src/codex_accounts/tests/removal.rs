//! Removing an account deletes its registry entry and isolated profile only.

use super::super::*;

fn seeded_store(directory: &Path) -> (PathBuf, PathBuf) {
    let root = directory.join("store");
    let profiles = root.join("profiles");
    create_private_dir(&profiles).unwrap();
    let profile = profiles.join("profile-one");
    create_private_dir(&profile).unwrap();
    fs::write(profile.join("auth.json"), "secret").unwrap();
    let registry = Registry {
        accounts: vec![StoredAccount {
            id: "account-one".into(),
            profile_id: "profile-one".into(),
            identity: CodexIdentity {
                email: Some("one@example.com".into()),
                plan: None,
                workspace_id: None,
            },
            status: CodexAccountStatus::Ready,
            quota: None,
            stale: false,
            error: None,
            retry_after: None,
        }],
    };
    save_registry(&root, &registry).unwrap();
    (root, profile)
}

fn service(root: PathBuf, directory: &Path) -> CodexAccountsState {
    CodexAccountsState::with_runtime(
        root,
        directory.join("missing-codex").into_os_string(),
        false,
    )
}

#[test]
fn removal_deletes_the_registry_entry_and_the_profile() {
    let directory = tempfile::tempdir().unwrap();
    let (root, profile) = seeded_store(directory.path());
    let service = service(root.clone(), directory.path());

    service.remove_account("account-one").unwrap();

    assert!(load_registry(&root).unwrap().accounts.is_empty());
    assert!(!profile.exists());
    assert!(service.list().unwrap().is_empty());
}

#[test]
fn removal_is_refused_while_a_reconnect_sign_in_is_completing() {
    let directory = tempfile::tempdir().unwrap();
    let (root, profile) = seeded_store(directory.path());
    let service = service(root.clone(), directory.path());
    service
        .lock_inner()
        .unwrap()
        .completing_reconnects
        .insert("attempt-one".into(), "account-one".into());

    assert!(service.remove_account("account-one").is_err());

    assert_eq!(load_registry(&root).unwrap().accounts.len(), 1);
    assert!(profile.exists());
}

#[test]
fn removal_never_follows_a_symlinked_profile() {
    let directory = tempfile::tempdir().unwrap();
    let (root, profile) = seeded_store(directory.path());
    let outside = directory.path().join("outside");
    create_private_dir(&outside).unwrap();
    fs::write(outside.join("keep.txt"), "keep").unwrap();
    fs::remove_dir_all(&profile).unwrap();
    std::os::unix::fs::symlink(&outside, &profile).unwrap();
    let service = service(root.clone(), directory.path());

    service.remove_account("account-one").unwrap();

    assert!(load_registry(&root).unwrap().accounts.is_empty());
    assert!(outside.join("keep.txt").exists());
}
