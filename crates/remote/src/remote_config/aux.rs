//! Skill auxiliary files on the wire.

use agents_manager_core::{error::CoreError, library::ImportSkillFile};
use serde::Deserialize;

use super::codec::{decode_base64, encode_base64};
use super::validation::is_safe_relative;

#[derive(Deserialize)]
pub(super) struct RawRemoteAuxFile {
    pub(super) relative_path: String,
    pub(super) content_base64: String,
    #[serde(default)]
    pub(super) executable: bool,
}

pub(super) fn executables(raw: &[RawRemoteAuxFile]) -> Vec<String> {
    raw.iter()
        .filter(|entry| entry.executable)
        .map(|entry| entry.relative_path.clone())
        .collect()
}

pub(super) fn decode_aux_files(
    raw: Vec<RawRemoteAuxFile>,
) -> Result<Vec<ImportSkillFile>, CoreError> {
    raw.into_iter()
        .map(|entry| {
            Ok(ImportSkillFile {
                relative_path: entry.relative_path,
                bytes: decode_base64(&entry.content_base64)?,
            })
        })
        .collect()
}

pub(super) const MAX_SKILL_AUX_FILES: usize = 64;

pub(super) const MAX_SKILL_AUX_FILE_SIZE: usize = 256 * 1024;

pub(super) const MAX_SKILL_AUX_TOTAL: usize = 1024 * 1024;

pub(super) fn decode_safe_aux_files(
    raw: Vec<RawRemoteAuxFile>,
) -> Result<Vec<ImportSkillFile>, CoreError> {
    let mut out = Vec::with_capacity(raw.len());
    for entry in raw {
        if !is_safe_relative(&entry.relative_path) || entry.relative_path == "SKILL.md" {
            return Err(CoreError::RemoteDestinationChanged);
        }
        out.push(ImportSkillFile {
            relative_path: entry.relative_path,
            bytes: decode_base64(&entry.content_base64)?,
        });
    }
    Ok(out)
}

pub(super) fn encode_aux_payload(
    aux_files: Option<&[ImportSkillFile]>,
    executables: &[String],
    allow_aux: bool,
) -> Result<Vec<serde_json::Value>, CoreError> {
    let Some(files) = aux_files else {
        return Ok(Vec::new());
    };
    if !allow_aux {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        return Err(CoreError::PathNotAllowed {
            path: "aux_files".into(),
        });
    }
    if files.len() > MAX_SKILL_AUX_FILES {
        return Err(CoreError::IoError {
            message: "Too many skill auxiliary files.".into(),
        });
    }
    let mut total_bytes = 0usize;
    let mut out = Vec::with_capacity(files.len());
    for file in files {
        if !is_safe_relative(&file.relative_path) || file.relative_path == "SKILL.md" {
            return Err(CoreError::PathNotAllowed {
                path: file.relative_path.clone(),
            });
        }
        if file.bytes.len() > MAX_SKILL_AUX_FILE_SIZE {
            return Err(CoreError::IoError {
                message: "Skill auxiliary file exceeds size limit.".into(),
            });
        }
        total_bytes = total_bytes.saturating_add(file.bytes.len());
        if total_bytes > MAX_SKILL_AUX_TOTAL {
            return Err(CoreError::IoError {
                message: "Skill auxiliary files exceed total size limit.".into(),
            });
        }
        out.push(serde_json::json!({
            "relative_path": file.relative_path,
            "content_base64": encode_base64(&file.bytes),
            "executable": executables.contains(&file.relative_path),
        }));
    }
    Ok(out)
}
