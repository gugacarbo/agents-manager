//! Fingerprints, snapshots and copies of skill directories.
use super::*;

pub(super) fn target_hash(path: &Path, skill: bool) -> Result<Option<String>, CoreError> {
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
pub(super) fn copy_aux(source: &Path, target: &Path, root: bool) -> Result<(), CoreError> {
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

/// Whether anything but directories lives under `dir`. Empty directories are
/// never transferred, so fingerprints leave them out.
fn holds_files(dir: &Path) -> Result<bool, CoreError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() || holds_files(&entry.path())? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn fingerprint_path(
    path: &Path,
    hasher: &mut Sha256,
    skill_root: bool,
) -> Result<(), CoreError> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(io("symlinks are not allowed in library items"));
    }
    if meta.is_dir() {
        let mut entries = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name();
            if entry.file_type()?.is_dir() && !holds_files(&entry.path())? {
                continue;
            }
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
pub(super) fn collect_skill_aux_files(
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
pub(super) fn snapshot_skill_dir(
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
            let ty = entry.file_type()?;
            if ty.is_dir() && !holds_files(&entry.path())? {
                continue;
            }
            hasher.update(name.as_bytes());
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
pub(super) fn copy_tree_into(source: &Path, target: &Path) -> Result<(), CoreError> {
    copy_tree_into_inner(source, target, true)
}
pub(super) fn copy_tree_into_inner(
    source: &Path,
    target: &Path,
    skill_root: bool,
) -> Result<(), CoreError> {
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
pub(super) fn unique_sibling(parent: &Path, prefix: &str) -> PathBuf {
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
pub(super) fn replace_dir_with(staging: &Path, target: &Path) -> Result<(), CoreError> {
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
