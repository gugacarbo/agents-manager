//! The executable bit of skill auxiliaries, which `ImportSkillFile` does not carry.

use std::path::Path;

use agents_manager_core::error::CoreError;

/// Relative (`/`-separated) paths of the executable files under `skill_dir`.
pub fn executable_files(skill_dir: &Path) -> Result<Vec<String>, CoreError> {
    let mut found = Vec::new();
    walk(skill_dir, "", &mut found)?;
    found.sort();
    Ok(found)
}

fn walk(dir: &Path, prefix: &str, found: &mut Vec<String>) -> Result<(), CoreError> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(&entry.path(), &format!("{name}/"), found)?;
        } else if kind.is_file() && is_executable(&entry.metadata()?) {
            found.push(name);
        }
    }
    Ok(())
}

#[cfg(unix)]
fn is_executable(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_metadata: &std::fs::Metadata) -> bool {
    false
}

/// Makes each listed file under `skill_dir` executable by those who can read it.
/// A path whose real location (after following symlinks) leaves `skill_dir` is refused.
pub fn mark_executable(skill_dir: &Path, relative_paths: &[String]) -> Result<(), CoreError> {
    #[cfg(unix)]
    let root = skill_dir.canonicalize()?;
    #[cfg(unix)]
    for relative in relative_paths {
        use std::os::unix::fs::PermissionsExt;
        if !super::is_safe_relative(relative) {
            return Err(CoreError::PathNotAllowed {
                path: relative.clone(),
            });
        }
        let path = skill_dir.join(relative);
        if !path.canonicalize()?.starts_with(&root) {
            return Err(CoreError::PathNotAllowed {
                path: relative.clone(),
            });
        }
        let mode = std::fs::metadata(&path)?.permissions().mode();
        let executable = mode | 0o100 | ((mode & 0o444) >> 2);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(executable))?;
    }
    #[cfg(not(unix))]
    let _ = (skill_dir, relative_paths);
    Ok(())
}
