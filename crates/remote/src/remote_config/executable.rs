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
pub fn mark_executable(skill_dir: &Path, relative_paths: &[String]) -> Result<(), CoreError> {
    #[cfg(unix)]
    for relative in relative_paths {
        use std::os::unix::fs::PermissionsExt;
        if !super::is_safe_relative(relative) {
            return Err(CoreError::PathNotAllowed {
                path: relative.clone(),
            });
        }
        // A symlink anywhere on the way would change a file outside the skill.
        let mut path = skill_dir.to_path_buf();
        let mut metadata = None;
        for component in Path::new(relative).components() {
            path.push(component);
            let found = std::fs::symlink_metadata(&path)?;
            if found.file_type().is_symlink() {
                return Err(CoreError::PathNotAllowed {
                    path: relative.clone(),
                });
            }
            metadata = Some(found);
        }
        let Some(metadata) = metadata.filter(std::fs::Metadata::is_file) else {
            return Err(CoreError::PathNotAllowed {
                path: relative.clone(),
            });
        };
        let mode = metadata.permissions().mode();
        let executable = mode | 0o100 | ((mode & 0o444) >> 2);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(executable))?;
    }
    #[cfg(not(unix))]
    let _ = (skill_dir, relative_paths);
    Ok(())
}
