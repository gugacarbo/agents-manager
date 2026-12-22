use crate::{config::detect_secrets, domain::*, error::CoreError, structured};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItemMeta {
    id: String,
    category: ConfigCategory,
    #[serde(default)]
    agent: Option<AgentKind>,
    name: String,
    source_path: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Link {
    item_id: String,
    target_path: String,
    agent: AgentKind,
    scope: ConfigScope,
    project_id: Option<String>,
    #[serde(default)]
    ssh_env_id: Option<String>,
    strategy: SyncStrategy,
    #[serde(default)]
    source_path: String,
    #[serde(default)]
    skill: bool,
    last_synced_sha256: String,
    synced_at: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalLibraryItem {
    pub id: String,
    pub category: ConfigCategory,
    pub agent: Option<AgentKind>,
    pub name: String,
    pub source_path: String,
    pub has_literal_secrets: bool,
}
fn io(message: impl Into<String>) -> CoreError {
    CoreError::IoError {
        message: message.into(),
    }
}
fn not_found(id: &str) -> CoreError {
    CoreError::NotFound { target: id.into() }
}
fn category_name(c: ConfigCategory) -> &'static str {
    match c {
        ConfigCategory::Mcps => "mcps",
        ConfigCategory::Skills => "skills",
        ConfigCategory::Rules => "rules",
        ConfigCategory::Settings => "settings",
    }
}
fn agent_from_slug(s: &str) -> Option<AgentKind> {
    match s {
        "claude-code" => Some(AgentKind::ClaudeCode),
        "codex" => Some(AgentKind::Codex),
        "antigravity" => Some(AgentKind::Antigravity),
        _ => None,
    }
}
fn item_id_for(c: ConfigCategory, agent: Option<AgentKind>, s: &str) -> String {
    match (c, agent) {
        (ConfigCategory::Settings, Some(a)) => format!("settings--{}--{s}", agent_key(a)),
        _ => format!("{}--{s}", category_name(c)),
    }
}
fn is_toml_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
}
fn is_ext(path: &Path, ext: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}
fn slug(name: &str) -> Result<String, CoreError> {
    let s = name
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        return Err(io("name must contain a letter or digit"));
    }
    Ok(s)
}
fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<Vec<T>, CoreError> {
    match fs::read(p) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}
fn atomic(p: &Path, bytes: &[u8]) -> Result<(), CoreError> {
    let parent = p.parent().ok_or_else(|| io("missing parent"))?;
    fs::create_dir_all(parent)?;
    let mut f = tempfile::NamedTempFile::new_in(parent)?;
    f.write_all(bytes)?;
    f.as_file().sync_all()?;
    f.persist(p).map_err(|e| CoreError::from(e.error))?;
    Ok(())
}
fn write_json<T: Serialize>(p: &Path, v: &T) -> Result<(), CoreError> {
    atomic(p, &serde_json::to_vec_pretty(v)?)
}
fn raw_index(dir: &Path) -> Result<Vec<ItemMeta>, CoreError> {
    read_json(&dir.join("index.json"))
}
fn sorted_dir_entries(dir: &Path) -> Result<Vec<fs::DirEntry>, CoreError> {
    let iter = match fs::read_dir(dir) {
        Ok(iter) => iter,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    };
    let mut entries = iter.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    Ok(entries)
}
fn push_disk_file_meta(
    out: &mut BTreeMap<String, ItemMeta>,
    path: &Path,
    category: ConfigCategory,
    agent: Option<AgentKind>,
) {
    let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
        return;
    };
    let Ok(s) = slug(&stem) else {
        return;
    };
    let id = item_id_for(category, agent, &s);
    let candidate = ItemMeta {
        id: id.clone(),
        category,
        agent,
        name: stem,
        source_path: path.to_string_lossy().into_owned(),
    };
    match out.get(&id) {
        Some(existing) if !is_toml_path(Path::new(&existing.source_path)) => {}
        _ => {
            out.insert(id, candidate);
        }
    }
}
fn scan_disk_items(source_dir: &Path) -> Result<BTreeMap<String, ItemMeta>, CoreError> {
    let mut discovered = BTreeMap::new();
    for entry in sorted_dir_entries(&source_dir.join("mcps"))? {
        let ty = entry.file_type()?;
        let path = entry.path();
        if !ty.is_symlink() && ty.is_file() && is_ext(&path, "json") {
            push_disk_file_meta(&mut discovered, &path, ConfigCategory::Mcps, None);
        }
    }
    for entry in sorted_dir_entries(&source_dir.join("rules"))? {
        let ty = entry.file_type()?;
        let path = entry.path();
        if !ty.is_symlink() && ty.is_file() && is_ext(&path, "md") {
            push_disk_file_meta(&mut discovered, &path, ConfigCategory::Rules, None);
        }
    }
    for entry in sorted_dir_entries(&source_dir.join("skills"))? {
        let ty = entry.file_type()?;
        let dir = entry.path();
        if ty.is_symlink() || !ty.is_dir() {
            continue;
        }
        let skill_md = dir.join("SKILL.md");
        if !fs::metadata(&skill_md).is_ok_and(|m| m.is_file()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(s) = slug(&name) else {
            continue;
        };
        let id = item_id_for(ConfigCategory::Skills, None, &s);
        discovered.entry(id.clone()).or_insert_with(|| ItemMeta {
            id,
            category: ConfigCategory::Skills,
            agent: None,
            name,
            source_path: skill_md.to_string_lossy().into_owned(),
        });
    }
    for entry in sorted_dir_entries(&source_dir.join("settings"))? {
        let ty = entry.file_type()?;
        let path = entry.path();
        if ty.is_symlink() {
            continue;
        }
        if ty.is_file() && is_ext(&path, "json") {
            push_disk_file_meta(&mut discovered, &path, ConfigCategory::Settings, None);
        } else if ty.is_dir() {
            let dir_name = entry.file_name().to_string_lossy().into_owned();
            let Some(agent) = agent_from_slug(&dir_name) else {
                continue;
            };
            for sub in sorted_dir_entries(&path)? {
                let sub_ty = sub.file_type()?;
                let sub_path = sub.path();
                if !sub_ty.is_symlink()
                    && sub_ty.is_file()
                    && (is_ext(&sub_path, "json") || is_ext(&sub_path, "toml"))
                {
                    push_disk_file_meta(
                        &mut discovered,
                        &sub_path,
                        ConfigCategory::Settings,
                        Some(agent),
                    );
                }
            }
        }
    }
    Ok(discovered)
}
fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir => out.push(Path::new("/")),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(part) => out.push(part),
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
        }
    }
    out
}
fn path_contained_in(root: &Path, candidate: &Path) -> bool {
    if candidate.as_os_str().is_empty() {
        return false;
    }
    let root_abs = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(root))
            .unwrap_or_else(|_| root.to_path_buf())
    };
    let cand_abs = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root_abs.join(candidate)
    };
    let cand_norm = normalize_lexical(&cand_abs);
    let root_norm = normalize_lexical(&root_abs);
    if !cand_norm.starts_with(&root_norm) {
        return false;
    }
    let root_canon = fs::canonicalize(&root_norm).unwrap_or(root_norm);
    // The leaf may not exist yet (save creates it): canonicalize the nearest
    // existing ancestor and append the remaining components, so a symlinked
    // parent escaping the root is still detected.
    let mut ancestor = cand_norm.as_path();
    loop {
        if let Ok(canon) = fs::canonicalize(ancestor) {
            let suffix = cand_norm.strip_prefix(ancestor).unwrap_or(Path::new(""));
            return canon.join(suffix).starts_with(&root_canon);
        }
        match ancestor.parent() {
            Some(parent) => ancestor = parent,
            None => return false,
        }
    }
}
fn ensure_contained(root: &Path, candidate: &Path) -> Result<(), CoreError> {
    if path_contained_in(root, candidate) {
        Ok(())
    } else {
        Err(CoreError::PathNotAllowed {
            path: candidate.display().to_string(),
        })
    }
}
fn slug_from_item_id(id: &str, category: ConfigCategory) -> Option<String> {
    let rest = id.strip_prefix(&format!("{}--", category_name(category)))?;
    let slug_part = if category == ConfigCategory::Settings {
        rest.split_once("--").map(|(_, slug)| slug).unwrap_or(rest)
    } else {
        rest
    };
    slug(slug_part).ok()
}
fn metas(source_dir: &Path) -> Result<Vec<ItemMeta>, CoreError> {
    let index_entries = raw_index(source_dir)?;
    let mut disk_map = scan_disk_items(source_dir)?;
    let mut seen = HashSet::new();
    let mut merged = Vec::with_capacity(index_entries.len() + disk_map.len());
    for mut idx in index_entries {
        if !seen.insert(idx.id.clone()) {
            continue;
        }
        if let Some(disk_meta) = disk_map.remove(&idx.id) {
            idx.source_path = disk_meta.source_path;
            if idx.agent.is_none() {
                idx.agent = disk_meta.agent;
            }
        } else if !path_contained_in(source_dir, Path::new(&idx.source_path)) {
            let derived_slug =
                slug_from_item_id(&idx.id, idx.category).or_else(|| slug(&idx.name).ok());
            if let Some(item_slug) = derived_slug {
                idx.source_path = path_for(source_dir, idx.category, idx.agent, &item_slug)
                    .to_string_lossy()
                    .into_owned();
            }
        }
        merged.push(idx);
    }
    for (_, disk_meta) in disk_map {
        merged.push(disk_meta);
    }
    Ok(merged)
}
/// Quarantines a corrupt `sync-state.json` by renaming it aside with a
/// dated suffix and logs the warning, so a single corrupt state file
/// never locks the whole catalog: reads restart from an empty link set.
///
/// The file is re-read right before the rename and moved only when its
/// bytes are still exactly the ones that failed to parse (`failed_bytes`):
/// a concurrent instance that rewrote a valid state in between must not
/// lose it to an unconditional rename. Returns `Ok(None)` when the bytes
/// changed (or the file vanished) so the caller re-reads instead of
/// starting empty. A rename failure is propagated as an error rather
/// than silently restarting from an empty link set over corrupt bytes.
fn quarantine_corrupt_sync_state(
    state_dir: &Path,
    parse_error: &str,
    failed_bytes: &[u8],
) -> Result<Option<PathBuf>, CoreError> {
    let path = state_dir.join("sync-state.json");
    match fs::read(&path) {
        Ok(current) if current.as_slice() != failed_bytes => {
            eprintln!(
                "warning: sync-state.json in {} changed since the corrupt read ({parse_error}); preserving the current file instead of quarantining it",
                state_dir.display()
            );
            return Ok(None);
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let quarantine = state_dir.join(format!("sync-state.json.quarantine-{stamp}.bak"));
    fs::rename(&path, &quarantine)?;
    eprintln!(
        "warning: sync-state.json in {} is corrupt ({parse_error}); quarantined to {} and starting from an empty link set",
        state_dir.display(),
        quarantine.display()
    );
    Ok(Some(quarantine))
}

fn links(state_dir: &Path) -> Result<Vec<Link>, CoreError> {
    let path = state_dir.join("sync-state.json");
    // Bounded retries: when the bytes changed between the failed parse
    // and the quarantine re-read, loop around and parse the current
    // contents (a valid rewrite is preserved and returned).
    for _ in 0..3 {
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e.into()),
        };
        match serde_json::from_slice::<Vec<Link>>(&bytes) {
            Ok(parsed) => return Ok(parsed),
            Err(err) => match quarantine_corrupt_sync_state(state_dir, &err.to_string(), &bytes)? {
                Some(_quarantine) => return Ok(vec![]),
                None => continue,
            },
        }
    }
    Err(io(
        "sync-state.json kept changing while quarantining its corrupt contents",
    ))
}

/// Cross-process guards for the library state files. Acquired in a
/// fixed order (index first, then sync-state) by every mutating
/// read-modify-write entry point so two app instances cannot lose
/// updates; when source and state share a directory the index lock
/// and the state lock are distinct files but guard distinct files.
struct LibraryStateLocks {
    _guards: Vec<crate::projects::RegistryGuard>,
}

