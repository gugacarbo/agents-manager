//! Writing one selected import into the library.
use super::*;

pub(super) fn validate_skill_aux_path(rel: &str) -> Result<PathBuf, CoreError> {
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

pub(super) fn write_aux_files(
    target_dir: &Path,
    aux_files: &[ImportSkillFile],
) -> Result<(), CoreError> {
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

/// Finishes a staged skill tree; see `ImportOptions::prepare_skill`.
pub type PrepareSkill<'a> = dyn Fn(&Path) -> Result<(), CoreError> + 'a;

/// How an import treats the library it writes into.
pub struct ImportOptions<'a> {
    /// `false` for a throwaway copy of an SSH library, whose caller backs up
    /// the remote item it replaces.
    pub back_up: bool,
    /// Finishes a skill tree before it takes the item's place, so that a
    /// failure leaves the library as it was.
    pub prepare_skill: Option<&'a PrepareSkill<'a>>,
}

impl Default for ImportOptions<'_> {
    fn default() -> Self {
        Self {
            back_up: true,
            prepare_skill: None,
        }
    }
}

pub(super) fn import_single_item_inner(
    source_dir: &Path,
    state_dir: &Path,
    selection: &LibraryImportSelection,
    content: &str,
    skill_aux_files: Option<&[ImportSkillFile]>,
    local_skill_source_dir: Option<&Path>,
    options: &ImportOptions<'_>,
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

    if selection.category == ConfigCategory::Rules {
        rule_block::render_body(content)?;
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
            atomic(&staging_path.join("SKILL.md"), content.as_bytes())?;
            options
                .prepare_skill
                .map_or(Ok(()), |prepare| prepare(&staging_path))
        })();
        if let Err(err) = aux_result {
            let _ = fs::remove_dir_all(&staging_path);
            return Err(err);
        }
        if options.back_up && status == LibraryImportItemStatus::Overwritten {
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
    }

    if selection.category != ConfigCategory::Skills {
        if options.back_up && status == LibraryImportItemStatus::Overwritten {
            backup_file(&state_dir.join("backups"), Path::new(&meta.source_path))?;
        }
        let disk =
            disk_content::disk_content(selection.category, Path::new(&meta.source_path), content)?;
        atomic(Path::new(&meta.source_path), disk.as_bytes())?;
    }
    index.retain(|m| m.id != meta.id);
    index.push(meta.clone());
    write_json(&source_dir.join("index.json"), &index)?;
    let lib_item = item(source_dir, &meta, &links(state_dir)?, &FileCache::default())?;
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
    import_single_item_with_options(
        source_dir,
        state_dir,
        selection,
        content,
        skill_aux_files,
        local_skill_source_dir,
        &ImportOptions::default(),
    )
}

pub fn import_single_item_with_options(
    source_dir: &Path,
    state_dir: &Path,
    selection: &LibraryImportSelection,
    content: &str,
    skill_aux_files: Option<&[ImportSkillFile]>,
    local_skill_source_dir: Option<&Path>,
    options: &ImportOptions<'_>,
) -> LibraryImportItemResult {
    match import_single_item_inner(
        source_dir,
        state_dir,
        selection,
        content,
        skill_aux_files,
        local_skill_source_dir,
        options,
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
