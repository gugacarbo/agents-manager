//! Local bookkeeping around writes to an SSH library: what the user last saw,
//! the backup of what is about to be replaced, and the write itself.

use super::{MAX_REMOTE_BACKUPS, env_draft, io_err, rel_path_from_staged};
use agents_manager_core::domain::{ConfigCategory, LibraryItem, SshEnvironment};
use agents_manager_core::error::CoreError;
use agents_manager_core::library::{ImportSkillFile, content_sha256, skill_payload_fingerprint};
use agents_manager_remote::{
    remote_config::{
        RemoteIndexName, RemoteLibraryWrite, RemoteSourceEntry, executable_files, mark_executable,
        write_remote_library_item,
    },
    ssh::SshTransport,
};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A remote library copied into a temporary directory, with the listing it came from.
pub(super) struct Staged {
    pub dir: tempfile::TempDir,
    pub entries: Vec<RemoteSourceEntry>,
}

type SeenKey = (String, String, String);

/// Digest of each main file as last shown to the user, so that a save made
/// after someone else's change is a conflict instead of overwriting it.
static SEEN: Mutex<Option<HashMap<SeenKey, String>>> = Mutex::new(None);

fn seen() -> MutexGuard<'static, Option<HashMap<SeenKey, String>>> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn seen_key(env_id: &str, remote_path: &str, item_id: &str) -> SeenKey {
    (env_id.into(), remote_path.into(), item_id.into())
}

pub(super) fn remember_seen(env_id: &str, remote_path: &str, item_id: &str, content: &str) {
    seen().get_or_insert_default().insert(
        seen_key(env_id, remote_path, item_id),
        content_sha256(content.as_bytes()),
    );
}

pub(super) fn seen_digest(env_id: &str, remote_path: &str, item_id: &str) -> Option<String> {
    seen()
        .as_ref()?
        .get(&seen_key(env_id, remote_path, item_id))
        .cloned()
}

pub(super) fn forget_seen(env_id: &str, remote_path: &str, item_id: &str) {
    if let Some(map) = seen().as_mut() {
        map.remove(&seen_key(env_id, remote_path, item_id));
    }
}

fn item_dir(item: &LibraryItem) -> Result<&Path, CoreError> {
    Path::new(&item.source_path)
        .parent()
        .ok_or_else(|| io_err("missing skill directory"))
}

/// Executable auxiliaries of a locally materialized item.
pub(super) fn skill_executables(item: &LibraryItem) -> Result<Vec<String>, CoreError> {
    if item.category != ConfigCategory::Skills {
        return Ok(Vec::new());
    }
    executable_files(item_dir(item)?)
}

/// Refuses to sync or delete a skill the listing did not read whole: the files
/// left out would be removed without ever having been copied.
pub(super) fn require_complete(
    entries: &[RemoteSourceEntry],
    item_id: &str,
) -> Result<(), CoreError> {
    if entries.iter().any(|e| e.id_hint == item_id && e.incomplete) {
        return Err(io_err(
            "The skill has files that could not be read from the SSH library. Nothing was changed.",
        ));
    }
    Ok(())
}

pub(super) fn backup_before_delete(
    backups_dir: &Path,
    env_id: &str,
    entry: &RemoteSourceEntry,
) -> Result<(), CoreError> {
    require_complete(std::slice::from_ref(entry), &entry.id_hint)?;
    backup_remote_entry(backups_dir, env_id, entry)
}

/// Backs up a listed remote item before it is replaced or deleted.
pub(super) fn backup_remote_entry(
    backups_dir: &Path,
    env_id: &str,
    entry: &RemoteSourceEntry,
) -> Result<(), CoreError> {
    if entry.category == ConfigCategory::Skills {
        remote_skill_tree_backup(
            backups_dir,
            env_id,
            &entry.rel_path,
            Some(&entry.content),
            &entry.aux_files,
            &entry.executables,
        )?;
    } else {
        backup_remote_content(backups_dir, env_id, &entry.rel_path, &entry.content)?;
    }
    Ok(())
}

fn replaced_digest(previous: &RemoteSourceEntry, replaces_tree: bool) -> String {
    if replaces_tree {
        skill_payload_fingerprint(&previous.content, &previous.aux_files)
    } else {
        content_sha256(previous.content.as_bytes())
    }
}

/// The name to record remotely, when the listing would not already show it.
fn index_name(
    item: &LibraryItem,
    previous: Option<&RemoteSourceEntry>,
    rel_path: &str,
) -> Option<RemoteIndexName> {
    let path = Path::new(rel_path);
    let slug_path = if item.category == ConfigCategory::Skills {
        path.parent()
    } else {
        Some(path)
    };
    let listed = previous.map(|entry| entry.name.as_str()).or_else(|| {
        slug_path
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
    });
    (listed != Some(item.name.as_str())).then(|| RemoteIndexName {
        id: item.id.clone(),
        category: item.category,
        agent: item.agent,
        name: item.name.clone(),
    })
}

