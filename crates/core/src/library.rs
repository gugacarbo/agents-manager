use crate::{config::detect_secrets, domain::*, error::CoreError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
};

mod atomic;
mod backup;
mod disk_content;
mod import;
mod import_apply;
mod items;
mod link_ops;
mod mcp_translate;
mod model;
mod preview;
mod proposed;
mod rule_block;
mod rule_sync;
mod skill_tree;
mod state;
mod status;
mod store;
mod sync;
mod versions;
use atomic::atomic;
use backup::{backup_file, backup_skill_tree};
pub use import::{
    build_import_candidates, build_import_candidates_with_state,
    build_import_candidates_with_warnings,
};
pub use import_apply::{
    ImportOptions, import_single_item, import_single_item_with_options,
    import_single_item_with_state,
};
use items::*;
pub use items::{
    delete_item, delete_item_with_state, ensure_item_unchanged, extract_mcp_server_content,
    list_items, list_items_with_state, normalize_mcp_content, normalize_settings_content, promote,
    promote_with_state, read_item, read_item_with_state, save_item, save_item_with_state,
    save_staged_item_with_state,
};
pub use link_ops::{
    record_remote_sync_link, record_remote_sync_link_from, unlink, unlink_with_state,
    unlink_with_state_from, unlink_with_state_scoped,
};
use model::*;
pub use model::{
    ExternalLibraryItem, ImportSkillFile, ImportSourceEntry, LOCAL_SOURCE_ID, content_sha256,
};
pub use preview::{preview_remote_sync, preview_sync, preview_sync_with_state};
pub use proposed::compute_proposed_content;
pub use rule_block::{importable_rule_content, remove_rule_block};
pub use rule_sync::{
    RemoteRuleTarget, check_rule_removal, remote_rule_targets, remove_rule_blocks,
};
use skill_tree::*;
pub use skill_tree::{
    item_fingerprint, item_fingerprint_with_state, read_skill_payload, skill_dir_fingerprint,
    skill_dir_has_secrets, skill_payload_fingerprint,
};
use state::*;
pub use state::{
    clear_item_links_for_ssh, list_items_from_external, list_items_from_external_scoped,
    list_state_targets, list_state_targets_for_ssh,
};
pub use status::SourceSnapshot;
use status::{FileCache, source_hash, status};
use store::*;
pub use store::{load_source_config, save_source_config};
use sync::*;
pub use sync::{
    apply_sync, apply_sync_with_state, apply_sync_with_state_from, detect_item_secrets,
    is_managed_target, is_managed_target_with_state,
};
pub use versions::{list_item_versions, read_item_version, restore_item_version};

#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod quarantine_tests;
