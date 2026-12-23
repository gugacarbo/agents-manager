//! Removing a rule's block from the SSH targets it was synced to. The rest of
//! each remote file is left as it is.
use super::ssh_write::backup_remote_content;
use super::{configured_ssh_environments, data_dir, env_draft, ssh_registry};
use agents_manager_core::domain::{ConfigCategory, SshEnvironment};
use agents_manager_core::error::CoreError;
use agents_manager_core::library::{
    RemoteRuleTarget, content_sha256, remote_rule_targets, remove_rule_block,
};
use agents_manager_remote::{
    remote_config::{read_remote_sync_target, write_remote_sync_target},
    ssh::SshTransport,
};
use std::path::Path;

struct Removal {
    env: SshEnvironment,
    target: RemoteRuleTarget,
    current: String,
    content: String,
}

/// Every target is read and checked before the first is written. `only`
/// narrows to one `(ssh env id, path)`. An environment that is no longer
/// registered cannot be reached and is left alone.
pub(super) fn remove_remote_rule_blocks(
    state_dir: &Path,
    source_id: &str,
    item_id: &str,
    only: Option<(&str, &str)>,
) -> Result<(), CoreError> {
    let mut targets = remote_rule_targets(state_dir, source_id, item_id)?;
    targets.retain(|target| {
        only.is_none_or(|(env, path)| target.ssh_env_id == env && target.target_path == path)
    });
    if targets.is_empty() {
        return Ok(());
    }
    let envs = configured_ssh_environments(&ssh_registry()?)?;
    remove_from_targets(
        &SshTransport::default(),
        &envs,
        &data_dir()?.join("backups"),
        item_id,
        targets,
    )
}

fn remove_from_targets(
    transport: &SshTransport,
    envs: &[SshEnvironment],
    backups: &Path,
    item_id: &str,
    targets: Vec<RemoteRuleTarget>,
) -> Result<(), CoreError> {
    let mut planned = Vec::new();
    for target in targets {
        let Some(env) = envs.iter().find(|env| env.id == target.ssh_env_id) else {
            continue;
        };
        let snapshot = read_remote_sync_target(
            transport,
            &env_draft(env),
            target.agent,
            ConfigCategory::Rules,
            item_id,
        )?;
        let Some(current) = snapshot.content else {
            continue;
        };
        if let Some(content) = remove_rule_block(&current, item_id, &target.target_path)? {
            planned.push(Removal {
                env: env.clone(),
                target,
                current,
                content,
            });
        }
    }
    for removal in planned {
        let draft = env_draft(&removal.env);
        backup_remote_content(
            backups,
            &removal.env.id,
            &removal.target.target_path,
            &removal.current,
        )?;
        let written = write_remote_sync_target(
            transport,
            &draft,
            removal.target.agent,
            ConfigCategory::Rules,
            item_id,
            Some(&content_sha256(removal.current.as_bytes())),
            &removal.content,
            None,
            &[],
        );
        match written {
            Ok(_) => {}
            Err(CoreError::RemoteUnconfirmed) => {
                let after = read_remote_sync_target(
                    transport,
                    &draft,
                    removal.target.agent,
                    ConfigCategory::Rules,
                    item_id,
                )?;
                if after.content.as_deref() != Some(removal.content.as_str()) {
                    return Err(CoreError::RemoteUnconfirmed);
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