fn acquire_library_locks(
    source_dir: Option<&Path>,
    state_dir: &Path,
) -> Result<LibraryStateLocks, CoreError> {
    let mut guards = Vec::new();
    if let Some(source_dir) = source_dir {
        let index_file = source_dir.join("index.json");
        let state_file = state_dir.join("sync-state.json");
        if index_file != state_file {
            guards.push(crate::projects::acquire_file_lock(&index_file)?);
        }
    }
    guards.push(crate::projects::acquire_file_lock(
        &state_dir.join("sync-state.json"),
    )?);
    Ok(LibraryStateLocks { _guards: guards })
}
fn get(source_dir: &Path, id: &str) -> Result<ItemMeta, CoreError> {
    metas(source_dir)?
        .into_iter()
        .find(|x| x.id == id)
        .ok_or_else(|| not_found(id))
}
pub fn load_source_config(
    state_dir: &Path,
    default_local_dir: &Path,
) -> Result<LibrarySourceConfig, CoreError> {
    let path = state_dir.join("library-source.json");
    match fs::read(&path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(LibrarySourceConfig {
            kind: LibrarySourceKind::Local,
            local_path: Some(default_local_dir.to_string_lossy().into_owned()),
            ssh_env_id: None,
            remote_path: None,
        }),
        Err(e) => Err(e.into()),
    }
}
pub fn save_source_config(
    state_dir: &Path,
    config: &LibrarySourceConfig,
) -> Result<LibrarySourceConfig, CoreError> {
    let normalized = match config.kind {
        LibrarySourceKind::Local => {
            let raw = config.local_path.as_deref().map(str::trim).unwrap_or("");
            let path = Path::new(raw);
            if raw.is_empty()
                || raw.contains('\0')
                || !path.is_absolute()
                || raw.split(['/', '\\']).any(|seg| seg == "..")
                || path.components().any(|c| matches!(c, Component::ParentDir))
            {
                return Err(CoreError::InvalidPath {
                    path: raw.to_owned(),
                });
            }
            LibrarySourceConfig {
                kind: LibrarySourceKind::Local,
                local_path: Some(raw.to_owned()),
                ssh_env_id: None,
                remote_path: None,
            }
        }
        LibrarySourceKind::Ssh => {
            let env_id = config.ssh_env_id.as_deref().map(str::trim).unwrap_or("");
            if env_id.is_empty() || env_id.contains('\0') {
                return Err(io("ssh_env_id is required"));
            }
            let remote = config.remote_path.as_deref().map(str::trim).unwrap_or("");
            if remote.is_empty()
                || remote.contains('\0')
                || remote.contains('\\')
                || (remote.starts_with('~') && remote != "~" && !remote.starts_with("~/"))
                || remote.split('/').any(|seg| seg == "." || seg == "..")
            {
                return Err(CoreError::InvalidPath {
                    path: remote.to_owned(),
                });
            }
            LibrarySourceConfig {
                kind: LibrarySourceKind::Ssh,
                local_path: None,
                ssh_env_id: Some(env_id.to_owned()),
                remote_path: Some(remote.to_owned()),
            }
        }
    };
    write_json(&state_dir.join("library-source.json"), &normalized)?;
    Ok(normalized)
}
fn hash(s: &[u8]) -> String {
    format!("{:x}", Sha256::digest(s))
}
pub fn content_sha256(bytes: &[u8]) -> String {
    hash(bytes)
}
fn target_hash(path: &Path, skill: bool) -> Result<Option<String>, CoreError> {
    if skill {
        let folder = path.parent().ok_or_else(|| io("missing skill target"))?;
        let real = match fs::canonicalize(folder) {
            Ok(p) => p,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut digest = Sha256::new();
        fingerprint_path(&real, &mut digest, true)?;
        Ok(Some(format!("{:x}", digest.finalize())))
    } else {
        match fs::read(path) {
            Ok(bytes) => Ok(Some(hash(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}
fn status(link: &Link) -> SyncTargetStatus {
    if link.ssh_env_id.is_some() {
        return SyncTargetStatus::Unknown;
    }
    let p = Path::new(&link.target_path);
    if (fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
        || p.parent()
            .is_some_and(|p| fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())))
        && !p.exists()
    {
        return SyncTargetStatus::BrokenSymlink;
    }
    match target_hash(p, link.skill) {
        Ok(Some(digest)) if digest == link.last_synced_sha256 => SyncTargetStatus::InSync,
        Ok(Some(_)) => SyncTargetStatus::Drifted,
        Ok(None) => SyncTargetStatus::NotLinked,
        Err(_) => SyncTargetStatus::Drifted,
    }
}
fn link_to_sync_target(l: &Link) -> SyncTarget {
    SyncTarget {
        agent: l.agent,
        scope: l.scope,
        project_id: l.project_id.clone(),
        ssh_env_id: l.ssh_env_id.clone(),
        path: l.target_path.clone(),
        status: status(l),
        strategy: Some(l.strategy),
    }
}
pub fn list_state_targets(state_dir: &Path, item_id: &str) -> Result<Vec<SyncTarget>, CoreError> {
    let all = links(state_dir)?;
    Ok(all
        .iter()
        .filter(|l| l.item_id == item_id)
        .map(link_to_sync_target)
        .collect())
}
pub fn list_state_targets_for_ssh(
    state_dir: &Path,
    item_id: &str,
    ssh_env_id: &str,
) -> Result<Vec<SyncTarget>, CoreError> {
    let all = links(state_dir)?;
    Ok(all
        .iter()
        .filter(|l| l.item_id == item_id && l.ssh_env_id.as_deref() == Some(ssh_env_id))
        .map(link_to_sync_target)
        .collect())
}
pub fn list_items_from_external(
    entries: &[ExternalLibraryItem],
    state_dir: &Path,
) -> Result<Vec<LibraryItem>, CoreError> {
    let all = links(state_dir)?;
    Ok(entries
        .iter()
        .map(|entry| LibraryItem {
            id: entry.id.clone(),
            category: entry.category,
            agent: entry.agent,
            name: entry.name.clone(),
            source_path: entry.source_path.clone(),
            has_literal_secrets: entry.has_literal_secrets,
            targets: all
                .iter()
                .filter(|l| l.item_id == entry.id && l.ssh_env_id.is_some())
                .map(link_to_sync_target)
                .collect(),
            source_missing: false,
        })
        .collect())
}
pub fn list_items_from_external_scoped(
    entries: &[ExternalLibraryItem],
    state_dir: &Path,
    ssh_env_id: &str,
) -> Result<Vec<LibraryItem>, CoreError> {
    let all = links(state_dir)?;
    Ok(entries
        .iter()
        .map(|entry| LibraryItem {
            id: entry.id.clone(),
            category: entry.category,
            agent: entry.agent,
            name: entry.name.clone(),
            source_path: entry.source_path.clone(),
            has_literal_secrets: entry.has_literal_secrets,
            targets: all
                .iter()
                .filter(|l| l.item_id == entry.id && l.ssh_env_id.as_deref() == Some(ssh_env_id))
                .map(link_to_sync_target)
                .collect(),
            source_missing: false,
        })
        .collect())
}
fn skill_has_secrets(path: &Path, skill_root: bool) -> Result<bool, CoreError> {
    let mut found = false;
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            // A symlinked SKILL.md resolving to a file is a valid main file,
            // not an auxiliary symlink.
            let is_main_skill = skill_root
                && entry.file_name() == "SKILL.md"
                && fs::metadata(entry.path()).is_ok_and(|m| m.is_file());
            if !is_main_skill {
                return Err(io("skill auxiliary symlinks are not supported"));
            }
            if let Ok(text) = fs::read_to_string(entry.path()) {
                found |= !detect_secrets(&text).is_empty();
            }
            continue;
        }
        if ty.is_dir() {
            found |= skill_has_secrets(&entry.path(), false)?;
        } else if ty.is_file() {
            match fs::read_to_string(entry.path()) {
                Ok(text) => found |= !detect_secrets(&text).is_empty(),
                Err(e) if e.kind() == std::io::ErrorKind::InvalidData => (),
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(found)
}
fn item(_dir: &Path, meta: &ItemMeta, all: &[Link]) -> Result<LibraryItem, CoreError> {
    let source_missing = !fs::metadata(&meta.source_path).is_ok_and(|metadata| metadata.is_file());
    let content = match fs::read_to_string(&meta.source_path) {
        Ok(raw) => {
            if meta.category == ConfigCategory::Settings
                && is_toml_path(Path::new(&meta.source_path))
            {
                normalize_settings_content(&raw, ConfigFormat::Toml).unwrap_or(raw)
            } else {
                raw
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let has_literal_secrets = if meta.category == ConfigCategory::Skills {
        let parent = Path::new(&meta.source_path)
            .parent()
            .ok_or_else(|| io("missing skill directory"))?;
        if parent.exists() {
            skill_has_secrets(parent, true)?
        } else {
            false
        }
    } else {
        !detect_secrets(&content).is_empty()
    };
    Ok(LibraryItem {
        id: meta.id.clone(),
        category: meta.category,
        agent: meta.agent,
        name: meta.name.clone(),
        source_path: meta.source_path.clone(),
        has_literal_secrets,
        targets: all
            .iter()
            .filter(|l| l.item_id == meta.id && l.ssh_env_id.is_none())
            .map(link_to_sync_target)
            .collect(),
        source_missing,
    })
}
fn read_item_source_content(meta: &ItemMeta) -> Result<String, CoreError> {
    let raw = fs::read_to_string(&meta.source_path)?;
    if meta.category == ConfigCategory::Settings && is_toml_path(Path::new(&meta.source_path)) {
        normalize_settings_content(&raw, ConfigFormat::Toml)
    } else {
        Ok(raw)
    }
}
pub fn list_items_with_state(
    source_dir: &Path,
    state_dir: &Path,
) -> Result<Vec<LibraryItem>, CoreError> {
    let links = links(state_dir)?;
    // Ghost items (source file missing) stay listed, flagged via
    // `source_missing`, so the UI can offer deletion instead of losing track
    // of them. They remain excluded from sync/preview (source reads fail).
    metas(source_dir)?
        .iter()
        .map(|m| item(source_dir, m, &links))
        .collect()
}
pub fn list_items(dir: &Path) -> Result<Vec<LibraryItem>, CoreError> {
    list_items_with_state(dir, dir)
}
pub fn read_item_with_state(
    source_dir: &Path,
    _state_dir: &Path,
    id: &str,
) -> Result<LibraryItemContent, CoreError> {
    let meta = get(source_dir, id)?;
    let content = read_item_source_content(&meta)?;
    let secret_spans = detect_secrets(&content);
    Ok(LibraryItemContent {
        content,
        secret_spans,
    })
}
pub fn read_item(dir: &Path, id: &str) -> Result<LibraryItemContent, CoreError> {
    read_item_with_state(dir, dir, id)
}
fn path_for(dir: &Path, c: ConfigCategory, agent: Option<AgentKind>, s: &str) -> PathBuf {
    match (c, agent) {
        (ConfigCategory::Skills, _) => dir.join("skills").join(s).join("SKILL.md"),
        (ConfigCategory::Rules, _) => dir.join("rules").join(format!("{s}.md")),
        (ConfigCategory::Settings, Some(a)) => dir
            .join("settings")
            .join(agent_key(a))
            .join(format!("{s}.json")),
        _ => dir.join(category_name(c)).join(format!("{s}.json")),
    }
}
pub fn save_item_with_state(
    source_dir: &Path,
    state_dir: &Path,
    request: &SaveLibraryItemRequest,
) -> Result<LibraryItem, CoreError> {
    let _locks = acquire_library_locks(Some(source_dir), state_dir)?;
    if !detect_secrets(&request.content).is_empty() && request.confirm_literal_secrets != Some(true)
    {
        return Err(CoreError::SecretConfirmationRequired);
    }
    let parsed_json = if matches!(
        request.category,
        ConfigCategory::Mcps | ConfigCategory::Settings
    ) {
        let value: serde_json::Value =
            serde_json::from_str(&request.content).map_err(|e| CoreError::SyntaxError {
                message: e.to_string(),
            })?;
        if !value.is_object() {
            return Err(io("library JSON must be an object"));
        }
        Some(value)
    } else {
        None
    };
    let merged = metas(source_dir)?;
    let mut index = raw_index(source_dir)?;
    let meta = if let Some(id) = &request.item_id {
        let mut m = merged
            .iter()
            .find(|m| &m.id == id)
            .cloned()
            .ok_or_else(|| not_found(id))?;
        if m.category != request.category {
            return Err(io("cannot change item category"));
        }
        if m.category == ConfigCategory::Settings
            && request.agent.is_some()
            && request.agent != m.agent
        {
            return Err(io("cannot change item agent"));
        }
        // Rename must not collide with another item's name/slug in the
        // same category+agent scope (mirrors the create-path check).
        let new_slug = slug(&request.name)?;
        if merged.iter().any(|other| {
            other.id != m.id
                && other.category == m.category
                && other.agent == m.agent
                && slug(&other.name).is_ok_and(|existing| existing == new_slug)
        }) {
            return Err(io("library item already exists"));
        }
        m.name = request.name.clone();
        m
    } else {
        let effective_agent = if request.category == ConfigCategory::Settings {
            request.agent
        } else {
            None
        };
        let item_slug = slug(&request.name)?;
        let id = item_id_for(request.category, effective_agent, &item_slug);
        if merged.iter().any(|m| m.id == id) {
            return Err(io("library item already exists"));
        }
        ItemMeta {
            id,
            category: request.category,
            agent: effective_agent,
            name: request.name.clone(),
            source_path: path_for(source_dir, request.category, effective_agent, &item_slug)
                .to_string_lossy()
                .into_owned(),
        }
    };
    let disk_content = if meta.category == ConfigCategory::Settings
        && is_toml_path(Path::new(&meta.source_path))
    {
        let value = parsed_json
            .as_ref()
            .ok_or_else(|| io("expected JSON object"))?;
        toml::to_string_pretty(value).map_err(|e| io(e.to_string()))?
    } else {
        request.content.clone()
    };
    ensure_contained(source_dir, Path::new(&meta.source_path))?;
    atomic(Path::new(&meta.source_path), disk_content.as_bytes())?;
    index.retain(|m| m.id != meta.id);
    index.push(meta.clone());
    write_json(&source_dir.join("index.json"), &index)?;
    item(source_dir, &meta, &links(state_dir)?)
}
pub fn save_item(dir: &Path, request: &SaveLibraryItemRequest) -> Result<LibraryItem, CoreError> {
    save_item_with_state(dir, dir, request)
}
fn copy_aux(source: &Path, target: &Path, root: bool) -> Result<(), CoreError> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dest = target.join(entry.file_name());
        if ty.is_dir() {
            copy_aux(&entry.path(), &dest, false)?;
        } else if ty.is_file() && (!root || entry.file_name() != "SKILL.md") {
            fs::copy(entry.path(), dest)?;
        } else if ty.is_symlink() {
            // Root SKILL.md is the main file (copied via content), not aux.
            let is_root_skill = root
                && entry.file_name() == "SKILL.md"
                && fs::metadata(entry.path()).is_ok_and(|m| m.is_file());
            if !is_root_skill {
                return Err(io("skill auxiliary symlinks are not supported"));
            }
        }
    }
    Ok(())
}
fn parse_structured_value(
    content: &str,
    format: ConfigFormat,
) -> Result<serde_json::Value, CoreError> {
    match format {
        ConfigFormat::Toml => {
            let t: toml::Value =
                content
                    .parse::<toml::Value>()
                    .map_err(|e| CoreError::SyntaxError {
                        message: e.to_string(),
                    })?;
            Ok(serde_json::to_value(t)?)
        }
        ConfigFormat::Json => serde_json::from_str(content).map_err(|e| CoreError::SyntaxError {
            message: e.to_string(),
        }),
        ConfigFormat::Markdown => Err(io("invalid structured format")),
    }
}

pub fn extract_mcp_server_content(
    content: &str,
    format: ConfigFormat,
    server_name: &str,
) -> Result<String, CoreError> {
    let mut v = parse_structured_value(content, format)?;
    let object = v.as_object_mut().ok_or_else(|| io("expected object"))?;
    let servers = object
        .remove("mcpServers")
        .or_else(|| object.remove("mcp_servers"))
        .and_then(|val| match val {
            serde_json::Value::Object(map) => Some(map),
            _ => None,
        })
        .ok_or_else(|| not_found(server_name))?;
    let server_val = servers
        .get(server_name)
        .cloned()
        .ok_or_else(|| not_found(server_name))?;
    let mut single = serde_json::Map::new();
    single.insert(server_name.to_owned(), server_val);
    Ok(serde_json::to_string_pretty(&serde_json::json!({
        "mcpServers": single
    }))?)
}

pub fn normalize_mcp_content(
    content: &str,
    format: ConfigFormat,
    server_name: Option<&str>,
) -> Result<String, CoreError> {
    if let Some(name) = server_name {
        return extract_mcp_server_content(content, format, name);
    }
    let mut v = parse_structured_value(content, format)?;
    let object = v.as_object_mut().ok_or_else(|| io("expected object"))?;
    let servers = object
        .remove("mcpServers")
        .or_else(|| object.remove("mcp_servers"))
        .unwrap_or_else(|| serde_json::json!({}));
    v = serde_json::json!({ "mcpServers": servers });
    Ok(serde_json::to_string_pretty(&v)?)
}

pub fn normalize_settings_content(
    content: &str,
    format: ConfigFormat,
) -> Result<String, CoreError> {
    let v = parse_structured_value(content, format)?;
    if !v.is_object() {
        return Err(io("expected object"));
    }
    Ok(serde_json::to_string_pretty(&v)?)
}

pub fn skill_dir_has_secrets(path: &Path) -> Result<bool, CoreError> {
    skill_has_secrets(path, true)
}
pub fn skill_dir_fingerprint(path: &Path) -> Result<String, CoreError> {
    let mut digest = Sha256::new();
    fingerprint_path(path, &mut digest, true)?;
    Ok(format!("{:x}", digest.finalize()))
}
pub fn skill_payload_fingerprint(content: &str, aux_files: &[ImportSkillFile]) -> String {
    // Mirrors fingerprint_path over a virtual tree: root files are SKILL.md
    // plus aux entries, walked in sorted DFS order.
    fn walk(
        prefix: &str,
        content: Option<&str>,
        aux_files: &[ImportSkillFile],
        hasher: &mut Sha256,
    ) {
        let mut names: Vec<String> = Vec::new();
        if prefix.is_empty() && content.is_some() {
            names.push("SKILL.md".to_owned());
        }
        for file in aux_files {
            let rest = if prefix.is_empty() {
                file.relative_path.as_str()
            } else if let Some(stripped) = file.relative_path.strip_prefix(&format!("{prefix}/")) {
                stripped
            } else {
                continue;
            };
            if let Some(name) = rest.split('/').next()
                && !names.iter().any(|existing| existing == name)
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        // Files directly under this prefix, keyed by name.
        for name in &names {
            hasher.update(name.as_bytes());
            let child_prefix = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let is_dir = aux_files
                .iter()
                .any(|file| file.relative_path.starts_with(&format!("{child_prefix}/")));
            if is_dir {
                walk(&child_prefix, None, aux_files, hasher);
            } else if prefix.is_empty() && name == "SKILL.md" {
                if let Some(text) = content {
                    hasher.update(text.as_bytes());
                }
            } else if let Some(file) = aux_files
                .iter()
                .find(|file| file.relative_path == child_prefix)
            {
                hasher.update(&file.bytes);
            }
        }
    }
    let mut hasher = Sha256::new();
    walk("", Some(content), aux_files, &mut hasher);
    format!("{:x}", hasher.finalize())
}

pub fn promote_with_state(
    source_dir: &Path,
    state_dir: &Path,
    entry: ConfigFileEntry,
    name: &str,
    confirm: Option<bool>,
    mcp_server_name: Option<&str>,
) -> Result<LibraryItem, CoreError> {
    let mut content = fs::read_to_string(&entry.path)?;
    if entry.category == ConfigCategory::Skills {
        let source = Path::new(&entry.path)
            .parent()
            .ok_or_else(|| io("missing skill directory"))?;
        if skill_has_secrets(source, true)? && confirm != Some(true) {
            return Err(CoreError::SecretConfirmationRequired);
        }
    }
    if matches!(
        entry.category,
        ConfigCategory::Mcps | ConfigCategory::Settings
    ) {
        if entry.category == ConfigCategory::Mcps {
            content = normalize_mcp_content(&content, entry.format, mcp_server_name)?;
        } else {
            content = normalize_settings_content(&content, entry.format)?;
        }
    }
    let agent = if entry.category == ConfigCategory::Settings {
        Some(entry.agent)
    } else {
        None
    };
    let result = save_item_with_state(
        source_dir,
        state_dir,
        &SaveLibraryItemRequest {
            item_id: None,
            category: entry.category,
            agent,
            name: name.into(),
            content,
            confirm_literal_secrets: confirm,
        },
    )?;
    if entry.category == ConfigCategory::Skills {
        let source = Path::new(&entry.path)
            .parent()
            .ok_or_else(|| io("missing skill directory"))?;
        let target = Path::new(&result.source_path)
            .parent()
            .ok_or_else(|| io("missing skill directory"))?;
        copy_aux(source, target, true)?;
    }
    let meta = get(source_dir, &result.id)?;
    item(source_dir, &meta, &links(state_dir)?)
}
pub fn promote(
    dir: &Path,
    entry: ConfigFileEntry,
    name: &str,
    confirm: Option<bool>,
    mcp_server_name: Option<&str>,
) -> Result<LibraryItem, CoreError> {
    promote_with_state(dir, dir, entry, name, confirm, mcp_server_name)
}
pub fn clear_item_links_for_ssh(
    state_dir: &Path,
    id: &str,
    ssh_env_id: &str,
) -> Result<(), CoreError> {
    let _locks = acquire_library_locks(None, state_dir)?;
    let mut state = links(state_dir)?;
    let before = state.len();
    state.retain(|l| !(l.item_id == id && l.ssh_env_id.as_deref() == Some(ssh_env_id)));
    if state.len() != before {
        write_json(&state_dir.join("sync-state.json"), &state)?;
    }
    Ok(())
}
pub fn delete_item_with_state(
    source_dir: &Path,
    state_dir: &Path,
    id: &str,
) -> Result<(), CoreError> {
    let _locks = acquire_library_locks(Some(source_dir), state_dir)?;
    let meta = get(source_dir, id)?;
    let path = Path::new(&meta.source_path);
    ensure_contained(source_dir, path)?;
    let mut state = links(state_dir)?;
    if meta.category == ConfigCategory::Skills {
        let parent = path.parent().ok_or_else(|| io("missing skill directory"))?;
        match fs::remove_dir_all(parent) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    } else {
        match fs::remove_file(path) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    let index_path = source_dir.join("index.json");
    if index_path.exists() {
        let mut index = raw_index(source_dir)?;
        let before = index.len();
        index.retain(|m| m.id != id);
        if index.len() != before {
            write_json(&index_path, &index)?;
        }
    }
    let before = state.len();
    state.retain(|l| !(l.item_id == id && l.ssh_env_id.is_none()));
    if state.len() != before {
        write_json(&state_dir.join("sync-state.json"), &state)?;
    }
    Ok(())
}
pub fn delete_item(dir: &Path, id: &str) -> Result<(), CoreError> {
    delete_item_with_state(dir, dir, id)
}

fn fingerprint_path(path: &Path, hasher: &mut Sha256, skill_root: bool) -> Result<(), CoreError> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(io("symlinks are not allowed in library items"));
    }
    if meta.is_dir() {
        let mut entries = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name();
            hasher.update(name.to_string_lossy().as_bytes());
            // Uniform policy (mirrors snapshot_skill_dir): a root SKILL.md
            // symlink resolving to a regular file is read by leaf bytes;
            // every other symlink (aux files, dirs, nested SKILL.md) fails.
            if entry.file_type()?.is_symlink() {
                let is_root_skill = skill_root && name == "SKILL.md";
                if !is_root_skill || !fs::metadata(entry.path()).is_ok_and(|m| m.is_file()) {
                    return Err(io("symlinks are not allowed in library items"));
                }
                hasher.update(fs::read(entry.path())?);
                continue;
            }
            fingerprint_path(&entry.path(), hasher, false)?;
        }
    } else {
        hasher.update(fs::read(path)?);
    }
    Ok(())
}
pub fn item_fingerprint_with_state(
    source_dir: &Path,
    _state_dir: &Path,
    id: &str,
) -> Result<String, CoreError> {
    let m = get(source_dir, id)?;
    let path = Path::new(&m.source_path);
    let source = if m.category == ConfigCategory::Skills {
        path.parent().ok_or_else(|| io("missing skill directory"))?
    } else {
        path
    };
    let mut digest = Sha256::new();
    fingerprint_path(source, &mut digest, m.category == ConfigCategory::Skills)?;
    Ok(format!("{:x}", digest.finalize()))
}
pub fn item_fingerprint(dir: &Path, id: &str) -> Result<String, CoreError> {
    item_fingerprint_with_state(dir, dir, id)
}
fn collect_skill_aux_files(
    root: &Path,
    current: &Path,
    out: &mut Vec<ImportSkillFile>,
) -> Result<(), CoreError> {
    for entry in sorted_dir_entries(current)? {
        let ty = entry.file_type()?;
        let path = entry.path();
        if ty.is_symlink() {
            // Root SKILL.md symlink-to-file is the main file, not an aux:
            // skip it (payload reads it via the item path); all other
            // symlinks (aux, dirs, nested SKILL.md) are rejected.
            let is_root_skill = current == root
                && entry.file_name() == "SKILL.md"
                && fs::metadata(&path).is_ok_and(|m| m.is_file());
            if is_root_skill {
                continue;
            }
            return Err(io("skill auxiliary symlinks are not supported"));
        }
        if ty.is_dir() {
            collect_skill_aux_files(root, &path, out)?;
        } else if ty.is_file() {
            if current == root && entry.file_name() == "SKILL.md" {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .map_err(|e| io(e.to_string()))?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push(ImportSkillFile {
                relative_path: rel,
                bytes: fs::read(&path)?,
            });
        }
    }
    Ok(())
}
pub fn read_skill_payload(
    source_dir: &Path,
    item_id: &str,
) -> Result<(String, Vec<ImportSkillFile>, String), CoreError> {
    let meta = get(source_dir, item_id)?;
    if meta.category != ConfigCategory::Skills {
        return Err(io("item is not a skill"));
    }
    let skill_md = fs::read_to_string(&meta.source_path)?;
    let skill_dir = Path::new(&meta.source_path)
        .parent()
        .ok_or_else(|| io("missing skill directory"))?;
    let mut aux_files = Vec::new();
    collect_skill_aux_files(skill_dir, skill_dir, &mut aux_files)?;
    aux_files.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    let mut digest = Sha256::new();
    fingerprint_path(skill_dir, &mut digest, true)?;
    let fingerprint = format!("{:x}", digest.finalize());
    Ok((skill_md, aux_files, fingerprint))
}
fn link_path(meta: &ItemMeta, target: &Path) -> Result<(PathBuf, PathBuf), CoreError> {
    let source = Path::new(&meta.source_path);
    if meta.category == ConfigCategory::Skills {
        Ok((
            target
                .parent()
                .ok_or_else(|| io("missing skill target"))?
                .to_path_buf(),
            source
                .parent()
                .ok_or_else(|| io("missing skill source"))?
                .to_path_buf(),
        ))
    } else {
        Ok((target.to_path_buf(), source.to_path_buf()))
    }
}
pub fn is_managed_target_with_state(
    _source_dir: &Path,
    state_dir: &Path,
    path: &Path,
) -> Result<bool, CoreError> {
    let target = path.to_string_lossy();
    let state = links(state_dir)?;
    for link in state.iter().filter(|l| {
        l.ssh_env_id.is_none() && l.target_path == target && l.strategy == SyncStrategy::Symlink
    }) {
        let actual = if link.skill {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let source = Path::new(&link.source_path);
        let expected = if link.skill {
            source.parent().unwrap_or(source)
        } else {
            source
        };
        if !link.source_path.is_empty() && fs::read_link(actual).is_ok_and(|v| v == expected) {
            return Ok(true);
        }
    }
    Ok(false)
}
pub fn is_managed_target(dir: &Path, path: &Path) -> Result<bool, CoreError> {
    is_managed_target_with_state(dir, dir, path)
}
fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}
fn checked_target(state_dir: &Path, meta: &ItemMeta, path: &Path) -> Result<(), CoreError> {
    let (actual, _) = link_path(meta, path)?;
    if (is_symlink(path) || is_symlink(&actual))
        && !is_managed_target_with_state(state_dir, state_dir, path)?
    {
        return Err(CoreError::PathNotAllowed {
            path: path.display().to_string(),
        });
    }
    Ok(())
}
fn resolve_sync_strategy(category: ConfigCategory, copy: bool, is_ssh: bool) -> SyncStrategy {
    match category {
        ConfigCategory::Mcps | ConfigCategory::Settings => SyncStrategy::Merge,
        ConfigCategory::Rules | ConfigCategory::Skills => {
            if is_ssh || copy {
                SyncStrategy::Copy
            } else {
                SyncStrategy::Symlink
            }
        }
    }
}
pub fn compute_proposed_content(
    category: ConfigCategory,
    source_content: &str,
    format: ConfigFormat,
    target_path: &str,
    current_content: Option<&str>,
) -> Result<String, CoreError> {
    if !matches!(category, ConfigCategory::Mcps | ConfigCategory::Settings) {
        return Ok(source_content.to_owned());
    }
    let mut patch: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(source_content).map_err(|e| CoreError::SyntaxError {
            message: format!("Library item: {e}"),
        })?;
    if category == ConfigCategory::Mcps
        && format == ConfigFormat::Toml
        && let Some(servers) = patch.remove("mcpServers")
    {
        patch.insert("mcp_servers".into(), servers);
    }
    let req = StructuredSaveRequest {
        path: target_path.to_owned(),
        expected_sha256: String::new(),
        mcp_servers: None,
        settings_patch: Some(patch),
        settings_remove: Vec::new(),
        force_overwrite: None,
    };
    let annotate_syntax = |err: CoreError| match err {
        CoreError::SyntaxError { message } => CoreError::SyntaxError {
            message: format!("{target_path}: {message}"),
        },
        other => other,
    };
    match format {
        ConfigFormat::Json => {
            let base = current_content
                .filter(|content| !content.trim().is_empty())
                .unwrap_or("{}");
            structured::json_content(base, &req, None).map_err(annotate_syntax)
        }
        ConfigFormat::Toml => {
            structured::toml_content(current_content.unwrap_or(""), &req).map_err(annotate_syntax)
        }
        ConfigFormat::Markdown => Err(io("unsupported merge format")),
    }
}
pub fn detect_item_secrets(
    category: ConfigCategory,
    content: &str,
    aux_files: Option<&[ImportSkillFile]>,
) -> bool {
    if !detect_secrets(content).is_empty() {
        return true;
    }
    if category == ConfigCategory::Skills
        && let Some(files) = aux_files
    {
        for file in files {
            if std::str::from_utf8(&file.bytes).is_ok_and(|text| !detect_secrets(text).is_empty()) {
                return true;
            }
        }
    }
    false
}
fn proposed(
    meta: &ItemMeta,
    target: &ResolvedSyncTarget,
    current: Option<&str>,
) -> Result<String, CoreError> {
    let source = read_item_source_content(meta)?;
    compute_proposed_content(
        meta.category,
        &source,
        target.entry.format,
        &target.entry.path,
        current,
    )
}
fn aux_inventory(
    current: &[ImportSkillFile],
    proposed: &[ImportSkillFile],
) -> Vec<SyncPreviewAuxFile> {
    let mut by_path: BTreeMap<String, (Option<String>, Option<String>, bool)> = BTreeMap::new();
    for file in current {
        let secret =
            std::str::from_utf8(&file.bytes).is_ok_and(|text| !detect_secrets(text).is_empty());
        let entry = by_path.entry(file.relative_path.clone()).or_default();
        entry.0 = Some(hash(&file.bytes));
        entry.2 = entry.2 || secret;
    }
    for file in proposed {
        let secret =
            std::str::from_utf8(&file.bytes).is_ok_and(|text| !detect_secrets(text).is_empty());
        let entry = by_path.entry(file.relative_path.clone()).or_default();
        entry.1 = Some(hash(&file.bytes));
        entry.2 = entry.2 || secret;
    }
    by_path
        .into_iter()
        .map(
            |(relative_path, (current_sha256, proposed_sha256, has_literal_secrets))| {
                let changed = current_sha256 != proposed_sha256;
                SyncPreviewAuxFile {
                    relative_path,
                    current_sha256,
                    proposed_sha256,
                    changed,
                    has_literal_secrets,
                }
            },
        )
        .collect()
}
fn snapshot_skill_dir(
    root: &Path,
) -> Result<(Option<String>, String, Vec<ImportSkillFile>), CoreError> {
    fn walk(
        dir: &Path,
        prefix: &str,
        is_root: bool,
        hasher: &mut Sha256,
        skill_md: &mut Option<String>,
        aux: &mut Vec<ImportSkillFile>,
    ) -> Result<(), CoreError> {
        let mut entries = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            hasher.update(name.as_bytes());
            let ty = entry.file_type()?;
            if ty.is_symlink() {
                // A symlinked root SKILL.md resolving to a file is valid.
                if !(is_root
                    && name == "SKILL.md"
                    && fs::metadata(entry.path()).is_ok_and(|m| m.is_file()))
                {
                    return Err(io("symlinks are not allowed in library items"));
                }
                let bytes = fs::read(entry.path())?;
                hasher.update(&bytes);
                *skill_md = Some(String::from_utf8(bytes).map_err(|e| io(e.to_string()))?);
                continue;
            }
            if ty.is_dir() {
                let child_prefix = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                walk(&entry.path(), &child_prefix, false, hasher, skill_md, aux)?;
            } else if ty.is_file() {
                let bytes = fs::read(entry.path())?;
                hasher.update(&bytes);
                if is_root && name == "SKILL.md" {
                    *skill_md = Some(String::from_utf8(bytes).map_err(|e| io(e.to_string()))?);
                } else {
                    let relative_path = if prefix.is_empty() {
                        name.clone()
                    } else {
                        format!("{prefix}/{name}")
                    };
                    aux.push(ImportSkillFile {
                        relative_path,
                        bytes,
                    });
                }
            }
        }
        Ok(())
    }
    let mut hasher = Sha256::new();
    let mut skill_md = None;
    let mut aux = Vec::new();
    walk(root, "", true, &mut hasher, &mut skill_md, &mut aux)?;
    aux.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok((skill_md, format!("{:x}", hasher.finalize()), aux))
}
pub fn preview_sync_with_state(
    source_dir: &Path,
    state_dir: &Path,
    id: &str,
    targets: &[ResolvedSyncTarget],
) -> Result<Vec<SyncPreviewItem>, CoreError> {
    let meta = get(source_dir, id)?;
    let mut out = Vec::new();
    for target in targets {
        if target.entry.category != meta.category {
            return Err(io("target category mismatch"));
        }
        if target.ssh_env_id.is_some() {
            return Err(io("remote SSH targets must use preview_remote_sync"));
        }
        let path = Path::new(&target.entry.path);
        checked_target(state_dir, &meta, path)?;
        let strategy = resolve_sync_strategy(meta.category, target.copy, false);
        let is_skill = meta.category == ConfigCategory::Skills;
        let mut current_aux: Vec<ImportSkillFile> = Vec::new();
        let (current, expected_sha256) = if is_skill {
            let folder = path.parent().ok_or_else(|| io("missing skill target"))?;
            if folder.exists() {
                let (skill_md, fingerprint, aux) = snapshot_skill_dir(folder)?;
                current_aux = aux;
                (skill_md, Some(fingerprint))
            } else {
                (None, None)
            }
        } else {
            match fs::read_to_string(path) {
                Ok(s) => {
                    let digest = hash(s.as_bytes());
                    (Some(s), Some(digest))
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, None),
                Err(e) => return Err(e.into()),
            }
        };
        let content = proposed(&meta, target, current.as_deref())?;
        let (actual, source) = link_path(&meta, path)?;
        let linked = fs::read_link(&actual).is_ok_and(|p| p == source);
        let changed = if strategy == SyncStrategy::Symlink {
            !linked
        } else if is_skill {
            expected_sha256.as_deref()
                != Some(item_fingerprint_with_state(source_dir, state_dir, id)?.as_str())
        } else {
            current.as_deref() != Some(content.as_str())
        };
        let skill_aux_files = if is_skill {
            let proposed_aux = read_skill_payload(source_dir, id)?.1;
            aux_inventory(&current_aux, &proposed_aux)
        } else {
            Vec::new()
        };
        let mut warnings = Vec::new();
        if strategy == SyncStrategy::Symlink && actual.exists() && !linked {
            warnings.push("Target exists; choose copy explicitly to replace it".into());
        }
        out.push(SyncPreviewItem {
            target_path: target.entry.path.clone(),
            agent: target.entry.agent,
            scope: target.scope,
            project_id: target.project_id.clone(),
            ssh_env_id: target.ssh_env_id.clone(),
            strategy,
            current_secret_spans: current.as_deref().map(detect_secrets).unwrap_or_default(),
            proposed_secret_spans: detect_secrets(&content),
            current_content: current,
            proposed_content: content,
            expected_sha256,
            changed,
            warnings,
            skill_aux_files,
        });
    }
    Ok(out)
}
pub fn preview_sync(
    dir: &Path,
    id: &str,
    targets: &[ResolvedSyncTarget],
) -> Result<Vec<SyncPreviewItem>, CoreError> {
    preview_sync_with_state(dir, dir, id, targets)
}
#[allow(clippy::too_many_arguments)]
pub fn preview_remote_sync(
    source_dir: &Path,
    item_id: &str,
    agent: AgentKind,
    scope: ConfigScope,
    ssh_env_id: &str,
    target_path: &str,
    format: ConfigFormat,
    current_content: Option<&str>,
    current_sha256: Option<String>,
    current_fingerprint: Option<String>,
    current_aux_files: &[ImportSkillFile],
) -> Result<SyncPreviewItem, CoreError> {
    let meta = get(source_dir, item_id)?;
    let strategy = resolve_sync_strategy(meta.category, true, true);
    let source_content = read_item_source_content(&meta)?;
    let proposed_content = compute_proposed_content(
        meta.category,
        &source_content,
        format,
        target_path,
        current_content,
    )?;
    let expected_sha256 = if meta.category == ConfigCategory::Skills {
        current_fingerprint.or(current_sha256)
    } else {
        current_sha256.or_else(|| current_content.map(|c| hash(c.as_bytes())))
    };
    let changed = if meta.category == ConfigCategory::Skills {
        let local_fp = item_fingerprint_with_state(source_dir, source_dir, item_id)?;
        expected_sha256.as_deref() != Some(local_fp.as_str())
    } else {
        current_content != Some(proposed_content.as_str())
    };
    let skill_aux_files = if meta.category == ConfigCategory::Skills {
        let proposed_aux = read_skill_payload(source_dir, item_id)?.1;
        aux_inventory(current_aux_files, &proposed_aux)
    } else {
        Vec::new()
    };
    Ok(SyncPreviewItem {
        target_path: target_path.to_owned(),
        agent,
        scope,
        project_id: None,
        ssh_env_id: Some(ssh_env_id.to_owned()),
        strategy,
        current_secret_spans: current_content.map(detect_secrets).unwrap_or_default(),
        proposed_secret_spans: detect_secrets(&proposed_content),
        current_content: current_content.map(ToOwned::to_owned),
        proposed_content,
        expected_sha256,
        changed,
        warnings: Vec::new(),
        skill_aux_files,
    })
}
fn infer_category_from_id(item_id: &str) -> ConfigCategory {
    if item_id.starts_with("mcps--") {
        ConfigCategory::Mcps
    } else if item_id.starts_with("skills--") {
        ConfigCategory::Skills
    } else if item_id.starts_with("settings--") {
        ConfigCategory::Settings
    } else {
        ConfigCategory::Rules
    }
}
pub fn record_remote_sync_link(
    source_dir: &Path,
    state_dir: &Path,
    item_id: &str,
    ssh_env_id: &str,
    agent: AgentKind,
    target_path: &str,
    digest: &str,
) -> Result<(), CoreError> {
    let _locks = acquire_library_locks(None, state_dir)?;
    let (category, source_path) = match get(source_dir, item_id) {
        Ok(meta) => (meta.category, meta.source_path),
        Err(CoreError::NotFound { .. }) => (infer_category_from_id(item_id), String::new()),
        Err(err) => return Err(err),
    };
    let strategy = resolve_sync_strategy(category, true, true);
    let mut state = links(state_dir)?;
    state.retain(|l| {
        l.item_id != item_id
            || l.target_path != target_path
            || l.ssh_env_id.as_deref() != Some(ssh_env_id)
    });
    state.push(Link {
        item_id: item_id.to_owned(),
        target_path: target_path.to_owned(),
        agent,
        scope: ConfigScope::Global,
        project_id: None,
        ssh_env_id: Some(ssh_env_id.to_owned()),
        strategy,
        source_path,
        skill: category == ConfigCategory::Skills,
        last_synced_sha256: digest.to_owned(),
        synced_at: chrono::Utc::now().to_rfc3339(),
    });
    write_json(&state_dir.join("sync-state.json"), &state)
}
fn backup_file(dir: &Path, target: &Path) -> Result<Option<String>, CoreError> {
    let bytes = match fs::read(target) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    fs::create_dir_all(dir)?;
    let prefix = hash(target.to_string_lossy().as_bytes());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| io(e.to_string()))?
        .as_nanos();
    let mut f = tempfile::Builder::new()
        .prefix(&format!("{prefix}-{nanos:039}-"))
        .tempfile_in(dir)?;
    f.write_all(&bytes)?;
    f.as_file().sync_all()?;
    let (_, path) = f.keep().map_err(|e| CoreError::from(e.error))?;
    let mut all = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(&format!("{prefix}-"))
        })
        .map(|e| e.path())
        .collect::<Vec<_>>();
    all.sort();
    let excess = all.len().saturating_sub(20);
    for old in all.into_iter().take(excess) {
        fs::remove_file(old)?;
    }
    Ok(Some(path.to_string_lossy().into_owned()))
}
fn copy_tree_into(source: &Path, target: &Path) -> Result<(), CoreError> {
    copy_tree_into_inner(source, target, true)
}
fn copy_tree_into_inner(source: &Path, target: &Path, skill_root: bool) -> Result<(), CoreError> {
    fs::create_dir_all(target)?;
    let mut entries = fs::read_dir(source)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let kind = entry.file_type()?;
        let dest = target.join(entry.file_name());
        if kind.is_symlink() {
            // Root SKILL.md symlink-to-file: copy the leaf bytes as a
            // regular file (fs::copy follows the leaf, never a dir).
            // Aux/dir/nested symlinks and a symlinked destination fail.
            let is_root_skill = skill_root
                && entry.file_name() == "SKILL.md"
                && fs::metadata(entry.path()).is_ok_and(|m| m.is_file());
            if !is_root_skill || is_symlink(&dest) {
                return Err(io("skill auxiliary symlinks are not supported"));
            }
            fs::copy(entry.path(), &dest)?;
            continue;
        }
        if is_symlink(&dest) {
            return Err(io("skill auxiliary symlinks are not supported"));
        }
        if kind.is_dir() {
            copy_tree_into_inner(&entry.path(), &dest, false)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &dest)?;
        }
    }
    Ok(())
}
fn backup_skill_tree(dir: &Path, skill_dir: &Path) -> Result<Option<String>, CoreError> {
    if fs::symlink_metadata(skill_dir).is_err() {
        return Ok(None);
    }
    fs::create_dir_all(dir)?;
    let prefix = hash(skill_dir.to_string_lossy().as_bytes());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| io(e.to_string()))?
        .as_nanos();
    let bucket = dir.join(format!("skill-{prefix}-{nanos:039}"));
    copy_tree_into(skill_dir, &bucket)?;
    let bucket_prefix = format!("skill-{prefix}-");
    let mut all = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with(&bucket_prefix))
        .map(|e| e.path())
        .collect::<Vec<_>>();
    all.sort();
    let excess = all.len().saturating_sub(20);
    for old in all.into_iter().take(excess) {
        let _ = fs::remove_dir_all(&old);
    }
    Ok(Some(bucket.to_string_lossy().into_owned()))
}
fn unique_sibling(parent: &Path, prefix: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let mut candidate = parent.join(format!("{prefix}-{nanos}"));
    let mut counter = 0u32;
    while candidate.exists() {
        counter = counter.saturating_add(1);
        candidate = parent.join(format!("{prefix}-{nanos}-{counter}"));
    }
    candidate
}
fn replace_dir_with(staging: &Path, target: &Path) -> Result<(), CoreError> {
    let parent = target.parent().ok_or_else(|| io("missing target parent"))?;
    fs::create_dir_all(parent)?;
    if fs::symlink_metadata(target).is_err() {
        fs::rename(staging, target)?;
        return Ok(());
    }
    let trash = unique_sibling(parent, ".skill-old");
    fs::rename(target, &trash)?;
    match fs::rename(staging, target) {
        Ok(()) => {
            if trash.is_dir() && !is_symlink(&trash) {
                let _ = fs::remove_dir_all(&trash);
            } else {
                let _ = fs::remove_file(&trash);
            }
            Ok(())
        }
        Err(err) => {
            let _ = fs::rename(&trash, target);
            Err(err.into())
        }
    }
}
fn write_target(
    state_dir: &Path,
    backups: &Path,
    meta: &ItemMeta,
    target: &ResolvedSyncTarget,
    preview: &SyncPreviewItem,
) -> Result<Option<String>, CoreError> {
    let p = Path::new(&target.entry.path);
    checked_target(state_dir, meta, p)?;
    let current = target_hash(p, meta.category == ConfigCategory::Skills)?;
    if current != preview.expected_sha256 {
        return Err(CoreError::ExternalConflict);
    }
    if !preview.changed {
        return Ok(None);
    }
    let (actual, source) = link_path(meta, p)?;
    let parent = actual.parent().ok_or_else(|| io("missing target parent"))?;
    fs::create_dir_all(parent)?;
    if preview.strategy == SyncStrategy::Symlink {
        if fs::symlink_metadata(&actual).is_ok() {
            if fs::read_link(&actual).is_ok_and(|v| v == source) {
                return Ok(None);
            }
            return Err(io("target exists; explicit copy is required"));
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&source, &actual)?;
        #[cfg(not(unix))]
        return Err(io("symlink unsupported; explicit copy required"));
        Ok(None)
    } else {
        if meta.category == ConfigCategory::Skills {
            if is_symlink(&actual) {
                return Err(io("unlink managed skill before copying"));
            }
            // Back up the whole previous tree (SKILL.md + auxiliaries) before
            // the staging swap discards it.
            let backup = backup_skill_tree(backups, &actual)?;
            fs::create_dir_all(parent)?;
            let staging = tempfile::Builder::new()
                .prefix(".skill-stage-")
                .tempdir_in(parent)?;
            let staging_path = staging.keep();
            let staged = (|| -> Result<(), CoreError> {
                copy_tree_into(&source, &staging_path)?;
                atomic(
                    &staging_path.join("SKILL.md"),
                    preview.proposed_content.as_bytes(),
                )
            })();
            if let Err(err) = staged {
                let _ = fs::remove_dir_all(&staging_path);
                return Err(err);
            }
            if let Err(err) = replace_dir_with(&staging_path, &actual) {
                let _ = fs::remove_dir_all(&staging_path);
                return Err(err);
            }
            return Ok(backup);
        }
        let backup = backup_file(backups, p)?;
        atomic(p, preview.proposed_content.as_bytes())?;
        Ok(backup)
    }
}
pub fn apply_sync_with_state(
    source_dir: &Path,
    state_dir: &Path,
    backups: &Path,
    id: &str,
    targets: &[ResolvedSyncTarget],
    previews: &[SyncPreviewItem],
) -> Result<Vec<SyncApplyResult>, CoreError> {
    let _locks = acquire_library_locks(None, state_dir)?;
    if targets.len() != previews.len() {
        return Err(io("preview required for every target"));
    }
    let meta = get(source_dir, id)?;
    let library_fingerprint = if meta.category == ConfigCategory::Skills {
        Some(item_fingerprint_with_state(source_dir, state_dir, id)?)
    } else {
        None
    };
    let mut out = Vec::new();
    for (target, preview) in targets.iter().zip(previews) {
        let strategy =
            resolve_sync_strategy(meta.category, target.copy, target.ssh_env_id.is_some());
        let result = if target.ssh_env_id.is_some() {
            Err(io(
                "remote SSH targets cannot be synced via local filesystem",
            ))
        } else if preview.target_path != target.entry.path
            || preview.agent != target.entry.agent
            || preview.scope != target.scope
            || preview.ssh_env_id != target.ssh_env_id
            || preview.strategy != strategy
        {
            Err(io("preview does not match target"))
        } else {
            write_target(state_dir, backups, &meta, target, preview)
        };
        match result {
            Ok(backup) => {
                let path = Path::new(&target.entry.path);
                let persist = (|| -> Result<(), CoreError> {
                    let digest = if meta.category == ConfigCategory::Skills {
                        let written =
                            target_hash(path, true)?.ok_or_else(|| io("missing synced target"))?;
                        let expected = library_fingerprint
                            .as_deref()
                            .ok_or_else(|| io("missing library fingerprint"))?;
                        if written != expected {
                            return Err(io(
                                "synced skill target does not match library fingerprint",
                            ));
                        }
                        written
                    } else {
                        let written =
                            target_hash(path, false)?.ok_or_else(|| io("missing synced target"))?;
                        if written != hash(preview.proposed_content.as_bytes()) {
                            return Err(io("synced target does not match preview"));
                        }
                        written
                    };
                    let mut state = links(state_dir)?;
                    state.retain(|l| {
                        l.item_id != id
                            || l.target_path != target.entry.path
                            || l.ssh_env_id != target.ssh_env_id
                    });
                    state.push(Link {
                        item_id: id.into(),
                        target_path: target.entry.path.clone(),
                        agent: target.entry.agent,
                        scope: target.scope,
                        project_id: target.project_id.clone(),
                        ssh_env_id: target.ssh_env_id.clone(),
                        strategy,
                        source_path: meta.source_path.clone(),
                        skill: meta.category == ConfigCategory::Skills,
                        last_synced_sha256: digest,
                        synced_at: chrono::Utc::now().to_rfc3339(),
                    });
                    write_json(&state_dir.join("sync-state.json"), &state)
                })();
                match persist {
                    Ok(()) => out.push(SyncApplyResult {
                        target_path: target.entry.path.clone(),
                        applied: true,
                        strategy_used: strategy,
                        backup_path: backup,
                        error: None,
                    }),
                    Err(error) => out.push(SyncApplyResult {
                        target_path: target.entry.path.clone(),
                        applied: false,
                        strategy_used: strategy,
                        backup_path: backup,
                        error: Some(error),
                    }),
                }
            }
            Err(error) => out.push(SyncApplyResult {
                target_path: target.entry.path.clone(),
                applied: false,
                strategy_used: strategy,
                backup_path: None,
                error: Some(error),
            }),
        }
    }
    Ok(out)
}
pub fn apply_sync(
    dir: &Path,
    backups: &Path,
    id: &str,
    targets: &[ResolvedSyncTarget],
    previews: &[SyncPreviewItem],
) -> Result<Vec<SyncApplyResult>, CoreError> {
    apply_sync_with_state(dir, dir, backups, id, targets, previews)
}
pub fn unlink_with_state(
    source_dir: &Path,
    state_dir: &Path,
    id: &str,
    path: &Path,
) -> Result<(), CoreError> {
    // Legacy entry point: key is item+path, preferring the local link when
    // the same path is linked both locally and over SSH.
    unlink_with_state_scoped(source_dir, state_dir, id, path, None)
}
pub fn unlink_with_state_scoped(
    source_dir: &Path,
    state_dir: &Path,
    id: &str,
    path: &Path,
    ssh_env_id: Option<&str>,
) -> Result<(), CoreError> {
    let _locks = acquire_library_locks(None, state_dir)?;
    let mut state = links(state_dir)?;
    let target = path.to_string_lossy();
    // Link identity is (item_id, target_path, ssh_env_id): an SSH link with
    // the same path must never satisfy a local unlink and vice versa.
    let entry = state
        .iter()
        .find(|l| {
            l.item_id == id && l.target_path == target && l.ssh_env_id.as_deref() == ssh_env_id
        })
        .cloned();
    // Legacy (unscoped) unlink with no local link but SSH link(s) for the same
    // path: never silently remove another source's link. Fail explicitly so
    // the caller must specify `ssh_env_id`.
    if entry.is_none()
        && ssh_env_id.is_none()
        && state
            .iter()
            .any(|l| l.item_id == id && l.target_path == target && l.ssh_env_id.is_some())
    {
        return Err(io(
            "ambiguous unlink: target is linked over SSH; specify sshEnvId",
        ));
    }
    let Some(entry) = entry else {
        // Deleted items have their links cleared; still allow removing a
        // managed symlink whose destination derives from the item id.
        let category = infer_category_from_id(id);
        if let Some(item_slug) = slug_from_item_id(id, category) {
            let agent = if category == ConfigCategory::Settings {
                id.strip_prefix("settings--")
                    .and_then(|rest| rest.split_once("--"))
                    .and_then(|(agent_slug, _)| agent_from_slug(agent_slug))
            } else {
                None
            };
            let expected_source = path_for(source_dir, category, agent, &item_slug);
            let (actual, expected_link) = if category == ConfigCategory::Skills {
                (
                    path.parent().unwrap_or(path),
                    expected_source
                        .parent()
                        .map(Path::to_path_buf)
                        .unwrap_or(expected_source),
                )
            } else {
                (path, expected_source)
            };
            if is_symlink(actual) && fs::read_link(actual).is_ok_and(|dest| dest == expected_link) {
                fs::remove_file(actual)?;
                return Ok(());
            }
        }
        return Err(not_found(&target));
    };
    if entry.ssh_env_id.is_none()
        && entry.strategy == SyncStrategy::Symlink
        && is_managed_target_with_state(source_dir, state_dir, path)?
    {
        let actual = if entry.skill {
            path.parent().ok_or_else(|| io("missing skill target"))?
        } else {
            path
        };
        fs::remove_file(actual)?;
    }
    state
        .retain(|l| l.item_id != id || l.target_path != target || l.ssh_env_id != entry.ssh_env_id);
    write_json(&state_dir.join("sync-state.json"), &state)
}
pub fn unlink(dir: &Path, id: &str, path: &Path) -> Result<(), CoreError> {
    unlink_with_state(dir, dir, id, path)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSourceEntry {
    pub agent: AgentKind,
    pub category: ConfigCategory,
    pub format: ConfigFormat,
    pub source_kind: ImportSourceKind,
    pub source_label: String,
    pub project_id: Option<String>,
    pub ssh_env_id: Option<String>,
    pub source_path: String,
    pub label: String,
    pub content: String,
    pub has_aux_secrets: bool,
    pub source_fingerprint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSkillFile {
    pub relative_path: String,
    pub bytes: Vec<u8>,
}

fn agent_key(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::ClaudeCode => "claude-code",
        AgentKind::Codex => "codex",
        AgentKind::Antigravity => "antigravity",
    }
}

fn source_kind_key(kind: ImportSourceKind) -> &'static str {
    match kind {
        ImportSourceKind::Global => "global",
        ImportSourceKind::Project => "project",
        ImportSourceKind::Ssh => "ssh",
    }
}

