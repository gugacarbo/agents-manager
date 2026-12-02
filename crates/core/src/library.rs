use crate::{config::detect_secrets, domain::*, error::CoreError, structured};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItemMeta {
    id: String,
    category: ConfigCategory,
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
    strategy: SyncStrategy,
    #[serde(default)]
    source_path: String,
    #[serde(default)]
    skill: bool,
    last_synced_sha256: String,
    synced_at: String,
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
fn metas(dir: &Path) -> Result<Vec<ItemMeta>, CoreError> {
    read_json(&dir.join("index.json"))
}
fn links(dir: &Path) -> Result<Vec<Link>, CoreError> {
    read_json(&dir.join("sync-state.json"))
}
fn get(dir: &Path, id: &str) -> Result<ItemMeta, CoreError> {
    metas(dir)?
        .into_iter()
        .find(|x| x.id == id)
        .ok_or_else(|| not_found(id))
}
fn hash(s: &[u8]) -> String {
    format!("{:x}", Sha256::digest(s))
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
        fingerprint_path(&real, &mut digest)?;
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
        _ => SyncTargetStatus::NotLinked,
    }
}
fn skill_has_secrets(path: &Path) -> Result<bool, CoreError> {
    let mut found = false;
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            return Err(io("skill auxiliary symlinks are not supported"));
        }
        if ty.is_dir() {
            found |= skill_has_secrets(&entry.path())?;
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
    let content = match fs::read_to_string(&meta.source_path) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let has_literal_secrets = if meta.category == ConfigCategory::Skills {
        let parent = Path::new(&meta.source_path)
            .parent()
            .ok_or_else(|| io("missing skill directory"))?;
        if parent.exists() {
            skill_has_secrets(parent)?
        } else {
            false
        }
    } else {
        !detect_secrets(&content).is_empty()
    };
    Ok(LibraryItem {
        id: meta.id.clone(),
        category: meta.category,
        name: meta.name.clone(),
        source_path: meta.source_path.clone(),
        has_literal_secrets,
        targets: all
            .iter()
            .filter(|l| l.item_id == meta.id)
            .map(|l| SyncTarget {
                agent: l.agent,
                scope: l.scope,
                project_id: l.project_id.clone(),
                path: l.target_path.clone(),
                status: status(l),
            })
            .collect(),
    })
}
pub fn list_items(dir: &Path) -> Result<Vec<LibraryItem>, CoreError> {
    let links = links(dir)?;
    metas(dir)?.iter().map(|m| item(dir, m, &links)).collect()
}
pub fn read_item(dir: &Path, id: &str) -> Result<LibraryItemContent, CoreError> {
    let meta = get(dir, id)?;
    let content = fs::read_to_string(meta.source_path)?;
    let secret_spans = detect_secrets(&content);
    Ok(LibraryItemContent {
        content,
        secret_spans,
    })
}
fn path_for(dir: &Path, c: ConfigCategory, s: &str) -> PathBuf {
    match c {
        ConfigCategory::Skills => dir.join("skills").join(s).join("SKILL.md"),
        ConfigCategory::Rules => dir.join("rules").join(format!("{s}.md")),
        _ => dir.join(category_name(c)).join(format!("{s}.json")),
    }
}
pub fn save_item(dir: &Path, request: &SaveLibraryItemRequest) -> Result<LibraryItem, CoreError> {
    if !detect_secrets(&request.content).is_empty() && request.confirm_literal_secrets != Some(true)
    {
        return Err(CoreError::SecretConfirmationRequired);
    }
    if matches!(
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
    }
    let mut all = metas(dir)?;
    let meta = if let Some(id) = &request.item_id {
        let mut m = all
            .iter()
            .find(|m| &m.id == id)
            .cloned()
            .ok_or_else(|| not_found(id))?;
        if m.category != request.category {
            return Err(io("cannot change item category"));
        }
        m.name = request.name.clone();
        m
    } else {
        let slug = slug(&request.name)?;
        let id = format!("{}--{slug}", category_name(request.category));
        if all.iter().any(|m| m.id == id) {
            return Err(io("library item already exists"));
        }
        ItemMeta {
            id,
            category: request.category,
            name: request.name.clone(),
            source_path: path_for(dir, request.category, &slug)
                .to_string_lossy()
                .into_owned(),
        }
    };
    atomic(Path::new(&meta.source_path), request.content.as_bytes())?;
    all.retain(|m| m.id != meta.id);
    all.push(meta.clone());
    write_json(&dir.join("index.json"), &all)?;
    item(dir, &meta, &links(dir)?)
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
            return Err(io("skill auxiliary symlinks are not supported"));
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
    skill_has_secrets(path)
}

