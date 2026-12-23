use crate::desktop::{copy_file, create_private_dir_all, write_file_atomic};
use serde::Deserialize;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub(crate) const ARCHIVED_INDEX_NAME: &str = "archived-sessions.idx";

#[derive(Clone, Debug)]
pub struct SessionIndex {
    pub path: PathBuf,
    pub name: String,
    pub cli: String,
    pub activity: i64,
    pub mod_time: SystemTime,
}

impl SessionIndex {
    pub fn newer(&self, other: &Self) -> bool {
        if self.activity != other.activity {
            return self.activity > other.activity;
        }
        self.mod_time > other.mod_time
    }

    pub fn identity(&self) -> String {
        if !self.cli.is_empty() {
            format!("cli:{}", self.cli)
        } else {
            format!("file:{}", self.name)
        }
    }

    pub fn local_id(&self) -> &str {
        self.name
            .strip_prefix("local_")
            .and_then(|s| s.strip_suffix(".json"))
            .unwrap_or(&self.name)
    }
}

#[derive(Deserialize)]
struct RawSessionIndex {
    // Null or fractional values from Desktop must not drop the session from sync.
    #[serde(rename = "cliSessionId", default)]
    cli_session_id: Option<String>,
    #[serde(rename = "lastActivityAt", default)]
    last_activity_at: Option<f64>,
}

pub fn read_session_index(path: &Path) -> io::Result<SessionIndex> {
    let data = fs::read(path)?;
    let value: serde_json::Value =
        serde_json::from_slice(&data).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if !value.is_object() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "session index is not an object",
        ));
    }
    let parsed: RawSessionIndex =
        serde_json::from_value(value).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mod_time = fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_owned();
    Ok(SessionIndex {
        path: path.to_path_buf(),
        name,
        cli: parsed.cli_session_id.unwrap_or_default(),
        activity: parsed.last_activity_at.map_or(0, |v| v as i64),
        mod_time,
    })
}

/// Lists `<root>/<account>/<org>` directories sorted deterministically.
pub fn account_org_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Ok(accounts) = fs::read_dir(root) else {
        return dirs;
    };
    for acct in accounts.flatten() {
        let acct_path = acct.path();
        if !acct_path.is_dir() {
            continue;
        }
        let Ok(orgs) = fs::read_dir(&acct_path) else {
            continue;
        };
        for org in orgs.flatten() {
            let org_path = org.path();
            if org_path.is_dir() {
                dirs.push(org_path);
            }
        }
    }
    dirs.sort();
    dirs
}

/// Copies Claude Code chat entries from every other `<account>/<org>` folder into `target`.
/// Adds missing chats and refreshes older copies while preserving target local IDs and mtimes.
/// Files that cannot be read or copied are left as they are and listed in `failed`.
pub fn sync_sessions(
    root: &Path,
    account: &str,
    org: &str,
    failed: &mut Vec<PathBuf>,
) -> io::Result<usize> {
    let target = root.join(account).join(org);
    let dirs = account_org_dirs(root);

    let mut deleted = HashSet::new();
    let mut all = Vec::new();
    let mut sources = Vec::new();
    let mut targets: HashMap<String, SessionIndex> = HashMap::new();
    let mut protected_targets = HashSet::new();
    let mut by_identity: HashMap<String, String> = HashMap::new();

    for dir in dirs {
        let is_target = dir == target;
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => {
                failed.push(dir.clone());
                if is_target {
                    return Ok(0);
                }
                continue;
            }
        };

        let mut dir_entries: Vec<_> = entries.flatten().collect();
        dir_entries.sort_by_key(|e| e.file_name());

        for entry in dir_entries {
            if entry.file_type().is_ok_and(|ft| ft.is_dir()) {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(ToOwned::to_owned) else {
                continue;
            };
            if let Some(deleted_id) = name.strip_prefix("deleted_") {
                deleted.insert(deleted_id.to_owned());
            } else if name.starts_with("local_") && name.ends_with(".json") {
                let path = entry.path();
                let Ok(idx) = read_session_index(&path) else {
                    failed.push(path);
                    if is_target {
                        protected_targets.insert(name);
                    }
                    continue;
                };
                all.push(idx.clone());
                if is_target {
                    by_identity.insert(idx.identity(), name.clone());
                    targets.insert(name, idx);
                } else {
                    sources.push(idx);
                }
            }
        }
    }

    let mut deleted_cli = HashSet::new();
    for entry in &all {
        if deleted.contains(entry.local_id()) && !entry.cli.is_empty() {
            deleted_cli.insert(entry.cli.clone());
        }
    }

    // Sort newest first so a brand-new account keeps the freshest copy across aliases.
    sources.sort_by(|a, b| {
        if a.newer(b) {
            Ordering::Less
        } else if b.newer(a) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });

    create_private_dir_all(&target)?;
    let mut written = 0usize;

    for source in sources {
        if deleted.contains(source.local_id()) || deleted_cli.contains(&source.cli) {
            continue;
        }
        if protected_targets.contains(&source.name) {
            continue;
        }
        if let Some(existing_name) = by_identity.get(&source.identity())
            && existing_name != &source.name
        {
            continue;
        }
        let existing = targets.get(&source.name).cloned();
        if let Some(ref old) = existing
            && !source.newer(old)
        {
            continue;
        }
        let dst = target.join(&source.name);
        if copy_file(&source.path, &dst).is_err() {
            failed.push(dst);
            continue;
        }
        written += 1;

        if let Some(old) = existing
            && old.cli != source.cli
            && by_identity.get(&old.identity()) == Some(&source.name)
        {
            by_identity.remove(&old.identity());
        }
        by_identity.insert(source.identity(), source.name.clone());
        targets.insert(source.name.clone(), source);
    }

    Ok(written)
}