fn make_candidate_id(
    category: ConfigCategory,
    source: &ImportSourceEntry,
    mcp_server_name: Option<&str>,
) -> String {
    let raw = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        category_name(category),
        agent_key(source.agent),
        source_kind_key(source.source_kind),
        source.project_id.as_deref().unwrap_or(""),
        source.ssh_env_id.as_deref().unwrap_or(""),
        source.source_path,
        mcp_server_name.unwrap_or(""),
    );
    let digest = hash(raw.as_bytes());
    let short = digest.get(..16).unwrap_or(&digest);
    format!("{}--{short}", category_name(category))
}

fn stem_or_label(label: &str, source_path: &str) -> String {
    let trimmed = label.trim();
    if !trimmed.is_empty() {
        return Path::new(trimmed)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| trimmed.to_owned());
    }
    Path::new(source_path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "config".to_owned())
}

fn skill_name_from_source(source: &ImportSourceEntry) -> String {
    Path::new(&source.source_path)
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| stem_or_label(&source.label, &source.source_path))
}

fn push_import_warning(
    warnings: &mut Vec<LibraryImportWarning>,
    source: &ImportSourceEntry,
    message: impl Into<String>,
) {
    warnings.push(LibraryImportWarning {
        source_label: source.source_label.clone(),
        source_path: source.source_path.clone(),
        message: message.into(),
    });
}

