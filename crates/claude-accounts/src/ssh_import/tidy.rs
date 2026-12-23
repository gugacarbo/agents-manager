//! Retiring superseded SSH-imported chats. Entries are moved, never deleted.

use super::SshChat;
use super::records::{newer_record, read_ssh_records, session_entry_paths};
use crate::desktop::{create_private_dir_all, write_file_atomic};
use crate::sessions::{
    ARCHIVED_INDEX_NAME, account_org_dirs, prior_cli_sessions, sync_archived_index,
};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn move_to_backup(sessions_root: &Path, backup_dir: &Path, path: &Path) -> io::Result<()> {
    let rel = path
        .strip_prefix(sessions_root)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let dst = unused_path(backup_dir.join(rel));
    if let Some(parent) = dst.parent() {
        create_private_dir_all(parent)?;
    }
    if let Err(err) = fs::rename(path, &dst) {
        let data = fs::read(path)?;
        write_file_atomic(&dst, &data)?;
        fs::remove_file(path).map_err(|_| err)?;
    }
    Ok(())
}

/// `path`, or the first numbered sibling not holding an earlier retired chat.
fn unused_path(path: PathBuf) -> PathBuf {
    let mut candidate = path.clone();
    let mut number = 1u32;
    while candidate.symlink_metadata().is_ok() {
        let mut name = path.clone().into_os_string();
        name.push(format!(".{number}"));
        candidate = PathBuf::from(name);
        number += 1;
    }
    candidate
}

/// Moves SSH-imported session entries that duplicate or cannot resume another chat into
/// `backup_dir` (preserving `<account>/<org>/` structure). Returns modified folders.
///
/// An imported entry (`local_<cli>.json` with `sshConfig`) is removed when:
/// - another chat lists its CLI session as a prior one;
/// - a native Desktop chat, or a more recent imported one, in the same folder uses the same
///   remote worktree (the same Desktop chat seen through several transcripts);
/// - the latest scan of its host reported its working directory as gone (`stale`).
///
/// Native Desktop entries are never touched. An entry that cannot be moved stays in place
/// and is listed in `failed`.
pub fn remove_superseded_ssh_chats(
    sessions_root: &Path,
    backup_dir: &Path,
    stale: &[SshChat],
    failed: &mut Vec<PathBuf>,
) -> Vec<PathBuf> {
    let dirs = account_org_dirs(sessions_root);

    let mut prior = HashSet::new();
    for dir in &dirs {
        for path in session_entry_paths(dir) {
            for id in prior_cli_sessions(&path) {
                prior.insert(id);
            }
        }
    }
    let stale: HashSet<(&str, &str)> = stale
        .iter()
        .filter(|chat| chat.stale)
        .map(|chat| (chat.host.as_str(), chat.session.as_str()))
        .collect();

    let mut changed = Vec::new();
    for dir in dirs {
        let records = read_ssh_records(&dir);
        let mut moved_any = false;
        for record in &records {
            if !record.imported {
                continue;
            }
            let duplicate = record.worktree.as_ref().is_some_and(|worktree| {
                records.iter().any(|other| {
                    other.name != record.name
                        && other.host == record.host
                        && other.worktree.as_ref() == Some(worktree)
                        && (!other.imported || newer_record(other, record))
                })
            });
            let is_stale = stale.contains(&(record.host.as_str(), record.cli.as_str()));
            if !(prior.contains(&record.cli) || duplicate || is_stale) {
                continue;
            }
            if move_to_backup(sessions_root, backup_dir, &record.path).is_err() {
                failed.push(record.path.clone());
                continue;
            }
            moved_any = true;
        }
        if moved_any {
            changed.push(dir);
        }
    }
    changed
}

/// Moves superseded SSH chats out and syncs `archived-sessions.idx` for affected directories.
/// Chats and indexes that cannot be updated are listed in `failed`.
pub fn tidy_chats(
    sessions_root: &Path,
    superseded_dir: &Path,
    account: &str,
    org: &str,
    stale: &[SshChat],
    failed: &mut Vec<PathBuf>,
) {
    let mut dirs = remove_superseded_ssh_chats(sessions_root, superseded_dir, stale, failed);
    dirs.push(sessions_root.join(account).join(org));
    dirs.sort();
    dirs.dedup();
    for dir in dirs {
        if sync_archived_index(&dir).is_err() {
            failed.push(dir.join(ARCHIVED_INDEX_NAME));
        }
    }
}
