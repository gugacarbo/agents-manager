mod aux;
mod codec;
mod executable;
mod library;
mod library_write;
mod session;
mod sync_target;
mod validation;

use agents_manager_core::{domain::SshErrorKind, error::CoreError};
pub use executable::{executable_files, mark_executable};
pub use library::{
    RemoteLibrarySource, RemoteSourceEntry, discover_library_sources, list_remote_library_source,
    read_remote_skill_files,
};
pub use library_write::{
    RemoteIndexName, RemoteLibraryWrite, delete_remote_library_item, write_remote_library_item,
};
pub use sync_target::{
    RemoteSyncTargetSnapshot, read_remote_sync_target, write_remote_sync_target,
};

use aux::encode_aux_payload;
pub(crate) use codec::encode_base64;
use codec::{agent_str, category_str, hash};
use session::Session;
use sync_target::MAX_REMOTE_PAYLOAD_BYTES;
use validation::{
    is_safe_relative, resolve_expected_root, validate_library_rel_path, validate_remote_root_path,
};
const SCRIPT: &str = include_str!("remote_config.py");
const MAX_OUTPUT: u64 = 8 * 1024 * 1024;
const INCOMPLETE_SKILL: &str = "The skill has files that cannot be transferred (links, or over the size or count limits). Nothing was changed.";
fn err(message: &str) -> CoreError {
    CoreError::SshError {
        kind: SshErrorKind::Protocol,
        message: message.into(),
    }
}
#[cfg(test)]
mod tests;