fn push_mcp_candidates(
    source: &ImportSourceEntry,
    parsed: &serde_json::Map<String, serde_json::Value>,
    existing_ids: &HashSet<String>,
    seen: &mut HashSet<String>,
    out: &mut Vec<LibraryImportCandidate>,
    warnings: &mut Vec<LibraryImportWarning>,
) -> Result<(), CoreError> {
    let Some(servers) = parsed
        .get("mcpServers")
        .or_else(|| parsed.get("mcp_servers"))
        .and_then(serde_json::Value::as_object)
    else {
        if source.category == ConfigCategory::Mcps {
            push_import_warning(warnings, source, "No MCP servers found; source skipped.");
        }
        return Ok(());
    };
    let mut keys: Vec<&String> = servers.keys().collect();
    keys.sort();
    for server_name in keys {
        let Some(server_val) = servers.get(server_name) else {
            continue;
        };
        let Ok(item_slug) = slug(server_name) else {
            push_import_warning(
                warnings,
                source,
                format!("Invalid name '{server_name}'; MCP server skipped."),
            );
            continue;
        };
        let candidate_id = make_candidate_id(ConfigCategory::Mcps, source, Some(server_name));
        if !seen.insert(candidate_id.clone()) {
            continue;
        }
        let mut single = serde_json::Map::new();
        single.insert(server_name.clone(), server_val.clone());
        let preview_content = serde_json::to_string_pretty(&serde_json::json!({
            "mcpServers": single
        }))?;
        let target_item_id = format!("mcps--{item_slug}");
        let conflict_status = if existing_ids.contains(&target_item_id) {
            ImportConflictStatus::Existing
        } else {
            ImportConflictStatus::New
        };
        let has_literal_secrets = !detect_secrets(&preview_content).is_empty();
        out.push(LibraryImportCandidate {
            candidate_id,
            category: ConfigCategory::Mcps,
            name: server_name.clone(),
            slug: item_slug,
            target_item_id,
            agent: source.agent,
            source_kind: source.source_kind,
            source_label: source.source_label.clone(),
            project_id: source.project_id.clone(),
            ssh_env_id: source.ssh_env_id.clone(),
            source_path: source.source_path.clone(),
            mcp_server_name: Some(server_name.clone()),
            conflict_status,
            has_literal_secrets,
            source_sha256: hash(preview_content.as_bytes()),
            preview_content,
        });
    }
    Ok(())
}

