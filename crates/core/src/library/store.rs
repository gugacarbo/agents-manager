//! The library folder: index, disk scan, path containment and source config.
use super::*;

pub(super) fn write_json<T: Serialize>(p: &Path, v: &T) -> Result<(), CoreError> {
    atomic(p, &serde_json::to_vec_pretty(v)?)
}
pub(super) fn raw_index(dir: &Path) -> Result<Vec<ItemMeta>, CoreError> {
    read_state_list(dir, "index.json")
}
pub(super) fn sorted_dir_entries(dir: &Path) -> Result<Vec<fs::DirEntry>, CoreError> {
    let iter = match fs::read_dir(dir) {
        Ok(iter) => iter,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    };
    let mut entries = iter.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    Ok(entries)
}
/// Entries of a library category folder. Hidden entries are skipped:
/// leftovers such as `.import-stage-*` from an interrupted import are not items.
pub(super) fn scan_entries(dir: &Path) -> Result<Vec<fs::DirEntry>, CoreError> {
    Ok(sorted_dir_entries(dir)?
        .into_iter()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .collect())
}
pub(super) fn push_disk_file_meta(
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
pub(super) fn scan_disk_items(source_dir: &Path) -> Result<BTreeMap<String, ItemMeta>, CoreError> {
    let mut discovered = BTreeMap::new();
    for entry in scan_entries(&source_dir.join("mcps"))? {
        let ty = entry.file_type()?;
        let path = entry.path();
        if !ty.is_symlink() && ty.is_file() && is_ext(&path, "json") {
            push_disk_file_meta(&mut discovered, &path, ConfigCategory::Mcps, None);
        }
    }
    for entry in scan_entries(&source_dir.join("rules"))? {
        let ty = entry.file_type()?;
        let path = entry.path();
        if !ty.is_symlink() && ty.is_file() && is_ext(&path, "md") {
            push_disk_file_meta(&mut discovered, &path, ConfigCategory::Rules, None);
        }
    }
    for entry in scan_entries(&source_dir.join("skills"))? {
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
    for entry in scan_entries(&source_dir.join("settings"))? {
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
pub(super) fn normalize_lexical(path: &Path) -> PathBuf {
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
pub(super) fn path_contained_in(root: &Path, candidate: &Path) -> bool {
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
pub(super) fn ensure_contained(root: &Path, candidate: &Path) -> Result<(), CoreError> {
    if path_contained_in(root, candidate) {
        Ok(())
    } else {
        Err(CoreError::PathNotAllowed {
            path: candidate.display().to_string(),
        })
    }
}
pub(super) fn metas(source_dir: &Path) -> Result<Vec<ItemMeta>, CoreError> {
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
pub(super) fn get(source_dir: &Path, id: &str) -> Result<ItemMeta, CoreError> {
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
/// First slug (`base`, then `base-2`, ...) whose id and file are unused.
pub(super) fn free_item_slug(
    merged: &[ItemMeta],
    dir: &Path,
    category: ConfigCategory,
    agent: Option<AgentKind>,
    base: &str,
) -> String {
    let taken = |candidate: &str| {
        let id = item_id_for(category, agent, candidate);
        merged.iter().any(|m| m.id == id) || path_for(dir, category, agent, candidate).exists()
    };
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| base.to_owned())
}
pub(super) fn path_for(
    dir: &Path,
    c: ConfigCategory,
    agent: Option<AgentKind>,
    s: &str,
) -> PathBuf {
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
