//! What a sync would change in each destination, before anything is written.
use super::{
    ImportSkillFile, aux_inventory, checked_target, compute_proposed_content, get, hash, io,
    item_fingerprint_with_state, link_path, proposed, read_item_source_content, read_skill_payload,
    resolve_sync_strategy, rule_sync::proposed_rule_file, snapshot_skill_dir,
};
use crate::{config::detect_secrets, domain::*, error::CoreError};
use std::{fs, path::Path};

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
        let content = proposed(state_dir, &meta, target, current.as_deref())?;
        let (actual, source) = link_path(&meta, path)?;
        let linked = fs::read_link(&actual).is_ok_and(|p| p == source);
        let changed = if strategy == SyncStrategy::Symlink {
            !linked
        } else if is_skill {
            linked
                || expected_sha256.as_deref()
                    != Some(item_fingerprint_with_state(source_dir, state_dir, id)?.as_str())
        } else {
            linked || current.as_deref() != Some(content.as_str())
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
    state_dir: &Path,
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
    let proposed_content = if meta.category == ConfigCategory::Rules {
        proposed_rule_file(
            state_dir,
            &meta.id,
            &meta.source_path,
            &source_content,
            target_path,
            Some(ssh_env_id),
            current_content,
        )?
    } else {
        compute_proposed_content(
            meta.category,
            &source_content,
            format,
            target_path,
            current_content,
        )?
    };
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