pub fn build_import_candidates_with_state(
    source_dir: &Path,
    state_dir: &Path,
    sources: &[ImportSourceEntry],
) -> Result<Vec<LibraryImportCandidate>, CoreError> {
    Ok(build_import_candidates_with_warnings(source_dir, state_dir, sources)?.0)
}

/// Like [`build_import_candidates_with_state`], but also returns a
/// per-source warning for every source skipped during discovery
/// (invalid parse, non-object settings, invalid slug) instead of
/// silently omitting it.
pub fn build_import_candidates_with_warnings(
    source_dir: &Path,
    _state_dir: &Path,
    sources: &[ImportSourceEntry],
) -> Result<(Vec<LibraryImportCandidate>, Vec<LibraryImportWarning>), CoreError> {
    let existing_ids: HashSet<String> = metas(source_dir)?.into_iter().map(|m| m.id).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    let mut warnings: Vec<LibraryImportWarning> = Vec::new();

    for source in sources {
        match source.category {
            ConfigCategory::Mcps => {
                let value = match parse_structured_value(&source.content, source.format) {
                    Ok(value) => value,
                    Err(err) => {
                        push_import_warning(
                            &mut warnings,
                            source,
                            format!("Invalid configuration; source skipped: {err}"),
                        );
                        continue;
                    }
                };
                if let Some(obj) = value.as_object() {
                    push_mcp_candidates(
                        source,
                        obj,
                        &existing_ids,
                        &mut seen,
                        &mut out,
                        &mut warnings,
                    )?;
                } else {
                    push_import_warning(
                        &mut warnings,
                        source,
                        "Configuration is not an object; source skipped.",
                    );
                }
            }
            ConfigCategory::Settings => {
                let value = match parse_structured_value(&source.content, source.format) {
                    Ok(value) => value,
                    Err(err) => {
                        push_import_warning(
                            &mut warnings,
                            source,
                            format!("Invalid configuration; source skipped: {err}"),
                        );
                        continue;
                    }
                };
                let Some(obj) = value.as_object() else {
                    push_import_warning(
                        &mut warnings,
                        source,
                        "Configuration is not an object; source skipped.",
                    );
                    continue;
                };
                if source.format == ConfigFormat::Toml {
                    push_mcp_candidates(
                        source,
                        obj,
                        &existing_ids,
                        &mut seen,
                        &mut out,
                        &mut warnings,
                    )?;
                }
                let name = stem_or_label(&source.label, &source.source_path);
                let Ok(item_slug) = slug(&name) else {
                    push_import_warning(
                        &mut warnings,
                        source,
                        format!("Invalid name '{name}'; source skipped."),
                    );
                    continue;
                };
                let candidate_id = make_candidate_id(ConfigCategory::Settings, source, None);
                if !seen.insert(candidate_id.clone()) {
                    continue;
                }
                let preview_content = serde_json::to_string_pretty(&value)?;
                let target_item_id =
                    item_id_for(ConfigCategory::Settings, Some(source.agent), &item_slug);
                let conflict_status = if existing_ids.contains(&target_item_id) {
                    ImportConflictStatus::Existing
                } else {
                    ImportConflictStatus::New
                };
                let has_literal_secrets = !detect_secrets(&preview_content).is_empty();
                out.push(LibraryImportCandidate {
                    candidate_id,
                    category: ConfigCategory::Settings,
                    name,
                    slug: item_slug,
                    target_item_id,
                    agent: source.agent,
                    source_kind: source.source_kind,
                    source_label: source.source_label.clone(),
                    project_id: source.project_id.clone(),
                    ssh_env_id: source.ssh_env_id.clone(),
                    source_path: source.source_path.clone(),
                    mcp_server_name: None,
                    conflict_status,
                    has_literal_secrets,
                    source_sha256: hash(preview_content.as_bytes()),
                    preview_content,
                });
            }
            ConfigCategory::Skills => {
                let name = skill_name_from_source(source);
                let Ok(item_slug) = slug(&name) else {
                    push_import_warning(
                        &mut warnings,
                        source,
                        format!("Invalid name '{name}'; source skipped."),
                    );
                    continue;
                };
                let candidate_id = make_candidate_id(ConfigCategory::Skills, source, None);
                if !seen.insert(candidate_id.clone()) {
                    continue;
                }
                let target_item_id = format!("skills--{item_slug}");
                let conflict_status = if existing_ids.contains(&target_item_id) {
                    ImportConflictStatus::Existing
                } else {
                    ImportConflictStatus::New
                };
                let has_literal_secrets =
                    !detect_secrets(&source.content).is_empty() || source.has_aux_secrets;
                let source_sha256 = source
                    .source_fingerprint
                    .clone()
                    .or_else(|| {
                        Path::new(&source.source_path)
                            .parent()
                            .and_then(|parent| skill_dir_fingerprint(parent).ok())
                    })
                    .unwrap_or_else(|| hash(source.content.as_bytes()));
                out.push(LibraryImportCandidate {
                    candidate_id,
                    category: ConfigCategory::Skills,
                    name,
                    slug: item_slug,
                    target_item_id,
                    agent: source.agent,
                    source_kind: source.source_kind,
                    source_label: source.source_label.clone(),
                    project_id: source.project_id.clone(),
                    ssh_env_id: source.ssh_env_id.clone(),
                    source_path: source.source_path.clone(),
                    mcp_server_name: None,
                    conflict_status,
                    has_literal_secrets,
                    source_sha256,
                    preview_content: source.content.clone(),
                });
            }
            ConfigCategory::Rules => {
                let name = stem_or_label(&source.label, &source.source_path);
                let Ok(item_slug) = slug(&name) else {
                    push_import_warning(
                        &mut warnings,
                        source,
                        format!("Invalid name '{name}'; source skipped."),
                    );
                    continue;
                };
                let candidate_id = make_candidate_id(ConfigCategory::Rules, source, None);
                if !seen.insert(candidate_id.clone()) {
                    continue;
                }
                let target_item_id = format!("rules--{item_slug}");
                let conflict_status = if existing_ids.contains(&target_item_id) {
                    ImportConflictStatus::Existing
                } else {
                    ImportConflictStatus::New
                };
                let has_literal_secrets = !detect_secrets(&source.content).is_empty();
                let source_sha256 = hash(source.content.as_bytes());
                out.push(LibraryImportCandidate {
                    candidate_id,
                    category: ConfigCategory::Rules,
                    name,
                    slug: item_slug,
                    target_item_id,
                    agent: source.agent,
                    source_kind: source.source_kind,
                    source_label: source.source_label.clone(),
                    project_id: source.project_id.clone(),
                    ssh_env_id: source.ssh_env_id.clone(),
                    source_path: source.source_path.clone(),
                    mcp_server_name: None,
                    conflict_status,
                    has_literal_secrets,
                    source_sha256,
                    preview_content: source.content.clone(),
                });
            }
        }
    }

    Ok((out, warnings))
}
pub fn build_import_candidates(
    library_dir: &Path,
    sources: &[ImportSourceEntry],
) -> Result<Vec<LibraryImportCandidate>, CoreError> {
    build_import_candidates_with_state(library_dir, library_dir, sources)
}