/// Sends a staged item to the SSH library and returns its relative path.
/// `seen` is the digest the user last saw of the main file; without it the
/// staged listing is what must still be there.
pub(super) fn write_staged_item(
    transport: &SshTransport,
    env: &SshEnvironment,
    remote_path: &str,
    staged: &Staged,
    item: &LibraryItem,
    send_aux: bool,
    seen: Option<&str>,
) -> Result<String, CoreError> {
    let rel_path = rel_path_from_staged(staged.dir.path(), &item.source_path)?;
    let content = std::fs::read_to_string(&item.source_path)?;
    let previous = staged
        .entries
        .iter()
        .find(|entry| entry.rel_path == rel_path);
    let replaces_tree = send_aux && item.category == ConfigCategory::Skills;
    let aux_files = if replaces_tree {
        Some(agents_manager_core::library::read_skill_payload(staged.dir.path(), &item.id)?.1)
    } else {
        None
    };
    let executables = if replaces_tree {
        skill_executables(item)?
    } else {
        Vec::new()
    };
    if let Some(previous) = previous {
        // Both refusals come before the backup, whose rotation would otherwise
        // drop a complete one in favor of a write that never happens.
        require_complete(std::slice::from_ref(previous), &previous.id_hint)?;
        if seen.is_some_and(|seen| seen != content_sha256(previous.content.as_bytes())) {
            return Err(CoreError::ExternalConflict);
        }
        backup_remote_entry(&super::data_dir()?.join("backups"), &env.id, previous)?;
    }
    let expected = seen
        .map(str::to_owned)
        .or_else(|| previous.map(|entry| replaced_digest(entry, replaces_tree)));
    write_remote_library_item(
        transport,
        &env_draft(env),
        remote_path,
        &RemoteLibraryWrite {
            rel_path: &rel_path,
            content: &content,
            aux_files: aux_files.as_deref(),
            executables: &executables,
            expected_sha256: expected.as_deref(),
            index_name: index_name(item, previous, &rel_path),
        },
    )?;
    remember_seen(&env.id, remote_path, &item.id, &content);
    Ok(rel_path)
}

/// Back up a previous remote skill tree before overwrite. When there is a
/// previous tree, failure is an error for that target: it must never silently
/// degrade to a SKILL.md-only backup presented as a tree backup.
pub(super) fn remote_skill_tree_backup(
    backups_dir: &Path,
    env_id: &str,
    target_path: &str,
    previous_content: Option<&str>,
    aux_files: &[ImportSkillFile],
    executables: &[String],
) -> Result<Option<String>, CoreError> {
    if previous_content.is_none() && aux_files.is_empty() {
        return Ok(None);
    }
    backup_remote_skill_tree(
        backups_dir,
        env_id,
        target_path,
        previous_content,
        aux_files,
        executables,
    )
    .map(Some)
}

pub(super) fn remote_backup_bucket_hash(env_id: &str, target_path: &str) -> String {
    const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;
    let mut hash = FNV_OFFSET_BASIS;
    for byte in env_id
        .as_bytes()
        .iter()
        .chain(std::iter::once(&0u8))
        .chain(target_path.as_bytes())
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    format!("{hash:016x}")
}

/// Backups hold remote configs and skill files, secrets included.
fn create_backups_dir(dir: &Path) -> Result<(), CoreError> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub(super) fn backup_remote_content(
    backups_dir: &Path,
    env_id: &str,
    target_path: &str,
    content: &str,
) -> Result<String, CoreError> {
    create_backups_dir(backups_dir)?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| io_err(err.to_string()))?
        .as_nanos();
    let target_hash = remote_backup_bucket_hash(env_id, target_path);
    let bucket_prefix = format!("ssh-sync-{target_hash}-");
    let mut file = tempfile::Builder::new()
        .prefix(&format!("{bucket_prefix}{nanos:039}-"))
        .tempfile_in(backups_dir)?;
    file.write_all(content.as_bytes())?;
    file.as_file().sync_all()?;
    let (_, path) = file.keep().map_err(|err| CoreError::from(err.error))?;
    let mut all = std::fs::read_dir(backups_dir)?
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(&bucket_prefix)
        })
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    all.sort();
    let excess = all.len().saturating_sub(MAX_REMOTE_BACKUPS);
    for old in all.into_iter().take(excess) {
        std::fs::remove_file(old)?;
    }
    Ok(path.to_string_lossy().into_owned())
}

