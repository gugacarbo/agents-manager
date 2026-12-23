use crate::desktop::{create_private_dir_all, write_file_atomic};
use crate::sessions::{account_org_dirs, prior_cli_sessions, read_session_index};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::ser::PrettyFormatter;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

mod records;
mod runner;
mod tidy;

use records::{imported_ssh_cwds, read_ssh_records, worktree_root};
pub use runner::{SshRunner, SystemSshRunner, is_valid_ssh_host};
pub use tidy::{remove_superseded_ssh_chats, tidy_chats};

const ARCHIVED_AFTER_DAYS: i64 = 7;

pub const SSH_REMOTE_SCRIPT: &str = r#"import glob, json, os
def ancestors(entry, own, found):
    sessions = entry.get("sessions")
    if entry.get("type") != "derived-from" or not isinstance(sessions, list):
        return
    for item in sessions:
        if isinstance(item, dict):
            for key in ("id", "started"):
                value = item.get(key)
                if isinstance(value, str) and value != own and value not in found:
                    found.append(value)
for path in sorted(glob.glob(os.path.expanduser("~/.claude/projects/*/*.jsonl"))):
    info = {"path": path, "session": os.path.basename(path)[:-6]}
    known = info["session"] in KNOWN
    found = []
    try:
        with open(path, encoding="utf-8", errors="replace") as stream:
            for line in stream:
                if known and '"derived-from"' not in line:
                    continue
                try:
                    entry = json.loads(line)
                except ValueError:
                    continue
                if not isinstance(entry, dict):
                    continue
                ancestors(entry, info["session"], found)
                if known:
                    continue
                stamp = entry.get("timestamp")
                if isinstance(stamp, str):
                    info.setdefault("first", stamp)
                    info["last"] = stamp
                for key, field in (("cwd", "cwd"), ("gitBranch", "branch"), ("entrypoint", "entrypoint")):
                    if isinstance(entry.get(key), str):
                        info.setdefault(field, entry[key])
                if entry.get("type") == "custom-title" and isinstance(entry.get("customTitle"), str):
                    info["title"] = entry["customTitle"]
                elif entry.get("type") == "ai-title" and isinstance(entry.get("aiTitle"), str):
                    info.setdefault("aiTitle", entry["aiTitle"])
                message = entry.get("message")
                if isinstance(message, dict) and isinstance(message.get("model"), str):
                    info["model"] = message["model"]
    except OSError:
        continue
    if found:
        info["ancestors"] = found
    if not known and isinstance(info.get("cwd"), str) and not os.path.isdir(info["cwd"]):
        info["stale"] = True
    if known:
        if not found:
            continue
        info = {"path": path, "session": info["session"], "known": True, "ancestors": found}
    print(json.dumps(info))
for session, cwd in sorted(CHECK.items()):
    if isinstance(cwd, str) and cwd and not os.path.isdir(cwd):
        print(json.dumps({"session": session, "cwd": cwd, "known": True, "stale": True}))
"#;

/// Summary of one transcript discovered on an SSH host.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SshChat {
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub session: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub first: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub last: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cwd: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub branch: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entrypoint: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ai_title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub known: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ancestors: Vec<String>,
    /// The chat's working directory no longer exists on the host, so Desktop cannot resume it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub stale: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Deserialize)]
struct SshConfigsFile {
    #[serde(default)]
    configs: Vec<SshConfigHost>,
}

#[derive(Deserialize)]
struct SshConfigHost {
    #[serde(rename = "sshHost", default)]
    ssh_host: String,
}

#[derive(Deserialize)]
struct SessionSshField {
    #[serde(rename = "sshConfig")]
    ssh_config: Option<SshConfigHost>,
}