fn validate_skill_aux_path(rel: &str) -> Result<PathBuf, CoreError> {
    if rel.is_empty() || rel.contains('\0') || rel.contains('\\') || rel.starts_with('/') {
        return Err(CoreError::PathNotAllowed {
            path: rel.to_owned(),
        });
    }
    let mut normalized = PathBuf::new();
    for component in Path::new(rel).components() {
        match component {
            Component::Normal(part) => normalized.push(part),
            _ => {
                return Err(CoreError::PathNotAllowed {
                    path: rel.to_owned(),
                });
            }
        }
    }
    if normalized.as_os_str().is_empty() {
        return Err(CoreError::PathNotAllowed {
            path: rel.to_owned(),
        });
    }
    Ok(normalized)
}

fn write_aux_files(target_dir: &Path, aux_files: &[ImportSkillFile]) -> Result<(), CoreError> {
    fs::create_dir_all(target_dir)?;
    for file in aux_files {
        let rel = validate_skill_aux_path(&file.relative_path)?;
        if rel == Path::new("SKILL.md") {
            continue;
        }
        let mut cursor = target_dir.to_path_buf();
        for component in rel.components() {
            cursor.push(component);
            if is_symlink(&cursor) {
                return Err(io("skill auxiliary symlinks are not supported"));
            }
        }
        atomic(&cursor, &file.bytes)?;
    }
    Ok(())
}

