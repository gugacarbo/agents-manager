//! Damaged registries that were set aside, until the user dismisses the notice.
//!
//! Dismissing only writes a marker next to the damaged file: the file itself is
//! kept, and its name still tells the Codex orphan sweep to delete nothing.

use std::{fs, io::ErrorKind, path::Path};

use serde::{Deserialize, Serialize};
use specta::Type;

const PREFIX: &str = "accounts.corrupt-";
const SUFFIX: &str = ".json";
const DISMISSED_SUFFIX: &str = ".dismissed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum AccountProvider {
    Codex,
    Platon,
    Meta,
    OpenRouter,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountRegistryNotice {
    pub provider: AccountProvider,
    pub file_name: String,
    pub path: String,
}

fn is_quarantine_name(name: &str) -> bool {
    name.strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_suffix(SUFFIX))
        .is_some_and(|stamp| {
            !stamp.is_empty() && stamp.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

/// The quarantined registries in `dir` not yet dismissed, oldest first.
pub(crate) fn pending(provider: AccountProvider, dir: &Path) -> Vec<AccountRegistryNotice> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_quarantine_name(name))
        .filter(|name| !dir.join(format!("{name}{DISMISSED_SUFFIX}")).exists())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|file_name| AccountRegistryNotice {
            provider,
            path: dir.join(&file_name).display().to_string(),
            file_name,
        })
        .collect()
}

pub(crate) fn dismiss(dir: &Path, file_name: &str) -> Result<(), String> {
    const FAILED: &str = "The notice could not be dismissed.";
    if !is_quarantine_name(file_name) || !dir.join(file_name).is_file() {
        return Err(FAILED.to_owned());
    }
    let marker = dir.join(format!("{file_name}{DISMISSED_SUFFIX}"));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(marker)
    {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(_) => Err(FAILED.to_owned()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[derive(Debug, Default, serde::Deserialize)]
    struct Sample {}

    #[test]
    fn quarantined_registry_is_reported_until_dismissed_and_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("accounts.json"), b"{ not json").unwrap();
        assert!(pending(AccountProvider::Meta, dir.path()).is_empty());
        let _: Sample = crate::account_store::read_registry_file(
            &dir.path().join("accounts.json"),
            "unreadable",
        )
        .unwrap();

        let notices = pending(AccountProvider::Meta, dir.path());
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].provider, AccountProvider::Meta);
        let kept = dir.path().join(&notices[0].file_name);
        assert_eq!(notices[0].path, kept.display().to_string());

        dismiss(dir.path(), &notices[0].file_name).unwrap();
        dismiss(dir.path(), &notices[0].file_name).unwrap();

        assert!(pending(AccountProvider::Meta, dir.path()).is_empty());
        assert_eq!(fs::read(kept).unwrap(), b"{ not json");
    }

    #[test]
    fn only_existing_quarantine_names_can_be_dismissed() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("accounts.json"), b"{}").unwrap();
        for name in [
            "accounts.json",
            "accounts.corrupt-missing.json",
            "accounts.corrupt-../x.json",
        ] {
            assert!(dismiss(dir.path(), name).is_err(), "{name}");
        }
    }
}