pub fn promote(
    dir: &Path,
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
        if skill_has_secrets(source)? && confirm != Some(true) {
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
    let result = save_item(
        dir,
        &SaveLibraryItemRequest {
            item_id: None,
            category: entry.category,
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
    let meta = get(dir, &result.id)?;
    item(dir, &meta, &links(dir)?)
}
pub fn delete_item(dir: &Path, id: &str) -> Result<(), CoreError> {
    let meta = get(dir, id)?;
    let path = Path::new(&meta.source_path);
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
    let mut all = metas(dir)?;
    all.retain(|m| m.id != id);
    write_json(&dir.join("index.json"), &all)
}

fn fingerprint_path(path: &Path, hasher: &mut Sha256) -> Result<(), CoreError> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(io("symlinks are not allowed in library items"));
    }
    if meta.is_dir() {
        let mut entries = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            hasher.update(entry.file_name().to_string_lossy().as_bytes());
            fingerprint_path(&entry.path(), hasher)?;
        }
    } else {
        hasher.update(fs::read(path)?);
    }
    Ok(())
}
pub fn item_fingerprint(dir: &Path, id: &str) -> Result<String, CoreError> {
    let m = get(dir, id)?;
    let path = Path::new(&m.source_path);
    let source = if m.category == ConfigCategory::Skills {
        path.parent().ok_or_else(|| io("missing skill directory"))?
    } else {
        path
    };
    let mut digest = Sha256::new();
    fingerprint_path(source, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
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
pub fn is_managed_target(dir: &Path, path: &Path) -> Result<bool, CoreError> {
    let target = path.to_string_lossy();
    let state = links(dir)?;
    for link in state
        .iter()
        .filter(|l| l.target_path == target && l.strategy == SyncStrategy::Symlink)
    {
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
fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}
fn checked_target(dir: &Path, meta: &ItemMeta, path: &Path) -> Result<(), CoreError> {
    let (actual, _) = link_path(meta, path)?;
    if (is_symlink(path) || is_symlink(&actual)) && !is_managed_target(dir, path)? {
        return Err(CoreError::PathNotAllowed {
            path: path.display().to_string(),
        });
    }
    Ok(())
}
fn proposed(
    meta: &ItemMeta,
    target: &ResolvedSyncTarget,
    current: Option<&str>,
) -> Result<String, CoreError> {
    let source = fs::read_to_string(&meta.source_path)?;
    if !matches!(
        meta.category,
        ConfigCategory::Mcps | ConfigCategory::Settings
    ) {
        return Ok(source);
    }
    let mut patch: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&source)
        .map_err(|e| CoreError::SyntaxError {
            message: e.to_string(),
        })?;
    if meta.category == ConfigCategory::Mcps
        && target.entry.format == ConfigFormat::Toml
        && let Some(servers) = patch.remove("mcpServers")
    {
        patch.insert("mcp_servers".into(), servers);
    }
    let req = StructuredSaveRequest {
        path: target.entry.path.clone(),
        expected_sha256: String::new(),
        mcp_servers: None,
        settings_patch: Some(patch),
        force_overwrite: None,
    };
    match target.entry.format {
        ConfigFormat::Json => structured::json_content(current.unwrap_or("{}"), &req),
        ConfigFormat::Toml => structured::toml_content(current.unwrap_or(""), &req),
        ConfigFormat::Markdown => Err(io("unsupported merge format")),
    }
}
pub fn preview_sync(
    dir: &Path,
    id: &str,
    targets: &[ResolvedSyncTarget],
) -> Result<Vec<SyncPreviewItem>, CoreError> {
    let meta = get(dir, id)?;
    let mut out = Vec::new();
    for target in targets {
        if target.entry.category != meta.category {
            return Err(io("target category mismatch"));
        }
        let path = Path::new(&target.entry.path);
        checked_target(dir, &meta, path)?;
        let current = match fs::read_to_string(path) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let strategy = if matches!(
            meta.category,
            ConfigCategory::Mcps | ConfigCategory::Settings
        ) {
            SyncStrategy::Merge
        } else if target.copy {
            SyncStrategy::Copy
        } else {
            SyncStrategy::Symlink
        };
        let content = proposed(&meta, target, current.as_deref())?;
        let expected_sha256 = target_hash(path, meta.category == ConfigCategory::Skills)?;
        let (actual, source) = link_path(&meta, path)?;
        let linked = fs::read_link(&actual).is_ok_and(|p| p == source);
        let changed = if strategy == SyncStrategy::Symlink {
            !linked
        } else if meta.category == ConfigCategory::Skills {
            expected_sha256.as_deref() != Some(item_fingerprint(dir, id)?.as_str())
        } else {
            current.as_deref() != Some(content.as_str())
        };
        let mut warnings = Vec::new();
        if strategy == SyncStrategy::Symlink && actual.exists() && !linked {
            warnings.push("Target exists; choose copy explicitly to replace it".into());
        }
        out.push(SyncPreviewItem {
            target_path: target.entry.path.clone(),
            agent: target.entry.agent,
            scope: target.scope,
            strategy,
            current_secret_spans: current.as_deref().map(detect_secrets).unwrap_or_default(),
            proposed_secret_spans: detect_secrets(&content),
            current_content: current,
            proposed_content: content,
            expected_sha256,
            changed,
            warnings,
        });
    }
    Ok(out)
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
fn copy_skill_files(
    source: &Path,
    target: &Path,
    backups: &Path,
    root: bool,
) -> Result<(), CoreError> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let dest = target.join(entry.file_name());
        if kind.is_symlink() || is_symlink(&dest) {
            return Err(io("skill auxiliary symlinks are not supported"));
        }
        if kind.is_dir() {
            copy_skill_files(&entry.path(), &dest, backups, false)?;
        } else if kind.is_file() && (!root || entry.file_name() != "SKILL.md") {
            let bytes = fs::read(entry.path())?;
            backup_file(backups, &dest)?;
            atomic(&dest, &bytes)?;
        }
    }
    Ok(())
}
fn write_target(
    dir: &Path,
    backups: &Path,
    meta: &ItemMeta,
    target: &ResolvedSyncTarget,
    preview: &SyncPreviewItem,
) -> Result<Option<String>, CoreError> {
    let p = Path::new(&target.entry.path);
    checked_target(dir, meta, p)?;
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
            let backup = backup_file(backups, p)?;
            copy_skill_files(&source, &actual, backups, true)?;
            atomic(p, preview.proposed_content.as_bytes())?;
            return Ok(backup);
        }
        let backup = backup_file(backups, p)?;
        atomic(p, preview.proposed_content.as_bytes())?;
        Ok(backup)
    }
}
pub fn apply_sync(
    dir: &Path,
    backups: &Path,
    id: &str,
    targets: &[ResolvedSyncTarget],
    previews: &[SyncPreviewItem],
) -> Result<Vec<SyncApplyResult>, CoreError> {
    if targets.len() != previews.len() {
        return Err(io("preview required for every target"));
    }
    let meta = get(dir, id)?;
    let mut state = links(dir)?;
    let mut out = Vec::new();
    for (target, preview) in targets.iter().zip(previews) {
        let strategy = if matches!(
            meta.category,
            ConfigCategory::Mcps | ConfigCategory::Settings
        ) {
            SyncStrategy::Merge
        } else if target.copy {
            SyncStrategy::Copy
        } else {
            SyncStrategy::Symlink
        };
        let result = if preview.target_path != target.entry.path
            || preview.agent != target.entry.agent
            || preview.scope != target.scope
            || preview.strategy != strategy
        {
            Err(io("preview does not match target"))
        } else {
            write_target(dir, backups, &meta, target, preview)
        };
        match result {
            Ok(backup) => {
                let path = Path::new(&target.entry.path);
                let digest = target_hash(path, meta.category == ConfigCategory::Skills)?
                    .ok_or_else(|| io("missing synced target"))?;
                state.retain(|l| l.item_id != id || l.target_path != target.entry.path);
                state.push(Link {
                    item_id: id.into(),
                    target_path: target.entry.path.clone(),
                    agent: target.entry.agent,
                    scope: target.scope,
                    project_id: target.project_id.clone(),
                    strategy,
                    source_path: meta.source_path.clone(),
                    skill: meta.category == ConfigCategory::Skills,
                    last_synced_sha256: digest,
                    synced_at: chrono::Utc::now().to_rfc3339(),
                });
                write_json(&dir.join("sync-state.json"), &state)?;
                out.push(SyncApplyResult {
                    target_path: target.entry.path.clone(),
                    applied: true,
                    strategy_used: strategy,
                    backup_path: backup,
                    error: None,
                });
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
pub fn unlink(dir: &Path, id: &str, path: &Path) -> Result<(), CoreError> {
    let mut state = links(dir)?;
    let target = path.to_string_lossy();
    let entry = state
        .iter()
        .find(|l| l.item_id == id && l.target_path == target)
        .cloned()
        .ok_or_else(|| not_found(&target))?;
    if entry.strategy == SyncStrategy::Symlink && is_managed_target(dir, path)? {
        let actual = if entry.skill {
            path.parent().ok_or_else(|| io("missing skill target"))?
        } else {
            path
        };
        fs::remove_file(actual)?;
    }
    state.retain(|l| l.item_id != id || l.target_path != target);
    write_json(&dir.join("sync-state.json"), &state)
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

fn push_mcp_candidates(
    source: &ImportSourceEntry,
    parsed: &serde_json::Map<String, serde_json::Value>,
    existing_ids: &HashSet<String>,
    seen: &mut HashSet<String>,
    out: &mut Vec<LibraryImportCandidate>,
) -> Result<(), CoreError> {
    let Some(servers) = parsed
        .get("mcpServers")
        .or_else(|| parsed.get("mcp_servers"))
        .and_then(serde_json::Value::as_object)
    else {
        return Ok(());
    };
    let mut keys: Vec<&String> = servers.keys().collect();
    keys.sort();
    for server_name in keys {
        let Some(server_val) = servers.get(server_name) else {
            continue;
        };
        let Ok(item_slug) = slug(server_name) else {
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
            preview_content,
        });
    }
    Ok(())
}

pub fn build_import_candidates(
    library_dir: &Path,
    sources: &[ImportSourceEntry],
) -> Result<Vec<LibraryImportCandidate>, CoreError> {
    let existing_ids: HashSet<String> = metas(library_dir)?.into_iter().map(|m| m.id).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();

    for source in sources {
        match source.category {
            ConfigCategory::Mcps => {
                let Ok(value) = parse_structured_value(&source.content, source.format) else {
                    continue;
                };
                if let Some(obj) = value.as_object() {
                    push_mcp_candidates(source, obj, &existing_ids, &mut seen, &mut out)?;
                }
            }
            ConfigCategory::Settings => {
                let Ok(value) = parse_structured_value(&source.content, source.format) else {
                    continue;
                };
                let Some(obj) = value.as_object() else {
                    continue;
                };
                if source.format == ConfigFormat::Toml {
                    push_mcp_candidates(source, obj, &existing_ids, &mut seen, &mut out)?;
                }
                let name = stem_or_label(&source.label, &source.source_path);
                let Ok(item_slug) = slug(&name) else {
                    continue;
                };
                let candidate_id = make_candidate_id(ConfigCategory::Settings, source, None);
                if !seen.insert(candidate_id.clone()) {
                    continue;
                }
                let preview_content = serde_json::to_string_pretty(&value)?;
                let target_item_id = format!("settings--{item_slug}");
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
                    preview_content,
                });
            }
            ConfigCategory::Skills => {
                let name = skill_name_from_source(source);
                let Ok(item_slug) = slug(&name) else {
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
                    preview_content: source.content.clone(),
                });
            }
            ConfigCategory::Rules => {
                let name = stem_or_label(&source.label, &source.source_path);
                let Ok(item_slug) = slug(&name) else {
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
                    preview_content: source.content.clone(),
                });
            }
        }
    }

    Ok(out)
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
    library_dir: &Path,
    selection: &LibraryImportSelection,
    content: &str,
    skill_aux_files: Option<&[ImportSkillFile]>,
    local_skill_source_dir: Option<&Path>,
) -> Result<(LibraryImportItemStatus, Option<LibraryItem>), CoreError> {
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

    let mut has_secrets = !detect_secrets(content).is_empty();
    if selection.category == ConfigCategory::Skills {
        if let Some(aux_files) = skill_aux_files {
            for file in aux_files {
                validate_skill_aux_path(&file.relative_path)?;
                if std::str::from_utf8(&file.bytes)
                    .is_ok_and(|text| !detect_secrets(text).is_empty())
                {
                    has_secrets = true;
                }
            }
        } else if let Some(source_dir) = local_skill_source_dir
            && skill_has_secrets(source_dir)?
        {
            has_secrets = true;
        }
    }

    if has_secrets && selection.confirm_literal_secrets != Some(true) {
        return Err(CoreError::SecretConfirmationRequired);
    }

    let item_slug = slug(&selection.name)?;
    let target_id = format!("{}--{item_slug}", category_name(selection.category));
    let mut all = metas(library_dir)?;
    let existing = all.iter().find(|m| m.id == target_id).cloned();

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
                    name: selection.name.clone(),
                    source_path: path_for(library_dir, selection.category, &item_slug)
                        .to_string_lossy()
                        .into_owned(),
                },
            )
        }
        ImportConflictAction::Overwrite => {
            if let Some(mut existing_meta) = existing {
                existing_meta.name = selection.name.clone();
                (LibraryImportItemStatus::Overwritten, existing_meta)
            } else {
                (
                    LibraryImportItemStatus::Imported,
                    ItemMeta {
                        id: target_id,
                        category: selection.category,
                        name: selection.name.clone(),
                        source_path: path_for(library_dir, selection.category, &item_slug)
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
        if status == LibraryImportItemStatus::Overwritten && target_dir.exists() {
            fs::remove_dir_all(target_dir)?;
        }
        let aux_result = if let Some(aux_files) = skill_aux_files {
            write_aux_files(target_dir, aux_files)
        } else if let Some(source_dir) = local_skill_source_dir {
            copy_aux(source_dir, target_dir, true)
        } else {
            fs::create_dir_all(target_dir).map_err(CoreError::from)
        };
        if let Err(err) = aux_result {
            if status == LibraryImportItemStatus::Imported {
                let _ = fs::remove_dir_all(target_dir);
            }
            return Err(err);
        }
    }

    atomic(Path::new(&meta.source_path), content.as_bytes())?;
    all.retain(|m| m.id != meta.id);
    all.push(meta.clone());
    write_json(&library_dir.join("index.json"), &all)?;
    let lib_item = item(library_dir, &meta, &links(library_dir)?)?;
    Ok((status, Some(lib_item)))
}

pub fn import_single_item(
    library_dir: &Path,
    selection: &LibraryImportSelection,
    content: &str,
    skill_aux_files: Option<&[ImportSkillFile]>,
    local_skill_source_dir: Option<&Path>,
) -> LibraryImportItemResult {
    match import_single_item_inner(
        library_dir,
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
            name: name.into(),
            source_kind: ImportSourceKind::Global,
            source_path: "/tmp/source".into(),
            project_id: None,
            ssh_env_id: None,
            mcp_server_name: None,
            conflict_action,
            confirm_literal_secrets,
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
}