fn import_single_item_inner(
    source_dir: &Path,
    state_dir: &Path,
    selection: &LibraryImportSelection,
    content: &str,
    skill_aux_files: Option<&[ImportSkillFile]>,
    local_skill_source_dir: Option<&Path>,
) -> Result<(LibraryImportItemStatus, Option<LibraryItem>), CoreError> {
    let _locks = acquire_library_locks(Some(source_dir), state_dir)?;
    if selection.conflict_action == ImportConflictAction::Skip {
        return Ok((LibraryImportItemStatus::Skipped, None));
    }

    if matches!(
        selection.category,
        ConfigCategory::Mcps | ConfigCategory::Settings
    ) {
        let value: serde_json::Value =
            serde_json::from_str(content).map_err(|e| CoreError::SyntaxError {
                message: e.to_string(),
            })?;
        if !value.is_object() {
            return Err(io("library JSON must be an object"));
        }
    }

    if selection.category == ConfigCategory::Skills
        && let Some(aux_files) = skill_aux_files
    {
        for file in aux_files {
            validate_skill_aux_path(&file.relative_path)?;
        }
    }
    let mut has_secrets = detect_item_secrets(selection.category, content, skill_aux_files);
    if !has_secrets
        && selection.category == ConfigCategory::Skills
        && skill_aux_files.is_none()
        && let Some(skill_source_dir) = local_skill_source_dir
        && skill_has_secrets(skill_source_dir, true)?
    {
        has_secrets = true;
    }

    if has_secrets && selection.confirm_literal_secrets != Some(true) {
        return Err(CoreError::SecretConfirmationRequired);
    }

    let effective_agent = if selection.category == ConfigCategory::Settings {
        selection.agent
    } else {
        None
    };
    let item_slug = slug(&selection.name)?;
    let target_id = item_id_for(selection.category, effective_agent, &item_slug);
    let merged = metas(source_dir)?;
    let mut index = raw_index(source_dir)?;
    let existing = merged.iter().find(|m| m.id == target_id).cloned();

    let (status, meta) = match selection.conflict_action {
        ImportConflictAction::Skip => return Ok((LibraryImportItemStatus::Skipped, None)),
        ImportConflictAction::Rename => {
            if existing.is_some() {
                return Err(io("library item already exists"));
            }
            (
                LibraryImportItemStatus::Imported,
                ItemMeta {
                    id: target_id,
                    category: selection.category,
                    agent: effective_agent,
                    name: selection.name.clone(),
                    source_path: path_for(
                        source_dir,
                        selection.category,
                        effective_agent,
                        &item_slug,
                    )
                    .to_string_lossy()
                    .into_owned(),
                },
            )
        }
        ImportConflictAction::Overwrite => {
            if let Some(mut existing_meta) = existing {
                existing_meta.name = selection.name.clone();
                if existing_meta.agent.is_none() {
                    existing_meta.agent = effective_agent;
                }
                (LibraryImportItemStatus::Overwritten, existing_meta)
            } else {
                (
                    LibraryImportItemStatus::Imported,
                    ItemMeta {
                        id: target_id,
                        category: selection.category,
                        agent: effective_agent,
                        name: selection.name.clone(),
                        source_path: path_for(
                            source_dir,
                            selection.category,
                            effective_agent,
                            &item_slug,
                        )
                        .to_string_lossy()
                        .into_owned(),
                    },
                )
            }
        }
    };

    if selection.category == ConfigCategory::Skills {
        let target_path = Path::new(&meta.source_path);
        let target_dir = target_path
            .parent()
            .ok_or_else(|| io("missing skill directory"))?;
        if is_symlink(target_dir) {
            return Err(io("skill directory symlink is not supported"));
        }
        let parent_dir = target_dir
            .parent()
            .ok_or_else(|| io("missing skills directory"))?;
        fs::create_dir_all(parent_dir)?;
        let staging = tempfile::Builder::new()
            .prefix(".import-stage-")
            .tempdir_in(parent_dir)?;
        let staging_path = staging.keep();
        let aux_result = (|| -> Result<(), CoreError> {
            if let Some(aux_files) = skill_aux_files {
                write_aux_files(&staging_path, aux_files)
            } else if let Some(skill_source_dir) = local_skill_source_dir {
                copy_aux(skill_source_dir, &staging_path, true)
            } else {
                fs::create_dir_all(&staging_path).map_err(CoreError::from)
            }?;
            atomic(&staging_path.join("SKILL.md"), content.as_bytes())
        })();
        if let Err(err) = aux_result {
            let _ = fs::remove_dir_all(&staging_path);
            return Err(err);
        }
        if status == LibraryImportItemStatus::Overwritten {
            // Snapshot the previous skill tree before the staged swap
            // discards it; a failed backup aborts this import item.
            if let Err(err) = backup_skill_tree(&state_dir.join("backups"), target_dir).map(|_| ())
            {
                let _ = fs::remove_dir_all(&staging_path);
                return Err(err);
            }
        }
        if let Err(err) = replace_dir_with(&staging_path, target_dir) {
            let _ = fs::remove_dir_all(&staging_path);
            return Err(err);
        }
        let _ = status;
    }

    if selection.category != ConfigCategory::Skills {
        if status == LibraryImportItemStatus::Overwritten {
            backup_file(&state_dir.join("backups"), Path::new(&meta.source_path))?;
        }
        atomic(Path::new(&meta.source_path), content.as_bytes())?;
    }
    index.retain(|m| m.id != meta.id);
    index.push(meta.clone());
    write_json(&source_dir.join("index.json"), &index)?;
    let lib_item = item(source_dir, &meta, &links(state_dir)?)?;
    Ok((status, Some(lib_item)))
}

pub fn import_single_item_with_state(
    source_dir: &Path,
    state_dir: &Path,
    selection: &LibraryImportSelection,
    content: &str,
    skill_aux_files: Option<&[ImportSkillFile]>,
    local_skill_source_dir: Option<&Path>,
) -> LibraryImportItemResult {
    match import_single_item_inner(
        source_dir,
        state_dir,
        selection,
        content,
        skill_aux_files,
        local_skill_source_dir,
    ) {
        Ok((status, item)) => LibraryImportItemResult {
            candidate_id: selection.candidate_id.clone(),
            name: selection.name.clone(),
            status,
            item,
            error: None,
        },
        Err(error) => LibraryImportItemResult {
            candidate_id: selection.candidate_id.clone(),
            name: selection.name.clone(),
            status: LibraryImportItemStatus::Failed,
            item: None,
            error: Some(error),
        },
    }
}

