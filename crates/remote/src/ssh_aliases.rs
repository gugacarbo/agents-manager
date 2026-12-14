use crate::ssh;
use agents_manager_core::error::CoreError;
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// System-wide OpenSSH config also consulted for alias suggestions. Discovery is
/// informative only (ADR-0017): OpenSSH still resolves the real connection, and
/// the system file is read with the same per-file non-fatal rules as includes.
const SYSTEM_CONFIG: &str = "/etc/ssh/ssh_config";
/// Per-file byte ceiling for discovery; larger files are skipped with a warning
/// instead of being read unboundedly into memory.
const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
const MAX_FILES: usize = 256;

/// Collect literal host aliases as suggestions; OpenSSH still resolves the connection.
///
/// Only aliases accepted by the same predicate the backend `validate()` uses
/// ([`ssh::is_valid_alias`]) are suggested, so a suggestion never reaches a
/// generic backend rejection. A failure in a single *included* file is
/// non-fatal: aliases collected so far are preserved and the failure is
/// reported through [`discover_aliases_with_warnings`]. A failure reading the
/// user's own top-level config is still an error.
pub fn discover_aliases(home: &Path) -> Result<Vec<String>, CoreError> {
    Ok(discover_aliases_with_warnings(home)?.0)
}

/// Like [`discover_aliases`], additionally returning one warning string per
/// skipped included file (unreadable, oversized, invalid UTF-8/syntax, glob
/// failure) so callers can surface that discovery was partial.
pub fn discover_aliases_with_warnings(
    home: &Path,
) -> Result<(Vec<String>, Vec<String>), CoreError> {
    discover_aliases_from(home, Some(Path::new(SYSTEM_CONFIG)))
}

/// Discovery over an explicit system-config path (`None` skips it). Public
/// so tests can run hermetically against a fixture system config instead of
/// the host's `/etc/ssh/ssh_config`.
pub fn discover_aliases_from(
    home: &Path,
    system_config: Option<&Path>,
) -> Result<(Vec<String>, Vec<String>), CoreError> {
    let mut aliases = BTreeSet::new();
    let mut warnings = Vec::new();
    let mut visited = BTreeSet::new();
    let mut state = State {
        home,
        aliases: &mut aliases,
        warnings: &mut warnings,
        visited: &mut visited,
    };
    // User config: relative includes resolve against ~/.ssh. A hard error here
    // (other than NotFound, handled inside) still propagates.
    state.read_config(&home.join(".ssh/config"), &home.join(".ssh"), true)?;
    if let Some(system) = system_config {
        // System config: relative includes resolve against /etc/ssh. Missing
        // system config is fine; other errors degrade to a warning.
        let system_base = system.parent().unwrap_or_else(|| Path::new("/etc/ssh"));
        if let Err(error) = state.read_config(system, system_base, false) {
            state
                .warnings
                .push(format!("Could not read {SYSTEM_CONFIG}: {error}"));
        }
    }
    Ok((aliases.into_iter().collect(), warnings))
}

struct State<'a> {
    home: &'a Path,
    aliases: &'a mut BTreeSet<String>,
    warnings: &'a mut Vec<String>,
    visited: &'a mut BTreeSet<PathBuf>,
}