/// Rewrites `dir/archived-sessions.idx` from its `local_*.json` entries.
pub fn sync_archived_index(dir: &Path) -> io::Result<()> {
    let path = dir.join(ARCHIVED_INDEX_NAME);
    let data = match fs::read(&path) {
        Ok(data) => data,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };
    let mut idx: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&data).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if idx.get("v").and_then(|v| v.as_i64()) != Some(1) {
        return Ok(());
    }
    let old: Vec<String> = match idx.get("archived") {
        Some(list) => serde_json::from_value(list.clone())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
        None => Vec::new(),
    };

    let mut archived = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(ToOwned::to_owned) else {
                continue;
            };
            if !(name.starts_with("local_") && name.ends_with(".json")) {
                continue;
            }
            let stem = name.strip_suffix(".json").unwrap_or(&name).to_owned();
            let parsed = fs::read(entry.path())
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
            match parsed {
                Some(val) => {
                    if val.get("isArchived").and_then(|v| v.as_bool()) == Some(true) {
                        archived.push(stem);
                    }
                }
                None => {
                    if old.contains(&stem) {
                        archived.push(stem);
                    }
                }
            }
        }
    }
    archived.sort();
    if archived == old {
        return Ok(());
    }
    idx.insert(
        "archived".to_owned(),
        serde_json::Value::Array(
            archived
                .into_iter()
                .map(serde_json::Value::String)
                .collect(),
        ),
    );
    let out =
        serde_json::to_vec(&idx).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    write_file_atomic(&path, &out)
}

#[derive(Deserialize, Default)]
struct PriorFields {
    #[serde(rename = "cliSessionId", default)]
    cli_session_id: String,
    #[serde(rename = "priorRemoteCliSessionIds", default)]
    prior_remote: Vec<serde_json::Value>,
    #[serde(rename = "priorCliSessionIds", default)]
    prior: Vec<serde_json::Value>,
    #[serde(rename = "cliSessionIdsLeftSinceAnswer", default)]
    left_since: Vec<serde_json::Value>,
    #[serde(rename = "priorCliSessionLeftAt", default)]
    left_at: HashMap<String, serde_json::Value>,
    #[serde(rename = "lastAssistantCliSessionId", default)]
    last_answered: String,
}

/// Returns prior CLI session IDs recorded in a session index file.
pub fn prior_cli_sessions(path: &Path) -> Vec<String> {
    let Ok(data) = fs::read(path) else {
        return Vec::new();
    };
    let Ok(entry) = serde_json::from_slice::<PriorFields>(&data) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    let mut add = |id: &str| {
        if !id.is_empty() && id != entry.cli_session_id {
            ids.push(id.to_owned());
        }
    };
    for list in [&entry.prior_remote, &entry.prior, &entry.left_since] {
        for val in list {
            if let Some(id) = val.as_str() {
                add(id);
            }
        }
    }
    for id in entry.left_at.keys() {
        add(id);
    }
    add(&entry.last_answered);
    ids.sort();
    ids
}