/// Skill tree backups kept per remote target, newest first (the local skill
/// backups rotate the same way).
const MAX_REMOTE_SKILL_BACKUPS: usize = 10;

/// Removes the oldest skill tree backups of one target, keeping the newest.
/// Names embed a zero-padded timestamp, so lexical order is chronological.
fn prune_remote_skill_backups(backups_dir: &Path, prefix: &str) -> Result<(), CoreError> {
    let mut all = std::fs::read_dir(backups_dir)?
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with(prefix) && name.ends_with("-skill") && entry.path().is_dir()
        })
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    all.sort();
    let excess = all.len().saturating_sub(MAX_REMOTE_SKILL_BACKUPS);
    for old in all.into_iter().take(excess) {
        std::fs::remove_dir_all(old)?;
    }
    Ok(())
}

pub(super) fn backup_remote_skill_tree(
    backups_dir: &Path,
    env_id: &str,
    target_path: &str,
    skill_md: Option<&str>,
    aux_files: &[ImportSkillFile],
    executables: &[String],
) -> Result<String, CoreError> {
    create_backups_dir(backups_dir)?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| io_err(err.to_string()))?
        .as_nanos();
    let target_hash = remote_backup_bucket_hash(env_id, target_path);
    let bucket = backups_dir.join(format!("ssh-sync-{target_hash}-{nanos:039}-skill"));
    // Built under a name the rotation ignores and removed if anything fails.
    let staging = tempfile::Builder::new()
        .prefix(".backup-stage-")
        .tempdir_in(backups_dir)?;
    if let Some(content) = skill_md {
        std::fs::write(staging.path().join("SKILL.md"), content)?;
    }
    for aux in aux_files {
        let rel = Path::new(&aux.relative_path);
        if aux.relative_path.contains('\0')
            || aux.relative_path.contains('\\')
            || rel.is_absolute()
            || rel
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err(CoreError::PathNotAllowed {
                path: aux.relative_path.clone(),
            });
        }
        let dest = staging.path().join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&dest, &aux.bytes)?;
    }
    mark_executable(staging.path(), executables)?;
    std::fs::rename(staging.path(), &bucket)?;
    // Only a complete backup may evict an older one.
    prune_remote_skill_backups(backups_dir, &format!("ssh-sync-{target_hash}-"))?;
    Ok(bucket.to_string_lossy().into_owned())
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn remote_backups_directory_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let fresh = dir.path().join("content");
        backup_remote_content(&fresh, "env", "/t", "x").unwrap();
        assert_eq!(mode(&fresh), 0o700);
        // A directory created earlier with the default mode is tightened too.
        let old = dir.path().join("skill");
        std::fs::create_dir(&old).unwrap();
        std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o755)).unwrap();
        backup_remote_skill_tree(&old, "env", "/t", Some("x"), &[], &[]).unwrap();
        assert_eq!(mode(&old), 0o700);
    }
    #[test]
    fn an_incomplete_or_outdated_remote_item_is_refused_before_any_backup() {
        use agents_manager_core::domain::SshConnection;
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("skills/big/SKILL.md");
        std::fs::create_dir_all(main.parent().unwrap()).unwrap();
        std::fs::write(&main, "new").unwrap();
        let item = LibraryItem {
            id: "skills--big".into(),
            category: ConfigCategory::Skills,
            agent: None,
            name: "big".into(),
            source_path: main.display().to_string(),
            has_literal_secrets: false,
            targets: Vec::new(),
            source_missing: false,
        };
        let env = SshEnvironment {
            id: "env".into(),
            name: "env".into(),
            connection: SshConnection::Alias {
                alias: "unreachable.invalid".into(),
            },
        };
        let mut staged = Staged {
            dir,
            entries: vec![agents_manager_remote::remote_config::RemoteSourceEntry {
                id_hint: "skills--big".into(),
                category: ConfigCategory::Skills,
                agent: None,
                name: "big".into(),
                rel_path: "skills/big/SKILL.md".into(),
                path: "/lib/skills/big/SKILL.md".into(),
                content: "body".into(),
                aux_files: Vec::new(),
                executables: Vec::new(),
                incomplete: true,
            }],
        };
        let write = |staged: &Staged, seen: Option<&str>| {
            write_staged_item(
                &SshTransport::default(),
                &env,
                "/lib",
                staged,
                &item,
                false,
                seen,
            )
        };
        assert!(matches!(
            write(&staged, None),
            Err(CoreError::IoError { .. })
        ));
        staged.entries[0].incomplete = false;
        assert!(matches!(
            write(&staged, Some("digest of an older body")),
            Err(CoreError::ExternalConflict)
        ));
    }
}