impl State<'_> {
    /// Reads one config file. `root` marks the user's top-level config, whose
    /// I/O errors propagate; included files record a warning and return Ok.
    fn read_config(&mut self, path: &Path, base_dir: &Path, root: bool) -> Result<(), CoreError> {
        let canonical = match fs::canonicalize(path) {
            Ok(path) => path,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                return Err(self.fail(path, root, &error.to_string()));
            }
        };
        if self.visited.contains(&canonical) {
            return Ok(());
        }
        if self.visited.len() >= MAX_FILES {
            self.warnings.push(format!(
                "Too many included SSH configuration files; stopped at {}",
                canonical.display()
            ));
            return Ok(());
        }
        self.visited.insert(canonical.clone());
        let text = if root {
            // The user's own config degrades to partial discovery (with a
            // warning naming the limit) instead of failing everything when
            // it exceeds the byte cap or is not valid UTF-8.
            match read_root_capped(&canonical, self.warnings) {
                Ok(text) => text,
                Err(message) => return Err(self.fail(path, root, &message)),
            }
        } else {
            match read_capped(&canonical) {
                Ok(text) => text,
                Err(message) => return Err(self.fail(path, root, &message)),
            }
        };
        let mut in_match = false;
        for line in text.lines() {
            let line = line.trim();
            let Some((directive, rest)) = line.split_once(|c: char| c.is_whitespace() || c == '=')
            else {
                continue;
            };
            let rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '=');
            if directive.eq_ignore_ascii_case("match") {
                // Includes inside a Match block are conditional; we cannot
                // evaluate Match criteria, so they are skipped (see below).
                in_match = true;
                continue;
            }
            if directive.eq_ignore_ascii_case("host") {
                // A Host line ends any Match block.
                in_match = false;
                match shlex::split(rest) {
                    Some(values) => {
                        for value in &values {
                            if ssh::is_valid_alias(value) && !value.contains(['*', '?', '[', ']']) {
                                self.aliases.insert(value.to_owned());
                            }
                        }
                    }
                    None => self.warnings.push(format!(
                        "Skipped a Host line with invalid syntax in {}",
                        canonical.display()
                    )),
                }
                continue;
            }
            if !directive.eq_ignore_ascii_case("include") {
                continue;
            }
            if in_match {
                // Conditional Include: which hosts it applies to depends on
                // Match criteria we do not evaluate. Documented limitation:
                // aliases reachable only through a conditional include are
                // not suggested (the user can still type them manually).
                continue;
            }
            let values = match shlex::split(rest) {
                Some(values) => values,
                None => {
                    self.warnings.push(format!(
                        "Skipped an Include line with invalid syntax in {}",
                        canonical.display()
                    ));
                    continue;
                }
            };
            for value in &values {
                if !expandable_include(value) {
                    // Tokens such as %d, %h or ~user cannot be expanded
                    // without knowing the invoking user/host; suggesting
                    // aliases from a guessed path would be wrong, so skip
                    // (and do not suggest anything from the unexpanded path).
                    self.warnings.push(format!(
                        "Skipped Include with unexpanded token {value:?} in {}",
                        canonical.display()
                    ));
                    continue;
                }
                let include_path = if let Some(relative) = value.strip_prefix("~/") {
                    self.home.join(relative)
                } else if Path::new(value).is_absolute() {
                    PathBuf::from(value)
                } else {
                    base_dir.join(value)
                };
                let pattern = include_path.to_string_lossy();
                let paths = match glob::glob(&pattern) {
                    Ok(paths) => paths,
                    Err(error) => {
                        self.warnings.push(format!(
                            "Skipped Include {value:?} in {}: {error}",
                            canonical.display()
                        ));
                        continue;
                    }
                };
                for path in paths {
                    match path {
                        Ok(path) => {
                            let _ = self.read_config(&path, base_dir, false);
                        }
                        Err(error) => self.warnings.push(format!(
                            "Skipped an included SSH configuration ({value:?} in {}): {error}",
                            canonical.display()
                        )),
                    }
                }
            }
        }
        Ok(())
    }

    fn fail(&mut self, path: &Path, root: bool, message: &str) -> CoreError {
        if root {
            CoreError::IoError {
                message: message.to_owned(),
            }
        } else {
            self.warnings
                .push(format!("Skipped {}: {message}", path.display()));
            CoreError::IoError {
                message: "skipped included SSH configuration".into(),
            }
        }
    }
}

/// Whether an `Include` value can be expanded without session context.
/// `%`-tokens (`%d`, `%h`, …) and `~user` forms are not expandable here.
fn expandable_include(value: &str) -> bool {
    if value.contains('%') {
        return false;
    }
    if let Some(rest) = value.strip_prefix('~') {
        // "~/" and a bare "~" are expandable against the known home.
        return rest.is_empty() || rest.starts_with('/');
    }
    true
}

/// Reads the user's top-level config for discovery. Unlike included files
/// (skipped wholesale when oversized/invalid), an oversized or non-UTF-8 root
/// config is parsed as far as possible — first `MAX_CONFIG_BYTES` bytes,
/// lossily decoded — plus a warning naming the limit/file, so discovery
/// returns a partial alias list instead of losing everything. Other I/O
/// errors still propagate.
fn read_root_capped(path: &Path, warnings: &mut Vec<String>) -> Result<String, String> {
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_CONFIG_BYTES {
        warnings.push(format!(
            "{} exceeds the {MAX_CONFIG_BYTES}-byte discovery limit; only the first {MAX_CONFIG_BYTES} bytes were parsed",
            path.display()
        ));
        return Ok(String::from_utf8_lossy(&bytes[..MAX_CONFIG_BYTES as usize]).into_owned());
    }
    match String::from_utf8(bytes) {
        Ok(text) => Ok(text),
        Err(error) => {
            warnings.push(format!(
                "{} is not valid UTF-8; it was parsed lossily (byte cap {MAX_CONFIG_BYTES})",
                path.display()
            ));
            Ok(String::from_utf8_lossy(error.as_bytes()).into_owned())
        }
    }
}

