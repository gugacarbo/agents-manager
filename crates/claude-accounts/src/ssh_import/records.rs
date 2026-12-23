//! The `local_*.json` entries that point at SSH hosts.

use super::SshConfigHost;
use crate::sessions::account_org_dirs;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

/// One `local_*.json` entry that points at an SSH host.
pub(super) struct SshRecord {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) cli: String,
    pub(super) host: String,
    pub(super) cwd: String,
    pub(super) worktree: Option<String>,
    pub(super) activity: f64,
    /// Written by the SSH import (`local_<cli>.json`) rather than created natively by Desktop.
    pub(super) imported: bool,
}

#[derive(Deserialize)]
pub(super) struct SshRecordFields {
    #[serde(rename = "cliSessionId", default)]
    cli: String,
    #[serde(default)]
    cwd: String,
    #[serde(rename = "worktreePath", default)]
    worktree_path: String,
    #[serde(rename = "lastActivityAt", default)]
    last_activity: Option<serde_json::Value>,
    #[serde(rename = "sshConfig")]
    ssh_config: Option<SshConfigHost>,
}

pub(super) const WORKTREES_MARKER: &str = "/.claude/worktrees/";

/// Returns the `<repo>/.claude/worktrees/<name>` prefix of `path`, if it lies inside one.
pub(super) fn worktree_root(path: &str) -> Option<String> {
    let idx = path.rfind(WORKTREES_MARKER)?;
    let start = idx + WORKTREES_MARKER.len();
    let rest = &path[start..];
    let len = rest.find('/').unwrap_or(rest.len());
    (len > 0).then(|| path[..start + len].to_owned())
}

pub(super) fn session_entry_paths(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| !e.file_type().is_ok_and(|ft| ft.is_dir()))
        .filter_map(|e| {
            let name = e.file_name();
            let name = name.to_str()?;
            (name.starts_with("local_") && name.ends_with(".json")).then(|| e.path())
        })
        .collect();
    paths.sort();
    paths
}

pub(super) fn read_ssh_record(path: &Path) -> Option<SshRecord> {
    let data = fs::read(path).ok()?;
    let fields: SshRecordFields = serde_json::from_slice(&data).ok()?;
    let host = fields.ssh_config?.ssh_host;
    let name = path.file_name()?.to_str()?.to_owned();
    let local_id = name.strip_prefix("local_")?.strip_suffix(".json")?;
    let imported = !fields.cli.is_empty() && local_id == fields.cli;
    let worktree = if fields.worktree_path.is_empty() {
        worktree_root(&fields.cwd)
    } else {
        worktree_root(&fields.worktree_path)
            .or_else(|| Some(fields.worktree_path.trim_end_matches('/').to_owned()))
    };
    let activity = fields
        .last_activity
        .and_then(|v| v.as_f64())
        .unwrap_or_default();
    Some(SshRecord {
        path: path.to_path_buf(),
        name,
        cli: fields.cli,
        host,
        cwd: fields.cwd,
        worktree,
        activity,
        imported,
    })
}

pub(super) fn read_ssh_records(dir: &Path) -> Vec<SshRecord> {
    session_entry_paths(dir)
        .iter()
        .filter_map(|path| read_ssh_record(path))
        .collect()
}

/// Maps each SSH host to the `{cli_session: cwd}` of imported chats, so the remote scan can
/// report the ones whose working directory is gone.
pub(super) fn imported_ssh_cwds(sessions_root: &Path) -> HashMap<String, BTreeMap<String, String>> {
    let mut out: HashMap<String, BTreeMap<String, String>> = HashMap::new();
    for dir in account_org_dirs(sessions_root) {
        for record in read_ssh_records(&dir) {
            if record.imported && !record.cwd.is_empty() {
                out.entry(record.host)
                    .or_default()
                    .insert(record.cli, record.cwd);
            }
        }
    }
    out
}

/// True when `a` should be kept over `b` among imported chats sharing one worktree.
pub(super) fn newer_record(a: &SshRecord, b: &SshRecord) -> bool {
    match a.activity.partial_cmp(&b.activity) {
        Some(std::cmp::Ordering::Greater) => true,
        Some(std::cmp::Ordering::Less) => false,
        _ => a.name > b.name,
    }
}
