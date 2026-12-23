//! The on-disk form of a library item. Settings stored as TOML are written
//! as TOML, whichever JSON the caller sent.
use super::{io, is_toml_path};
use crate::{domain::ConfigCategory, error::CoreError};
use std::path::Path;

pub(super) fn disk_content(
    category: ConfigCategory,
    source_path: &Path,
    json_or_text: &str,
) -> Result<String, CoreError> {
    if category == ConfigCategory::Settings && is_toml_path(source_path) {
        let value: serde_json::Value =
            serde_json::from_str(json_or_text).map_err(|e| CoreError::SyntaxError {
                message: e.to_string(),
            })?;
        toml::to_string_pretty(&value).map_err(|e| io(e.to_string()))
    } else {
        Ok(json_or_text.to_owned())
    }
}
