use crate::desktop::{AUTH_KEYS, ClaudeDesktopDir, JsonObject, copy_file, create_private_dir_all};
use chrono::Local;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const KEEP_BACKUPS: usize = 10;

/// Copies the current sign-in (`AUTH_KEYS` and cookie files) into `dir`.
pub fn save_profile(desktop: &ClaudeDesktopDir, dir: &Path) -> io::Result<()> {
    let cfg = JsonObject::read_from(&desktop.config_path())?;
    let mut saved = JsonObject::new();
    for key in AUTH_KEYS {
        if let Some(val) = cfg.get(key) {
            saved.set(key, val.clone());
        }
    }
    create_private_dir_all(dir)?;
    saved.write_to(&dir.join("config.json"))?;
    for cookie_path in desktop.cookie_files() {
        if let Some(name) = cookie_path.file_name() {
            copy_file(&cookie_path, &dir.join(name))?;
        }
    }
    Ok(())
}

/// The account a saved sign-in belongs to.
pub fn snapshot_account(dir: &Path) -> io::Result<Option<String>> {
    let cfg = JsonObject::read_from(&dir.join("config.json"))?;
    Ok(cfg.get_str("lastKnownAccountUuid").map(str::to_owned))
}

/// [`save_profile`] for account `uuid`: the previous snapshot is only replaced
/// once the copy is complete and Desktop was signed in to `uuid` throughout.
pub fn save_profile_for(desktop: &ClaudeDesktopDir, dir: &Path, uuid: &str) -> io::Result<()> {
    heal_profile(dir)?;
    let staging = sibling(dir, ".staging");
    let old = sibling(dir, ".old");
    remove_dir_if_present(&staging)?;
    save_profile(desktop, &staging)?;
    if snapshot_account(&staging)?.as_deref() != Some(uuid)
        || desktop.active_account()?.as_deref() != Some(uuid)
    {
        remove_dir_if_present(&staging)?;
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the signed-in account changed",
        ));
    }
    remove_dir_if_present(&old)?;
    if dir.exists() {
        fs::rename(dir, &old)?;
    }
    fs::rename(&staging, dir)?;
    remove_dir_if_present(&old)
}

/// Brings back a snapshot left aside by an interrupted [`save_profile_for`].
pub fn heal_profile(dir: &Path) -> io::Result<()> {
    let old = sibling(dir, ".old");
    if !dir.exists() && old.exists() {
        fs::rename(old, dir)?;
    }
    Ok(())
}

/// Deletes a snapshot together with any leftover of an interrupted save.
pub fn remove_profile(dir: &Path) -> io::Result<()> {
    remove_dir_if_present(&sibling(dir, ".staging"))?;
    remove_dir_if_present(&sibling(dir, ".old"))?;
    remove_dir_if_present(dir)
}

