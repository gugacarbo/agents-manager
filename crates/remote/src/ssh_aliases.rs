use agents_manager_core::error::CoreError;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

/// Collect literal host aliases as suggestions; OpenSSH still resolves the connection.
pub fn discover_aliases(home: &Path) -> Result<Vec<String>, CoreError> {
    let mut aliases = BTreeSet::new();
    let mut visited = BTreeSet::new();
    read_config(&home.join(".ssh/config"), home, &mut visited, &mut aliases)?;
    Ok(aliases.into_iter().collect())
}

fn read_config(
    path: &Path,
    home: &Path,
    visited: &mut BTreeSet<PathBuf>,
    aliases: &mut BTreeSet<String>,
) -> Result<(), CoreError> {
    let canonical = match fs::canonicalize(path) {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if visited.contains(&canonical) {
        return Ok(());
    }
    if visited.len() >= 256 {
        return Err(CoreError::IoError {
            message: "Too many included SSH configuration files".into(),
        });
    }
    visited.insert(canonical.clone());
    let text = fs::read_to_string(canonical)?;
    for line in text.lines() {
        let line = line.trim();
        let Some((directive, rest)) = line.split_once(|c: char| c.is_whitespace() || c == '=')
        else {
            continue;
        };
        let rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '=');
        if !directive.eq_ignore_ascii_case("host") && !directive.eq_ignore_ascii_case("include") {
            continue;
        }
        let values = shlex::split(rest).ok_or_else(|| CoreError::IoError {
            message: "Invalid SSH configuration syntax".into(),
        })?;
        if directive.eq_ignore_ascii_case("host") {
            for value in &values {
                if !value.is_empty()
                    && !value.starts_with(['!', '-'])
                    && !value.contains(['*', '?', '[', ']'])
                    && !value.chars().any(char::is_control)
                {
                    aliases.insert(value.to_owned());
                }
            }
        } else if directive.eq_ignore_ascii_case("include") {
            for value in &values {
                let path = if let Some(relative) = value.strip_prefix("~/") {
                    home.join(relative)
                } else if Path::new(value).is_absolute() {
                    PathBuf::from(value)
                } else {
                    home.join(".ssh").join(value)
                };
                let pattern = path.to_string_lossy();
                let paths = glob::glob(&pattern).map_err(|error| CoreError::IoError {
                    message: error.to_string(),
                })?;
                for path in paths {
                    let path = path.map_err(|error| CoreError::IoError {
                        message: error.to_string(),
                    })?;
                    read_config(&path, home, visited, aliases)?;
                }
            }
        }
    }
    Ok(())
}