pub fn import_single_item(
    library_dir: &Path,
    selection: &LibraryImportSelection,
    content: &str,
    skill_aux_files: Option<&[ImportSkillFile]>,
    local_skill_source_dir: Option<&Path>,
) -> LibraryImportItemResult {
    import_single_item_with_state(
        library_dir,
        library_dir,
        selection,
        content,
        skill_aux_files,
        local_skill_source_dir,
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod import_tests {
    use super::*;
    use tempfile::tempdir;

    fn base_selection(
        category: ConfigCategory,
        name: &str,
        conflict_action: ImportConflictAction,
        confirm_literal_secrets: Option<bool>,
    ) -> LibraryImportSelection {
        LibraryImportSelection {
            candidate_id: format!("cand-{name}"),
            category,
            agent: None,
            name: name.into(),
            source_kind: ImportSourceKind::Global,
            source_path: "/tmp/source".into(),
            project_id: None,
            ssh_env_id: None,
            mcp_server_name: None,
            conflict_action,
            confirm_literal_secrets,
            source_sha256: None,
        }
    }

    #[test]
    fn builds_one_candidate_per_mcp_server_from_json_and_codex_toml_without_duplicates() {
        let tmp = tempdir().unwrap();
        let lib = tmp.path().join("library");
        let sources = vec![
            ImportSourceEntry {
                agent: AgentKind::ClaudeCode,
                category: ConfigCategory::Mcps,
                format: ConfigFormat::Json,
                source_kind: ImportSourceKind::Global,
                source_label: "Global".into(),
                project_id: None,
                ssh_env_id: None,
                source_path: "/home/u/.claude.json".into(),
                label: ".claude.json".into(),
                content: r#"{"mcpServers":{"zeta":{"command":"npx"},"alpha":{"command":"uvx","env":{"API_KEY":"sk-live-secret"}}}}"#.into(),
                has_aux_secrets: false,
                source_fingerprint: None,
            },
            ImportSourceEntry {
                agent: AgentKind::Codex,
                category: ConfigCategory::Settings,
                format: ConfigFormat::Toml,
                source_kind: ImportSourceKind::Global,
                source_label: "Global".into(),
                project_id: None,
                ssh_env_id: None,
                source_path: "/home/u/.codex/config.toml".into(),
                label: "config.toml".into(),
                content: "model = \"gpt-5\"\n[mcp_servers.docs]\ncommand = \"npx\"\n[mcp_servers.git]\ncommand = \"uvx\"\n".into(),
                has_aux_secrets: false,
                source_fingerprint: None,
            },
            // Duplicate Codex MCP source entry for the same file (as CodexAdapter emits both)
            ImportSourceEntry {
                agent: AgentKind::Codex,
                category: ConfigCategory::Mcps,
                format: ConfigFormat::Toml,
                source_kind: ImportSourceKind::Global,
                source_label: "Global".into(),
                project_id: None,
                ssh_env_id: None,
                source_path: "/home/u/.codex/config.toml".into(),
                label: "config.toml".into(),
                content: "model = \"gpt-5\"\n[mcp_servers.docs]\ncommand = \"npx\"\n[mcp_servers.git]\ncommand = \"uvx\"\n".into(),
                has_aux_secrets: false,
                source_fingerprint: None,
            },
        ];

        let candidates = build_import_candidates(&lib, &sources).unwrap();
        let mcps: Vec<&LibraryImportCandidate> = candidates
            .iter()
            .filter(|c| c.category == ConfigCategory::Mcps)
            .collect();
        assert_eq!(mcps.len(), 4);
        assert_eq!(mcps[0].name, "alpha");
        assert!(mcps[0].has_literal_secrets);
        assert_eq!(mcps[0].mcp_server_name.as_deref(), Some("alpha"));
        assert!(mcps[0].preview_content.contains("\"mcpServers\""));
        assert!(mcps[0].preview_content.contains("\"alpha\""));
        assert!(!mcps[0].preview_content.contains("\"zeta\""));
        assert_eq!(mcps[1].name, "zeta");
        assert!(!mcps[1].has_literal_secrets);
        assert_eq!(mcps[2].name, "docs");
        assert_eq!(mcps[3].name, "git");

        let settings: Vec<&LibraryImportCandidate> = candidates
            .iter()
            .filter(|c| c.category == ConfigCategory::Settings)
            .collect();
        assert_eq!(settings.len(), 1);
        assert_eq!(settings[0].name, "config");
        assert!(settings[0].preview_content.contains("\"model\": \"gpt-5\""));
    }

    #[test]
    fn promote_extracts_single_mcp_server_or_all_and_errors_when_missing() {
        let tmp = tempdir().unwrap();
        let lib = tmp.path().join("library");
        let mcp_file = tmp.path().join("mcp.json");
        fs::write(
            &mcp_file,
            r#"{"mcpServers":{"one":{"command":"npx"},"two":{"command":"uvx"}}}"#,
        )
        .unwrap();

        let entry = ConfigFileEntry {
            agent: AgentKind::ClaudeCode,
            category: ConfigCategory::Mcps,
            label: "mcp.json".into(),
            path: mcp_file.display().to_string(),
            format: ConfigFormat::Json,
            exists: true,
        };

        let single = promote(&lib, entry.clone(), "one", None, Some("one")).unwrap();
        let single_content = read_item(&lib, &single.id).unwrap().content;
        assert!(single_content.contains("\"one\""));
        assert!(!single_content.contains("\"two\""));

        let missing = promote(&lib, entry.clone(), "missing", None, Some("does-not-exist"));
        assert!(matches!(missing, Err(CoreError::NotFound { .. })));

        let all = promote(&lib, entry, "all-servers", None, None).unwrap();
        let all_content = read_item(&lib, &all.id).unwrap().content;
        assert!(all_content.contains("\"one\""));
        assert!(all_content.contains("\"two\""));
    }

    #[test]
    fn import_handles_skip_overwrite_rename_and_never_touches_sync_state() {
        let tmp = tempdir().unwrap();
        let lib = tmp.path().join("library");

        let first = import_single_item(
            &lib,
            &base_selection(
                ConfigCategory::Rules,
                "global-rule",
                ImportConflictAction::Overwrite,
                None,
            ),
            "v1",
            None,
            None,
        );
        assert_eq!(first.status, LibraryImportItemStatus::Imported);
        assert!(!lib.join("sync-state.json").exists());

        // Candidate discovery now flags conflictStatus as Existing
        let candidates = build_import_candidates(
            &lib,
            &[ImportSourceEntry {
                agent: AgentKind::ClaudeCode,
                category: ConfigCategory::Rules,
                format: ConfigFormat::Markdown,
                source_kind: ImportSourceKind::Global,
                source_label: "Global".into(),
                project_id: None,
                ssh_env_id: None,
                source_path: "/home/u/.claude/global-rule.md".into(),
                label: "global-rule.md".into(),
                content: "v2".into(),
                has_aux_secrets: false,
                source_fingerprint: None,
            }],
        )
        .unwrap();
        assert_eq!(
            candidates[0].conflict_status,
            ImportConflictStatus::Existing
        );

        // Skip leaves v1 untouched
        let skipped = import_single_item(
            &lib,
            &base_selection(
                ConfigCategory::Rules,
                "global-rule",
                ImportConflictAction::Skip,
                None,
            ),
            "v2",
            None,
            None,
        );
        assert_eq!(skipped.status, LibraryImportItemStatus::Skipped);
        assert_eq!(read_item(&lib, "rules--global-rule").unwrap().content, "v1");

        // Rename with existing name fails
        let rename_conflict = import_single_item(
            &lib,
            &base_selection(
                ConfigCategory::Rules,
                "global-rule",
                ImportConflictAction::Rename,
                None,
            ),
            "v2",
            None,
            None,
        );
        assert_eq!(rename_conflict.status, LibraryImportItemStatus::Failed);

        // Rename with new name creates new item
        let renamed = import_single_item(
            &lib,
            &base_selection(
                ConfigCategory::Rules,
                "global-rule-copy",
                ImportConflictAction::Rename,
                None,
            ),
            "v2",
            None,
            None,
        );
        assert_eq!(renamed.status, LibraryImportItemStatus::Imported);
        assert_eq!(
            read_item(&lib, "rules--global-rule-copy").unwrap().content,
            "v2"
        );
        assert_eq!(read_item(&lib, "rules--global-rule").unwrap().content, "v1");

        // Overwrite replaces existing content
        let overwritten = import_single_item(
            &lib,
            &base_selection(
                ConfigCategory::Rules,
                "global-rule",
                ImportConflictAction::Overwrite,
                None,
            ),
            "v3",
            None,
            None,
        );
        assert_eq!(overwritten.status, LibraryImportItemStatus::Overwritten);
        assert_eq!(read_item(&lib, "rules--global-rule").unwrap().content, "v3");
        assert!(!lib.join("sync-state.json").exists());
    }

    #[test]
    fn import_blocks_unconfirmed_secrets_and_allows_when_confirmed() {
        let tmp = tempdir().unwrap();
        let lib = tmp.path().join("library");
        let secret_mcp = r#"{"mcpServers":{"s":{"env":{"API_TOKEN":"literal-secret"}}}}"#;

        let blocked = import_single_item(
            &lib,
            &base_selection(
                ConfigCategory::Mcps,
                "s",
                ImportConflictAction::Overwrite,
                None,
            ),
            secret_mcp,
            None,
            None,
        );
        assert_eq!(blocked.status, LibraryImportItemStatus::Failed);
        assert!(matches!(
            blocked.error,
            Some(CoreError::SecretConfirmationRequired)
        ));
        assert!(list_items(&lib).unwrap().is_empty());

        let allowed = import_single_item(
            &lib,
            &base_selection(
                ConfigCategory::Mcps,
                "s",
                ImportConflictAction::Overwrite,
                Some(true),
            ),
            secret_mcp,
            None,
            None,
        );
        assert_eq!(allowed.status, LibraryImportItemStatus::Imported);
        assert!(allowed.item.unwrap().has_literal_secrets);
    }

    #[test]
    fn import_skill_copies_aux_files_from_local_and_bytes_and_rejects_traversal_and_symlinks() {
        let tmp = tempdir().unwrap();
        let lib = tmp.path().join("library");

        // 1) Local skill directory with aux files
        let local_skill = tmp.path().join("local-skill");
        fs::create_dir_all(local_skill.join("scripts")).unwrap();
        fs::write(local_skill.join("SKILL.md"), "# Local Skill").unwrap();
        fs::write(local_skill.join("scripts/run.sh"), "echo ok").unwrap();

        let local_res = import_single_item(
            &lib,
            &base_selection(
                ConfigCategory::Skills,
                "local-skill",
                ImportConflictAction::Overwrite,
                None,
            ),
            "# Local Skill",
            None,
            Some(&local_skill),
        );
        assert_eq!(local_res.status, LibraryImportItemStatus::Imported);
        assert_eq!(
            fs::read_to_string(lib.join("skills/local-skill/scripts/run.sh")).unwrap(),
            "echo ok"
        );

        // 2) Remote skill bytes with aux files
        let aux = vec![ImportSkillFile {
            relative_path: "references/guide.md".into(),
            bytes: b"# Guide".to_vec(),
        }];
        let remote_res = import_single_item(
            &lib,
            &base_selection(
                ConfigCategory::Skills,
                "remote-skill",
                ImportConflictAction::Overwrite,
                None,
            ),
            "# Remote Skill",
            Some(&aux),
            None,
        );
        assert_eq!(remote_res.status, LibraryImportItemStatus::Imported);
        assert_eq!(
            fs::read_to_string(lib.join("skills/remote-skill/references/guide.md")).unwrap(),
            "# Guide"
        );

        // 3) Reject path traversal in aux bytes
        let bad_aux = vec![ImportSkillFile {
            relative_path: "../escape.txt".into(),
            bytes: b"nope".to_vec(),
        }];
        let bad_res = import_single_item(
            &lib,
            &base_selection(
                ConfigCategory::Skills,
                "bad-skill",
                ImportConflictAction::Overwrite,
                None,
            ),
            "# Bad",
            Some(&bad_aux),
            None,
        );
        assert_eq!(bad_res.status, LibraryImportItemStatus::Failed);
        assert!(matches!(
            bad_res.error,
            Some(CoreError::PathNotAllowed { .. })
        ));
        assert!(!lib.join("skills/bad-skill").exists());

        // 4) Reject symlink in local skill dir
        #[cfg(unix)]
        {
            let sym_skill = tmp.path().join("sym-skill");
            fs::create_dir_all(&sym_skill).unwrap();
            fs::write(sym_skill.join("SKILL.md"), "# Sym").unwrap();
            std::os::unix::fs::symlink("/etc/hosts", sym_skill.join("link.txt")).unwrap();
            let sym_res = import_single_item(
                &lib,
                &base_selection(
                    ConfigCategory::Skills,
                    "sym-skill",
                    ImportConflictAction::Overwrite,
                    None,
                ),
                "# Sym",
                None,
                Some(&sym_skill),
            );
            assert_eq!(sym_res.status, LibraryImportItemStatus::Failed);
            assert!(!lib.join("skills/sym-skill").exists());
        }
    }

    #[test]
    fn import_preserves_agent_on_settings_candidates_and_items() {
        let tmp = tempdir().unwrap();
        let lib = tmp.path().join("library");
        let state = tmp.path().join("state");
        let sources = vec![
            ImportSourceEntry {
                agent: AgentKind::ClaudeCode,
                category: ConfigCategory::Settings,
                format: ConfigFormat::Json,
                source_kind: ImportSourceKind::Global,
                source_label: "Global".into(),
                project_id: None,
                ssh_env_id: None,
                source_path: "/home/u/.claude/settings.json".into(),
                label: "settings.json".into(),
                content: r#"{"theme":"dark"}"#.into(),
                has_aux_secrets: false,
                source_fingerprint: None,
            },
            ImportSourceEntry {
                agent: AgentKind::Codex,
                category: ConfigCategory::Settings,
                format: ConfigFormat::Toml,
                source_kind: ImportSourceKind::Global,
                source_label: "Global".into(),
                project_id: None,
                ssh_env_id: None,
                source_path: "/home/u/.codex/config.toml".into(),
                label: "config.toml".into(),
                content: "model = \"gpt-5\"\n".into(),
                has_aux_secrets: false,
                source_fingerprint: None,
            },
        ];

        let candidates = build_import_candidates_with_state(&lib, &state, &sources).unwrap();
        assert_eq!(candidates.len(), 2);
        assert_eq!(
            candidates[0].target_item_id,
            "settings--claude-code--settings"
        );
        assert_eq!(candidates[1].target_item_id, "settings--codex--config");

        let mut sel = base_selection(
            ConfigCategory::Settings,
            "settings",
            ImportConflictAction::Rename,
            None,
        );
        sel.agent = Some(AgentKind::ClaudeCode);
        let imported =
            import_single_item_with_state(&lib, &state, &sel, r#"{"theme":"dark"}"#, None, None);
        assert_eq!(imported.status, LibraryImportItemStatus::Imported);
        let item = imported.item.unwrap();
        assert_eq!(item.id, "settings--claude-code--settings");
        assert_eq!(item.agent, Some(AgentKind::ClaudeCode));
        assert!(lib.join("settings/claude-code/settings.json").is_file());

        let after = build_import_candidates_with_state(&lib, &state, &sources).unwrap();
        assert_eq!(after[0].conflict_status, ImportConflictStatus::Existing);
        assert_eq!(after[1].conflict_status, ImportConflictStatus::New);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod quarantine_and_lock_tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;
    use tempfile::tempdir;

    #[test]
    fn quarantine_preserves_file_rewritten_since_the_failed_parse() {
        let tmp = tempdir().unwrap();
        let state = tmp.path().join("state");
        fs::create_dir_all(&state).unwrap();
        // Another instance replaced the corrupt bytes with a valid state
        // between the failed parse and the quarantine rename.
        let valid = b"[]".to_vec();
        fs::write(state.join("sync-state.json"), &valid).unwrap();
        let result = quarantine_corrupt_sync_state(&state, "corrupt", b"{not valid json").unwrap();
        assert!(result.is_none(), "changed bytes must not be quarantined");
        assert_eq!(fs::read(state.join("sync-state.json")).unwrap(), valid);
        let names: Vec<String> = fs::read_dir(&state)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            !names.iter().any(|name| name.contains("quarantine")),
            "no quarantine file may be created for the preserved state: {names:?}"
        );
        // And the preserved contents are what links() returns.
        assert!(links(&state).unwrap().is_empty());
    }

    #[test]
    fn quarantine_moves_file_still_holding_the_failed_bytes() {
        let tmp = tempdir().unwrap();
        let state = tmp.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let corrupt = b"{not valid json".to_vec();
        fs::write(state.join("sync-state.json"), &corrupt).unwrap();
        let quarantined = quarantine_corrupt_sync_state(&state, "corrupt", &corrupt).unwrap();
        let quarantined = quarantined.expect("unchanged corrupt bytes are quarantined");
        assert_eq!(fs::read(&quarantined).unwrap(), corrupt);
        assert!(!state.join("sync-state.json").exists());
    }

    #[test]
    fn two_library_state_lock_handles_contend_until_the_holder_releases() {
        // Two independent handles on the same on-disk lock file model two
        // processes: while the first holds sync-state.json.lock, the
        // second must block; once released, it acquires. (The lock is an
        // O_EXCL file protocol, so handle contention is the interprocess
        // contention surface.)
        let tmp = tempdir().unwrap();
        let state = tmp.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let holder = acquire_library_locks(None, &state).unwrap();
        assert!(state.join("sync-state.json.lock").exists());
        let contender_state = state.clone();
        let (tx, rx) = mpsc::channel::<bool>();
        let contender = std::thread::spawn(move || {
            let acquired = acquire_library_locks(None, &contender_state).is_ok();
            let _ = tx.send(acquired);
        });
        assert!(
            rx.recv_timeout(Duration::from_millis(300)).is_err(),
            "second handle must wait while the first holder owns the lock"
        );
        drop(holder);
        assert!(
            rx.recv_timeout(Duration::from_secs(10)).unwrap(),
            "second handle must acquire after the holder releases"
        );
        contender.join().unwrap();
    }
}
