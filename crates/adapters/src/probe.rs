use std::path::Path;

use agents_manager_core::build_agent_summary;
use agents_manager_core::domain::{AgentDetection, AgentKind, AgentSummary, ConfigFileEntry};

use crate::authorize::safe_relative;

/// Single "usable" rule shared by discovery, detection and authorization:
/// a path counts only when it exists as a file/dir and no component under
/// `root` (inclusive) is a symlink — the same rejection `allowed_config`
/// applies via `safe_relative` — and the file can actually be opened for
/// reading (metadata alone is not enough: a `chmod 000` settings file is
/// present but unusable, so it must not sell `Detected`). The open is
/// open+close only, never a read, so large files cost nothing. Non-UTF-8
/// paths are rendered lossily for the `String` transport instead of
/// degrading detection to "missing" (see `detect_from_usable_global_entries`).
/// `O_NONBLOCK` flag value per Unix flavor (std exposes no constant and
/// this crate carries no `libc` dependency; Linux-first, macOS second).
#[cfg(all(unix, any(target_os = "linux", target_os = "android")))]
const O_NONBLOCK_FLAG: i32 = 0o4000;
#[cfg(all(
    unix,
    any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd"
    )
))]
const O_NONBLOCK_FLAG: i32 = 0x04;
#[cfg(all(
    unix,
    not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd"
    ))
))]
const O_NONBLOCK_FLAG: i32 = 0;

/// Opens `path` read-only without ever blocking on a FIFO/device special
/// file (TOCTOU-safe probe): on Unix the open carries `O_NONBLOCK`, so a
/// path swapped for a FIFO between the symlink check and the open returns
/// immediately and the caller validates the file type on the opened fd
/// (`fstat`) instead of trusting a pre-open `is_file()` stat. Windows has
/// no FIFO semantics, so the plain open is kept there.
pub(crate) fn open_probe_file(path: &Path) -> std::io::Result<std::fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(O_NONBLOCK_FLAG)
            .open(path)
    }
    #[cfg(not(unix))]
    {
        std::fs::File::open(path)
    }
}

/// Whether `dir`'s final component is a symlink (lstat, never followed).
pub(crate) fn is_symlinked_root(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

/// A symlinked custom config root (e.g. `CODEX_HOME` / `CLAUDE_CONFIG_DIR`
/// pointing through a link) is not followed: entries lexically under it
/// are forced `exists=false`, parity with the default `~/.codex` symlink
/// case, which discovery already reports unusable. Entries outside `dir`
/// (e.g. Claude's home-level `.claude.json`) keep their own verdict.
pub(crate) fn reject_symlinked_root_entries(dir: &Path, entries: &mut [ConfigFileEntry]) {
    if !is_symlinked_root(dir) {
        return;
    }
    for entry in entries {
        if Path::new(&entry.path).starts_with(dir) {
            entry.exists = false;
        }
    }
}

pub(crate) fn usable_file(root: &Path, path: &Path) -> bool {
    if !safe_relative(root, path) {
        return false;
    }
    // No pre-open `is_file()`: open non-blocking (Unix) and validate the
    // type on the opened fd, so a FIFO swapped in after the symlink check
    // cannot block the probe and never counts as a regular file.
    match open_probe_file(path) {
        Ok(file) => file.metadata().is_ok_and(|metadata| metadata.is_file()),
        Err(_) => false,
    }
}

/// Whether a real `PathBuf` survives the `String` transport: a valid-UTF-8
/// path serializes exactly; a non-UTF-8 path is lossy-rendered and no longer
/// denotes the same file.
pub(crate) fn path_is_utf8(path: &Path) -> bool {
    path.to_str().is_some()
}

/// Whether a discovered entry's transported `path: String` still denotes the
/// real file. Only a lossy rendering (replacement characters) whose literal
/// path does not exist fails the round-trip; a legitimate U+FFFD in a UTF-8
/// name denotes itself and passes.
fn entry_path_roundtrips(entry: &ConfigFileEntry) -> bool {
    !entry.path.contains('\u{fffd}') || std::fs::symlink_metadata(&entry.path).is_ok()
}

/// Probe candidate paths for a present-but-unusable state: a candidate
/// that exists (via `symlink_metadata`) but is a symlink, has the wrong
/// shape (file where a directory is expected or vice versa), cannot be
/// stat'ed/read (e.g. permission denied, or a regular file that cannot be
/// opened — open+close only, never a read), is not valid UTF-8 (its `String`
/// transport would not denote the real file), or — for directories that are
/// listed (`skills`, `rules`, anchors) — cannot be `read_dir`. Genuine
/// absence (`NotFound`, including under a missing parent) yields `None`
/// so plain absence stays `Missing`, never `Unavailable`. Symlink final
/// components are reported here (detection is `Unavailable`) while the
/// discovered entry keeps `exists=false` per the round-1 usable rule.
pub(crate) fn unavailable_reason(
    dirs: &[std::path::PathBuf],
    files: &[std::path::PathBuf],
) -> Option<String> {
    for dir in dirs {
        match std::fs::symlink_metadata(dir) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Some(format!("{}: {err}", dir.display())),
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Some(format!("{} is a symbolic link", dir.display()));
            }
            Ok(metadata) if !metadata.is_dir() => {
                return Some(format!("{} is not a directory", dir.display()));
            }
            Ok(_) => {
                if let Err(err) = std::fs::read_dir(dir)
                    && err.kind() != std::io::ErrorKind::NotFound
                {
                    return Some(format!("{}: {err}", dir.display()));
                }
            }
        }
    }
    for file in files {
        match std::fs::symlink_metadata(file) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Some(format!("{}: {err}", file.display())),
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Some(format!("{} is a symbolic link", file.display()));
            }
            // Open+close only, then validate on the opened fd: a candidate
            // that cannot be opened (e.g. chmod 000) is present but
            // unusable, never optimistic Detected; a FIFO/device swapped
            // in after the lstat also lands here and its non-blocking open
            // returns at once, with the fd metadata rejecting the shape.
            Ok(_) => match open_probe_file(file) {
                Err(err) => return Some(format!("{}: {err}", file.display())),
                Ok(opened) => match opened.metadata() {
                    Err(err) => return Some(format!("{}: {err}", file.display())),
                    Ok(metadata) if !metadata.is_file() => {
                        return Some(format!("{} is not a file", file.display()));
                    }
                    Ok(_) if !path_is_utf8(file) => {
                        return Some(format!("{}: path is not valid UTF-8", file.display()));
                    }
                    Ok(_) => {}
                },
            },
        }
    }
    None
}

