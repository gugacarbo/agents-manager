//! Import candidates found in the sources of the agents.
use super::*;

pub(super) fn source_kind_key(kind: ImportSourceKind) -> &'static str {
    match kind {
        ImportSourceKind::Global => "global",
        ImportSourceKind::Project => "project",
        ImportSourceKind::Ssh => "ssh",
    }
}

pub(super) fn make_candidate_id(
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

pub(super) fn stem_or_label(label: &str, source_path: &str) -> String {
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

pub(super) fn skill_name_from_source(source: &ImportSourceEntry) -> String {
    Path::new(&source.source_path)
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| stem_or_label(&source.label, &source.source_path))
}

pub(super) fn push_import_warning(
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

pub(super) fn push_mcp_candidates(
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
                let content = match importable_rule_content(&source.content, &source.source_path) {
                    Ok(Some(content)) => content,
                    Ok(None) => continue,
                    Err(err) => {
                        push_import_warning(
                            &mut warnings,
                            source,
                            format!("Invalid rule markers; source skipped: {err}"),
                        );
                        continue;
                    }
                };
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
                let has_literal_secrets = !detect_secrets(&content).is_empty();
                let source_sha256 = hash(content.as_bytes());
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
                    preview_content: content.into_owned(),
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