/// Discovers unique SSH hosts from `user_data/ssh_configs.json` and existing session entries.
pub fn ssh_hosts(user_data: &Path, sessions_root: &Path) -> Vec<String> {
    let mut hosts = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |host: &str| {
        if !is_valid_ssh_host(host) || !seen.insert(host.to_owned()) {
            return;
        }
        hosts.push(host.to_owned());
    };

    if let Ok(data) = fs::read(user_data.join("ssh_configs.json"))
        && let Ok(cfg) = serde_json::from_slice::<SshConfigsFile>(&data)
    {
        for entry in cfg.configs {
            add(&entry.ssh_host);
        }
    }

    for dir in account_org_dirs(sessions_root) {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name();
                let name = name.to_str()?;
                (name.starts_with("local_") && name.ends_with(".json")).then(|| e.path())
            })
            .collect();
        paths.sort();
        for path in paths {
            let Ok(data) = fs::read(&path) else {
                continue;
            };
            if let Ok(parsed) = serde_json::from_slice::<SessionSshField>(&data)
                && let Some(cfg) = parsed.ssh_config
            {
                add(&cfg.ssh_host);
            }
        }
    }
    hosts
}

/// Returns `(known_cli_sessions, deleted_ids_and_cli_sessions)` across all accounts.
pub fn known_ssh_sessions(sessions_root: &Path) -> (HashSet<String>, HashSet<String>) {
    let mut known = HashSet::new();
    let mut deleted = HashSet::new();
    let mut cli_by_local: HashMap<String, String> = HashMap::new();
    let mut deleted_local = Vec::new();

    for dir in account_org_dirs(sessions_root) {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|ft| ft.is_dir()) {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(ToOwned::to_owned) else {
                continue;
            };
            if let Some(local) = name.strip_prefix("deleted_") {
                deleted_local.push(local.to_owned());
            } else if name.starts_with("local_") && name.ends_with(".json") {
                let path = entry.path();
                let Ok(idx) = read_session_index(&path) else {
                    continue;
                };
                for prior_id in prior_cli_sessions(&path) {
                    known.insert(prior_id);
                }
                if !idx.cli.is_empty() {
                    known.insert(idx.cli.clone());
                    cli_by_local.insert(idx.local_id().to_owned(), idx.cli);
                }
            }
        }
    }

    for local in deleted_local {
        if let Some(cli) = cli_by_local.get(&local)
            && !cli.is_empty()
        {
            deleted.insert(cli.clone());
        }
        deleted.insert(local);
    }
    (known, deleted)
}

/// Parses JSON-lines output from `SSH_REMOTE_SCRIPT`.
pub fn parse_ssh_chats(host: &str, output: &[u8]) -> Vec<SshChat> {
    let mut chats = Vec::new();
    for raw_line in output.split(|&b| b == b'\n') {
        let line = raw_line.trim_ascii();
        if line.is_empty() {
            continue;
        }
        if let Ok(mut chat) = serde_json::from_slice::<SshChat>(line) {
            chat.host = host.to_owned();
            chats.push(chat);
        }
    }
    chats
}

