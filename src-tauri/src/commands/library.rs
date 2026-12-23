use super::{
    authorized_entry, claude_config_dir, codex_home, data_dir, default_library_source_dir, home,
    library_state_dir, registry, registry_lock, reject_account_path, ssh::ssh_registry,
};
use agents_manager_core::domain::{
    AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, ConfigScope, ImportConflictAction,
    ImportSourceKind, LibraryImportDiscovery, LibraryImportItemResult, LibraryImportItemStatus,
    LibraryImportRequest, LibraryImportResult, LibraryImportSelection, LibraryImportWarning,
    LibraryItem, LibraryItemContent, LibrarySourceConfig, LibrarySourceKind, PromoteLibraryRequest,
    ResolvedSyncTarget, SaveLibraryItemRequest, SshEnvironment, SshEnvironmentDraft,
    SyncApplyRequest, SyncApplyResult, SyncApplyTarget, SyncPreviewItem, SyncPreviewRequest,
    SyncSelection,
};
use agents_manager_core::error::CoreError;
use agents_manager_core::library::{
    ExternalLibraryItem, ImportOptions, ImportSkillFile, ImportSourceEntry, LOCAL_SOURCE_ID,
    SourceSnapshot, check_rule_removal, import_single_item_with_options, remove_rule_blocks,
};
use agents_manager_remote::{
    remote_config::{
        RemoteLibrarySource, RemoteSourceEntry, delete_remote_library_item,
        list_remote_library_source, mark_executable, read_remote_sync_target,
        write_remote_sync_target,
    },
    ssh::SshTransport,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAX_REMOTE_BACKUPS: usize = 20;

mod apply;
mod discover;
mod global_sources;
mod import;
mod import_checks;
mod items;
mod local_target;
mod preview;
mod removal;
mod rule_remote;
mod source;
mod ssh_write;
mod versions;
pub use apply::*;
pub use discover::*;
pub use import::*;
use import_checks::{
    import_fingerprint_error, import_project_error, import_settings_agent_error,
    normalize_import_content,
};
pub use items::*;
use local_target::resolve_local_sync_target;
pub use preview::*;
pub use removal::*;
use rule_remote::remove_remote_rule_blocks;
use source::*;
use ssh_write::{
    Staged, backup_remote_content, forget_seen, remember_seen, remote_skill_tree_backup,
    seen_digest, skill_executables, write_staged_item,
};
pub use versions::*;

#[cfg(test)]
mod tests;