fn read_capped(path: &Path) -> Result<String, String> {
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_CONFIG_BYTES {
        return Err(format!(
            "{} exceeds the {MAX_CONFIG_BYTES}-byte discovery limit",
            path.display()
        ));
    }
    String::from_utf8(bytes).map_err(|_| format!("{} is not valid UTF-8", path.display()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::fs;

    fn write(path: &Path, content: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    #[test]
    fn only_backend_valid_aliases_are_suggested() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write(
            &home.join(".ssh/config"),
            "Host work user@server höst srv:2222 -bad ok_name-1 *.example\n",
        );
        let (aliases, _) = discover_aliases_from(home, None).unwrap();
        assert_eq!(aliases, vec!["ok_name-1", "work"]);
    }

    #[test]
    fn broken_include_is_non_fatal_and_preserves_partial_aliases() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write(
            &home.join(".ssh/config"),
            "Host before\nInclude broken/*.conf\nHost after\n",
        );
        // A directory where a file is expected: read fails for this include.
        fs::create_dir_all(home.join(".ssh/broken/x.conf")).unwrap();
        let (aliases, warnings) = discover_aliases_from(home, None).unwrap();
        assert_eq!(aliases, vec!["after", "before"]);
        assert!(!warnings.is_empty(), "expected a warning, got none");
    }

    #[test]
    fn oversized_include_is_skipped_with_warning() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write(&home.join(".ssh/config"), "Host kept\nInclude big.conf\n");
        let mut big = vec![b'#'; (MAX_CONFIG_BYTES as usize) + 1];
        big.extend_from_slice(b"\nHost hidden\n");
        fs::write(home.join(".ssh/big.conf"), big).unwrap();
        let (aliases, warnings) = discover_aliases_from(home, None).unwrap();
        assert_eq!(aliases, vec!["kept"]);
        assert!(warnings.iter().any(|w| w.contains("discovery limit")));
    }

    #[test]
    fn conditional_include_and_unexpanded_tokens_are_not_suggested() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write(
            &home.join(".ssh/config"),
            "Host visible\nMatch user bob\nInclude conditional.conf\nHost after-match\nInclude %d/extra.conf\nInclude ~other/extra.conf\n",
        );
        write(&home.join(".ssh/conditional.conf"), "Host conditional\n");
        // A Host line after a Match block ends the block; "after-match" is a
        // normal unconditional host suggestion.
        let (aliases, warnings) = discover_aliases_from(home, None).unwrap();
        assert_eq!(aliases, vec!["after-match", "visible"]);
        assert!(warnings.iter().any(|w| w.contains("unexpanded")));
    }

    #[test]
    fn system_config_is_discovered_with_its_own_include_base() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write(&home.join(".ssh/config"), "Host mine\n");
        let system_dir = temp.path().join("etc-ssh");
        write(
            &system_dir.join("ssh_config"),
            "Host syshost\nInclude conf.d/*.conf\n",
        );
        write(&system_dir.join("conf.d/extra.conf"), "Host extra\n");
        let (aliases, _) =
            discover_aliases_from(home, Some(&system_dir.join("ssh_config"))).unwrap();
        assert_eq!(aliases, vec!["extra", "mine", "syshost"]);
    }

    #[test]
    fn oversized_root_config_is_partial_with_limit_warning() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let mut content = b"Host kept\n".to_vec();
        content.extend(std::iter::repeat_n(b'#', MAX_CONFIG_BYTES as usize));
        content.extend_from_slice(b"\nHost beyond-cap\n");
        fs::create_dir_all(home.join(".ssh")).unwrap();
        fs::write(home.join(".ssh/config"), content).unwrap();
        let (aliases, warnings) = discover_aliases_from(home, None).unwrap();
        assert_eq!(aliases, vec!["kept"]);
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("discovery limit") && w.contains(".ssh")),
            "warnings: {warnings:?}"
        );
    }

    #[test]
    fn invalid_utf8_root_config_is_partial_with_warning() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        fs::create_dir_all(home.join(".ssh")).unwrap();
        fs::write(
            home.join(".ssh/config"),
            b"Host before\n\xff\xfe garbage\nHost after\n",
        )
        .unwrap();
        let (aliases, warnings) = discover_aliases_from(home, None).unwrap();
        assert_eq!(aliases, vec!["after", "before"]);
        assert!(
            warnings.iter().any(|w| w.contains("UTF-8")),
            "warnings: {warnings:?}"
        );
    }
}