// Account ids never contain a dot, so these cannot collide with another account.
fn sibling(dir: &Path, suffix: &str) -> PathBuf {
    let mut name = dir.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn remove_dir_if_present(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// Restores a saved sign-in from `dir` into `desktop` while preserving shared settings.
pub fn restore_profile(desktop: &ClaudeDesktopDir, dir: &Path) -> io::Result<()> {
    let saved = JsonObject::read_from(&dir.join("config.json"))?;
    let mut cfg = JsonObject::read_from(&desktop.config_path())?;
    for key in AUTH_KEYS {
        if let Some(val) = saved.get(key) {
            cfg.set(key, val.clone());
        } else {
            cfg.remove(key);
        }
    }
    for cookie_path in desktop.cookie_files() {
        if let Some(name) = cookie_path.file_name() {
            copy_file(&dir.join(name), &cookie_path)?;
        }
    }
    cfg.write_to(&desktop.config_path())
}

/// Removes the current sign-in locally so Claude Desktop opens its login screen.
pub fn clear_sign_in(desktop: &ClaudeDesktopDir) -> io::Result<()> {
    let maybe_cfg = match JsonObject::read_from(&desktop.config_path()) {
        Ok(mut cfg) => {
            for key in AUTH_KEYS {
                cfg.remove(key);
            }
            Some(cfg)
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    for cookie_path in desktop.cookie_files() {
        match fs::remove_file(&cookie_path) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
    }
    if let Some(cfg) = maybe_cfg {
        cfg.write_to(&desktop.config_path())?;
    }
    Ok(())
}

/// Copies `config.json` and cookie files into a timestamped backup directory under `root`,
/// retaining at most `KEEP_BACKUPS` (10) backups.
pub fn backup(desktop: &ClaudeDesktopDir, root: &Path) -> io::Result<PathBuf> {
    let dir = backup_unpruned(desktop, root)?;
    // Names are local time: after the clock goes back the new one sorts oldest.
    prune_backups(root, &[Some(&dir)]);
    Ok(dir)
}

/// [`backup`] without retention, for a copy that may still be thrown away.
pub(crate) fn backup_unpruned(desktop: &ClaudeDesktopDir, root: &Path) -> io::Result<PathBuf> {
    create_private_dir_all(root)?;
    let now = Local::now();
    let base_name = format!(
        "{}-{:09}",
        now.format("%Y%m%d-%H%M%S"),
        now.timestamp_subsec_nanos()
    );
    let mut dir = root.join(&base_name);
    let mut suffix = 1usize;
    while dir.exists() {
        dir = root.join(format!("{base_name}-{suffix:03}"));
        suffix += 1;
    }
    create_private_dir_all(&dir)?;

    let mut files = Vec::with_capacity(3);
    files.push(desktop.config_path());
    files.extend(desktop.cookie_files());
    for file in files {
        if let Some(name) = file.file_name()
            && let Err(err) = copy_file(&file, &dir.join(name))
        {
            // A partial copy is no backup and would count against retention.
            let _ = fs::remove_dir_all(&dir);
            return Err(err);
        }
    }
    Ok(dir)
}

/// Restores `config.json` and cookie files from a backup directory created by `backup`.
pub fn restore_backup(desktop: &ClaudeDesktopDir, dir: &Path) -> io::Result<()> {
    // Nothing is written unless every saved file can be read: a restore that
    // stops halfway leaves cookies and config from different accounts.
    check_backup(desktop, dir)?;
    // `config.json` goes last: recovery reads its token to tell whether it still applies.
    let mut files = desktop.cookie_files().to_vec();
    files.push(desktop.config_path());
    for file in files {
        if let Some(name) = file.file_name() {
            let saved = dir.join(name);
            // Leave unchanged files alone: rewriting would drop their mode.
            if !same_contents(&saved, &file) {
                copy_file(&saved, &file)?;
            }
        }
    }
    Ok(())
}

/// Checks that the backup in `dir` can be restored. `InvalidData` and `NotFound`
/// mean it never will be; other errors may pass.
pub(crate) fn check_backup(desktop: &ClaudeDesktopDir, dir: &Path) -> io::Result<()> {
    // A file missing from the backup is removed from Desktop, so a missing
    // backup directory would otherwise delete the whole sign-in.
    if !fs::metadata(dir)?.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "backup is gone"));
    }
    for cookie_path in desktop.cookie_files() {
        let Some(name) = cookie_path.file_name() else {
            continue;
        };
        let saved = dir.join(name);
        match fs::metadata(&saved) {
            Ok(meta) if meta.is_file() => drop(fs::File::open(&saved)?),
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "backup entry is not a file",
                ));
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
    }
    // Desktop may have had no `config.json` yet when the backup was taken.
    match JsonObject::read_from(&dir.join("config.json")) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

fn same_contents(a: &Path, b: &Path) -> bool {
    matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

/// Deletes backups whose saved sign-in belongs to `account`, so removing an
/// account does not leave its credentials behind in a backup.
pub fn purge_backups_for(root: &Path, account: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if snapshot_account(&dir).ok().flatten().as_deref() == Some(account) {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

pub(crate) fn prune_backups(root: &Path, protected: &[Option<&Path>]) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_ok_and(|ft| ft.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        // Quarantine buckets are pruned on their own; they are not backups.
        .filter(|name| name != "rollback-quarantine")
        .collect();
    names.sort();
    let excess = names.len().saturating_sub(KEEP_BACKUPS);
    names
        .into_iter()
        .map(|name| root.join(name))
        .filter(|dir| !protected.contains(&Some(dir.as_path())))
        .take(excess)
        .for_each(|dir| {
            let _ = fs::remove_dir_all(dir);
        });
}
