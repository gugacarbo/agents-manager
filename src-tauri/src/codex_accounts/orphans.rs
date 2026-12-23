//! Removal of isolated profiles left behind by an interrupted sign-in.

use std::{collections::HashSet, fs, path::Path, time::Duration};

use super::Registry;

/// Deletes profiles no account refers to. Nothing is deleted when the registry
/// cannot be read or a damaged copy was set aside, since either may still own
/// them. Profiles younger than `min_age` may belong to a sign-in in another
/// running instance and are kept.
pub(super) fn sweep(root: &Path, registry: Result<Registry, String>, min_age: Duration) {
    let Ok(registry) = registry else {
        return;
    };
    let set_aside = fs::read_dir(root).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("accounts.corrupt")
        })
    });
    if set_aside {
        return;
    }
    let owned = registry
        .accounts
        .iter()
        .map(|account| account.profile_id.as_str())
        .collect::<HashSet<_>>();
    let Ok(profiles) = fs::read_dir(root.join("profiles")) else {
        return;
    };
    for profile in profiles.flatten() {
        let name = profile.file_name();
        if name.to_str().is_some_and(|name| owned.contains(name)) {
            continue;
        }
        // `DirEntry::metadata` does not follow links.
        let old_enough = profile.metadata().is_ok_and(|metadata| {
            metadata.is_dir()
                && metadata
                    .modified()
                    .ok()
                    .and_then(|modified| modified.elapsed().ok())
                    .is_some_and(|age| age >= min_age)
        });
        if old_enough {
            let _ = fs::remove_dir_all(profile.path());
        }
    }
}