/// Probe listed children (`skills`/`rules`) for a usable-but-non-UTF-8
/// file: such an entry is listed with `exists=false` (its `String`
/// transport cannot denote the real file), so without this probe a lone
/// non-UTF-8 skill would collapse detection to `Missing` instead of
/// `Unavailable`. Only children that are usable files count — absence or
/// plain unusable shapes stay the caller's/`unavailable_reason` business.
pub(crate) fn non_utf8_usable_child_reason(
    base: &Path,
    relative: &str,
    skills: bool,
) -> Option<String> {
    let children = std::fs::read_dir(base.join(relative)).ok()?;
    let mut paths: Vec<_> = children
        .filter_map(Result::ok)
        .map(|child| child.path())
        .collect();
    paths.sort();
    for child in paths {
        let path = if skills {
            child.join("SKILL.md")
        } else {
            child
        };
        if usable_file(base, &path) && !path_is_utf8(&path) {
            return Some(format!("{}: path is not valid UTF-8", path.display()));
        }
    }
    None
}

/// Builds a summary whose detection derives from at least one usable
/// managed global file (`entry.exists`, the same rule authorization uses).
/// An empty anchor directory alone is not evidence (`Missing`). When no
/// usable entry exists but `unavailable` carries a probe reason (present
/// but wrong shape / unreadable candidate), the summary is `Unavailable`
/// instead of collapsing into `Missing`. A usable entry wins over a
/// probe reason elsewhere (partial breakage elsewhere stays visible as
/// `exists=false` in Configs; there is no `warnings[]` channel in
/// `AgentSummary` yet). The winning evidence is the first *round-tripping*
/// usable entry: an earlier usable entry whose serializable `path: String`
/// cannot denote the real file (non-UTF-8 name rendered lossily) must not
/// shadow a later round-tripping one, and when no usable entry round-trips
/// detection is `Unavailable` (UTF-8 reason) instead of selling a broken
/// `Detected` path. Since `entry_from_path` now births non-UTF-8 entries
/// with `exists=false`, that residual branch is defensive; adapters also
/// feed `unavailable` with `non_utf8_usable_child_reason` probes so a lone
/// non-UTF-8 skill stays `Unavailable`, never `Missing`. `include` lets an adapter exclude
/// entries that are not its own evidence (e.g. the legacy Gemini CLI
/// settings file for Antigravity); `config_path_for` maps the first usable
/// entry to the reported path (anchor dir when the evidence lives under
/// it, otherwise the evidence file itself).
pub(crate) fn detect_from_usable_global_entries(
    kind: AgentKind,
    name: &'static str,
    entries: &[ConfigFileEntry],
    include: impl Fn(&ConfigFileEntry) -> bool,
    config_path_for: impl Fn(&ConfigFileEntry) -> String,
    unavailable: Option<String>,
) -> AgentSummary {
    let usable: Vec<&ConfigFileEntry> = entries
        .iter()
        .filter(|entry| entry.exists && include(entry))
        .collect();
    let evidence = usable
        .iter()
        .find(|entry| entry_path_roundtrips(entry))
        .copied();
    let detection = match evidence {
        Some(entry) => AgentDetection::Detected {
            path: config_path_for(entry),
        },
        None => match usable.first() {
            // Some usable evidence exists but none round-trips.
            Some(entry) => AgentDetection::Unavailable {
                reason: format!("{}: path is not valid UTF-8", entry.path),
            },
            None => match unavailable {
                Some(reason) => AgentDetection::Unavailable { reason },
                None => AgentDetection::Missing,
            },
        },
    };
    build_agent_summary(kind, name, detection)
}