/// Scans configured SSH hosts in parallel and returns discovered chats and failed host names.
pub fn fetch_ssh_chats(
    runner: &dyn SshRunner,
    user_data: &Path,
    sessions_root: &Path,
    timeout: Duration,
) -> (Vec<SshChat>, HashSet<String>) {
    let mut failed = HashSet::new();
    let hosts = ssh_hosts(user_data, sessions_root);
    if hosts.is_empty() {
        return (Vec::new(), failed);
    }
    let (known, deleted) = known_ssh_sessions(sessions_root);
    let mut ids: Vec<&String> = known.iter().collect();
    ids.sort();
    let Ok(ids_json) = serde_json::to_string(&ids) else {
        return (Vec::new(), failed);
    };
    let imported_cwds = imported_ssh_cwds(sessions_root);
    let empty = BTreeMap::new();
    let mut stdins = HashMap::new();
    for host in &hosts {
        let check = imported_cwds.get(host).unwrap_or(&empty);
        let Ok(check_json) = serde_json::to_string(check) else {
            return (Vec::new(), failed);
        };
        stdins.insert(
            host.clone(),
            format!("KNOWN = set({ids_json})\nCHECK = {check_json}\n{SSH_REMOTE_SCRIPT}"),
        );
    }
    let per_host_timeout = timeout.min(Duration::from_secs(60));

    let results: Vec<(String, Option<Vec<SshChat>>)> = thread::scope(|scope| {
        let handles: Vec<_> = hosts
            .iter()
            .map(|host| {
                let stdin = stdins.get(host).map(String::as_str).unwrap_or_default();
                scope.spawn(move || {
                    let parsed = runner
                        .run_python(host, stdin, per_host_timeout)
                        .ok()
                        .map(|out| parse_ssh_chats(host, &out));
                    (host.clone(), parsed)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });

    let mut superseded = HashSet::new();
    let mut groups = Vec::with_capacity(results.len());
    for (host, group) in results {
        match group {
            Some(chats) => {
                for chat in &chats {
                    for ancestor in &chat.ancestors {
                        superseded.insert(ancestor.clone());
                    }
                }
                groups.push(chats);
            }
            None => {
                if !host.is_empty() {
                    failed.insert(host);
                }
            }
        }
    }

    let mut seen = HashSet::new();
    let mut chats = Vec::new();
    for group in groups {
        for mut chat in group {
            if chat.stale {
                // Kept so the import skips it and tidy retires any copy already written.
                if !chat.session.is_empty() && seen.insert(chat.session.clone()) {
                    chat.ancestors.clear();
                    chats.push(chat);
                }
                continue;
            }
            if chat.known
                || chat.entrypoint != "claude-desktop"
                || chat.session.is_empty()
                || known.contains(&chat.session)
                || deleted.contains(&chat.session)
                || superseded.contains(&chat.session)
                || !seen.insert(chat.session.clone())
            {
                continue;
            }
            chat.ancestors.clear();
            chats.push(chat);
        }
    }
    chats.sort_by(|a, b| a.session.cmp(&b.session));
    (chats, failed)
}

/// Preserves cached chats for hosts that failed during the latest SSH scan.
pub fn keep_failed_hosts(
    fresh: Vec<SshChat>,
    cached: &[SshChat],
    failed: &HashSet<String>,
) -> Vec<SshChat> {
    let mut seen: HashSet<String> = fresh.iter().map(|c| c.session.clone()).collect();
    let mut merged = fresh;
    for chat in cached {
        if failed.contains(&chat.host) && seen.insert(chat.session.clone()) {
            merged.push(chat.clone());
        }
    }
    merged.sort_by(|a, b| a.session.cmp(&b.session));
    merged
}

pub fn save_ssh_cache(path: &Path, chats: &[SshChat]) -> io::Result<()> {
    let data =
        serde_json::to_vec(chats).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    write_file_atomic(path, &data)
}

pub fn load_ssh_cache(path: &Path) -> io::Result<Vec<SshChat>> {
    let data = match fs::read(path) {
        Ok(data) => data,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    serde_json::from_slice(&data).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn safe_ssh_session(id: &str) -> bool {
    if id.is_empty() || id == "." || id == ".." || id.len() > 128 {
        return false;
    }
    id.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

/// Writes missing SSH chat entries into `sessions_root/<account>/<org>/`.
pub fn write_ssh_chats(
    sessions_root: &Path,
    account: &str,
    org: &str,
    chats: &[SshChat],
    now: DateTime<Utc>,
) -> io::Result<usize> {
    let target = sessions_root.join(account).join(org);
    create_private_dir_all(&target)?;
    let (known, deleted) = known_ssh_sessions(sessions_root);

    // Worktree -> latest activity (ms) already present in the target; native chats always win.
    let mut owned: HashMap<(String, String), f64> = HashMap::new();
    for record in read_ssh_records(&target) {
        if let Some(worktree) = record.worktree {
            let activity = if record.imported {
                record.activity
            } else {
                f64::INFINITY
            };
            let slot = owned
                .entry((record.host, worktree))
                .or_insert(f64::NEG_INFINITY);
            *slot = slot.max(activity);
        }
    }

    let mut candidates: Vec<(&SshChat, DateTime<Utc>, f64)> = Vec::new();
    for chat in chats {
        if chat.stale
            || !safe_ssh_session(&chat.session)
            || known.contains(&chat.session)
            || deleted.contains(&chat.session)
            || chat.cwd.is_empty()
        {
            continue;
        }
        let Ok(first) = DateTime::parse_from_rfc3339(&chat.first) else {
            continue;
        };
        let first = first.with_timezone(&Utc);
        let last = DateTime::parse_from_rfc3339(&chat.last)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or(first);
        candidates.push((chat, first, last.timestamp_millis() as f64));
    }
    // Newest first, so only the latest transcript of one worktree becomes a chat.
    candidates.sort_by(|a, b| {
        b.2.partial_cmp(&a.2)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.0.session.cmp(&a.0.session))
    });

    let mut written = 0usize;
    for (chat, first, last_ms) in candidates {
        if let Some(worktree) = worktree_root(&chat.cwd) {
            let key = (chat.host.clone(), worktree);
            if owned.get(&key).is_some_and(|held| *held >= last_ms) {
                continue;
            }
            owned.insert(key, last_ms);
        }
        let path = target.join(format!("local_{}.json", chat.session));
        if path.exists() {
            continue;
        }
        let record = build_ssh_record(chat, first, now);
        let mut data = Vec::new();
        let formatter = PrettyFormatter::with_indent(b"\t");
        let mut ser = serde_json::Serializer::with_formatter(&mut data, formatter);
        record
            .serialize(&mut ser)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        write_file_atomic(&path, &data)?;
        written += 1;
    }
    Ok(written)
}

fn build_ssh_record(chat: &SshChat, first: DateTime<Utc>, now: DateTime<Utc>) -> serde_json::Value {
    let created = first.timestamp_millis();
    let last = DateTime::parse_from_rfc3339(&chat.last)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or(first);
    let (title, title_source) = if !chat.title.is_empty() {
        (chat.title.clone(), "user")
    } else if !chat.ai_title.is_empty() {
        (chat.ai_title.clone(), "auto")
    } else {
        let short: String = chat.session.chars().take(8).collect();
        (format!("SSH chat {short}"), "auto")
    };
    let is_archived = now.signed_duration_since(last) > ChronoDuration::days(ARCHIVED_AFTER_DAYS);

    let mut map = serde_json::Map::new();
    map.insert(
        "sessionId".to_owned(),
        serde_json::Value::String(format!("local_{}", chat.session)),
    );
    map.insert(
        "cliSessionId".to_owned(),
        serde_json::Value::String(chat.session.clone()),
    );
    map.insert(
        "cwd".to_owned(),
        serde_json::Value::String(chat.cwd.clone()),
    );
    map.insert(
        "originCwd".to_owned(),
        serde_json::Value::String(chat.cwd.clone()),
    );
    map.insert("createdAt".to_owned(), serde_json::json!(created));
    map.insert(
        "lastActivityAt".to_owned(),
        serde_json::json!(last.timestamp_millis()),
    );
    map.insert("title".to_owned(), serde_json::Value::String(title));
    map.insert(
        "titleSource".to_owned(),
        serde_json::Value::String(title_source.to_owned()),
    );
    map.insert(
        "isArchived".to_owned(),
        serde_json::Value::Bool(is_archived),
    );
    map.insert(
        "sshConfig".to_owned(),
        serde_json::json!({ "sshHost": chat.host }),
    );
    map.insert(
        "sshRemoteTranscriptPath".to_owned(),
        serde_json::Value::String(chat.path.clone()),
    );

    const WORKTREE_MARKER: &str = "/.claude/worktrees/";
    if let Some(idx) = chat.cwd.rfind(WORKTREE_MARKER) {
        let name = &chat.cwd[idx + WORKTREE_MARKER.len()..];
        if !name.is_empty() && !name.contains('/') {
            map.insert(
                "originCwd".to_owned(),
                serde_json::Value::String(chat.cwd[..idx].to_owned()),
            );
            map.insert(
                "worktreePath".to_owned(),
                serde_json::Value::String(chat.cwd.clone()),
            );
            map.insert(
                "worktreeName".to_owned(),
                serde_json::Value::String(name.to_owned()),
            );
        }
    }
    if !chat.branch.is_empty() {
        map.insert(
            "branch".to_owned(),
            serde_json::Value::String(chat.branch.clone()),
        );
    }
    if !chat.model.is_empty() && !chat.model.starts_with('<') {
        map.insert(
            "model".to_owned(),
            serde_json::Value::String(chat.model.clone()),
        );
    }
    serde_json::Value::Object(map)
}
