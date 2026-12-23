//! Reading, saving, promoting and deleting library items.
use super::*;

pub(super) fn skill_has_secrets(path: &Path, skill_root: bool) -> Result<bool, CoreError> {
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
pub(super) fn item(
    _dir: &Path,
    meta: &ItemMeta,
    all: &[Link],
    files: &FileCache,
) -> Result<LibraryItem, CoreError> {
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
            .filter(|l| l.item_id == meta.id && l.belongs_to(LOCAL_SOURCE_ID))
            .map(|l| link_to_sync_target(l, None, files))
            .collect(),
        source_missing,
    })
}
pub(super) fn read_item_source_content(meta: &ItemMeta) -> Result<String, CoreError> {
    read_item_source_content_at(meta.category, &meta.source_path)
}
pub(super) fn read_item_source_content_at(
    category: ConfigCategory,
    path: &str,
) -> Result<String, CoreError> {
    let raw = fs::read_to_string(path)?;
    if category == ConfigCategory::Settings && is_toml_path(Path::new(path)) {
        normalize_settings_content(&raw, ConfigFormat::Toml)
    } else {
        Ok(raw)
    }
}
/// Conflict when the stored content is no longer the one `expected` hashes.
fn ensure_content_is(meta: &ItemMeta, expected: Option<&str>) -> Result<(), CoreError> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let current = read_item_source_content(meta)
        .ok()
        .map(|content| hash(content.as_bytes()));
    if current.as_deref() != Some(expected) {
        return Err(CoreError::ExternalConflict);
    }
    Ok(())
}

/// Lets a caller refuse a stale delete before it changes anything elsewhere.
pub fn ensure_item_unchanged(
    source_dir: &Path,
    id: &str,
    expected_sha256: Option<&str>,
) -> Result<(), CoreError> {
    ensure_content_is(&get(source_dir, id)?, expected_sha256)
}

pub fn list_items_with_state(
    source_dir: &Path,
    state_dir: &Path,
) -> Result<Vec<LibraryItem>, CoreError> {
    let links = links(state_dir)?;
    // Ghost items (source file missing) stay listed, flagged via
    // `source_missing`, so the UI can offer deletion instead of losing track
    // of them. They remain excluded from sync/preview (source reads fail).
    // One unreadable item (a non-UTF-8 file, an unsupported symlink) must not
    // hide the rest of the library, so it is skipped with a logged reason.
    let files = FileCache::default();
    Ok(metas(source_dir)?
        .iter()
        .filter_map(|m| match item(source_dir, m, &links, &files) {
            Ok(item) => Some(item),
            Err(error) => {
                eprintln!("library item {} skipped: {error}", m.id);
                None
            }
        })
        .collect())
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
pub fn save_item_with_state(
    source_dir: &Path,
    state_dir: &Path,
    request: &SaveLibraryItemRequest,
) -> Result<LibraryItem, CoreError> {
    save_item_backed_up(source_dir, state_dir, request, true)
}
/// `save_item_with_state` for a throwaway copy of an SSH library: no backup is
/// taken, as the caller backs up the remote item it replaces.
pub fn save_staged_item_with_state(
    staged_dir: &Path,
    state_dir: &Path,
    request: &SaveLibraryItemRequest,
) -> Result<LibraryItem, CoreError> {
    save_item_backed_up(staged_dir, state_dir, request, false)
}
fn save_item_backed_up(
    source_dir: &Path,
    state_dir: &Path,
    request: &SaveLibraryItemRequest,
    back_up: bool,
) -> Result<LibraryItem, CoreError> {
    let _locks = acquire_library_locks(Some(source_dir), state_dir)?;
    if !detect_secrets(&request.content).is_empty() && request.confirm_literal_secrets != Some(true)
    {
        return Err(CoreError::SecretConfirmationRequired);
    }
    if request.category == ConfigCategory::Rules {
        rule_block::render_body(&request.content)?;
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
        ensure_content_is(&m, request.expected_sha256.as_deref())?;
        m.name = request.name.clone();
        m
    } else {
        let effective_agent = if request.category == ConfigCategory::Settings {
            request.agent
        } else {
            None
        };
        let base_slug = slug(&request.name)?;
        // A name is taken only by an item with that name. A renamed item keeps
        // its id and file, so its old slug can still be in use: pick a free one.
        if merged.iter().any(|m| {
            m.category == request.category
                && m.agent == effective_agent
                && slug(&m.name).is_ok_and(|existing| existing == base_slug)
        }) {
            return Err(io("library item already exists"));
        }
        let item_slug = free_item_slug(
            &merged,
            source_dir,
            request.category,
            effective_agent,
            &base_slug,
        );
        let id = item_id_for(request.category, effective_agent, &item_slug);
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
    if back_up {
        backup_file(&state_dir.join("backups"), Path::new(&meta.source_path))?;
    }
    atomic(Path::new(&meta.source_path), disk_content.as_bytes())?;
    index.retain(|m| m.id != meta.id);
    index.push(meta.clone());
    write_json(&source_dir.join("index.json"), &index)?;
    item(source_dir, &meta, &links(state_dir)?, &FileCache::default())
}
pub fn save_item(dir: &Path, request: &SaveLibraryItemRequest) -> Result<LibraryItem, CoreError> {
    save_item_with_state(dir, dir, request)
}
pub(super) fn parse_structured_value(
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
        // Agent configs may carry comments.
        ConfigFormat::Json => crate::jsonc::parse(content),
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
    if entry.category == ConfigCategory::Rules {
        content = importable_rule_content(&content, &entry.path)?
            .ok_or_else(|| io("the file only holds synced rules; nothing to import"))?
            .into_owned();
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
            expected_sha256: None,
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
    item(source_dir, &meta, &links(state_dir)?, &FileCache::default())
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
pub fn delete_item_with_state(
    source_dir: &Path,
    state_dir: &Path,
    id: &str,
    expected_sha256: Option<&str>,
) -> Result<(), CoreError> {
    let _locks = acquire_library_locks(Some(source_dir), state_dir)?;
    let meta = get(source_dir, id)?;
    ensure_content_is(&meta, expected_sha256)?;
    let path = Path::new(&meta.source_path);
    ensure_contained(source_dir, path)?;
    let mut state = links(state_dir)?;
    if meta.category == ConfigCategory::Rules {
        for removal in rule_sync::plan_item_removals(&state, LOCAL_SOURCE_ID, id)? {
            rule_sync::apply_removal(&state_dir.join("backups"), &removal)?;
        }
    }
    if meta.category == ConfigCategory::Skills {
        let parent = path.parent().ok_or_else(|| io("missing skill directory"))?;
        backup_skill_tree(&state_dir.join("backups"), parent)?;
        match fs::remove_dir_all(parent) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    } else {
        backup_file(&state_dir.join("backups"), path)?;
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
    state.retain(|l| !(l.item_id == id && l.belongs_to(LOCAL_SOURCE_ID)));
    if state.len() != before {
        write_json(&state_dir.join("sync-state.json"), &state)?;
    }
    Ok(())
}
pub fn delete_item(dir: &Path, id: &str) -> Result<(), CoreError> {
    delete_item_with_state(dir, dir, id, None)
}
