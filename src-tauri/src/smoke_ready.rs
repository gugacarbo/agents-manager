//! Install smoke signal. When `AGENTS_MANAGER_SMOKE_FILE` is set, the frontend reports here once it
//! has mounted and received a `list_agents` response; the file then contains `ready`.

use std::path::PathBuf;

const SMOKE_FILE_ENV: &str = "AGENTS_MANAGER_SMOKE_FILE";

#[tauri::command]
#[specta::specta]
pub fn report_smoke_ready() -> Result<bool, String> {
    let Some(path) = std::env::var_os(SMOKE_FILE_ENV)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    else {
        return Ok(false);
    };
    std::fs::write(&path, "ready\n").map_err(|err| format!("failed to write smoke file: {err}"))?;
    Ok(true)
}
