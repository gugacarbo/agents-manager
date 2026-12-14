pub mod antigravity;
pub mod claude_code;
pub mod codex;

use std::path::Path;

use agents_manager_core::build_agent_summary;
use agents_manager_core::domain::{
    AgentDetection, AgentKind, AgentSummary, ConfigCategory, ConfigFileEntry, ConfigFormat,
    ConfigScope,
};

/// Adapter interface for detecting and inspecting a specific coding agent's configuration.
pub trait AgentAdapter: Send + Sync {
    /// Returns the enum identifier for this agent.
    fn kind(&self) -> AgentKind;

    /// Returns the human-readable display name for this agent.
    fn name(&self) -> &'static str;

    /// Detects the agent's configuration under the given `home` directory.
    fn detect(&self, home: &Path) -> AgentSummary;

    /// Detects with an optional Claude config dir override (resolved at the
    /// edge, e.g. from `CLAUDE_CONFIG_DIR`); defaults to `detect`.
    fn detect_with_claude_config_dir(
        &self,
        home: &Path,
        _claude_config_dir: Option<&Path>,
    ) -> AgentSummary {
        self.detect(home)
    }

    /// Discovers native global configuration files under the given home directory.
    fn list_global_configs(&self, home: &Path) -> Vec<ConfigFileEntry>;

    /// Global discovery with an optional Claude config dir override;
    /// defaults to `list_global_configs`.
    fn list_global_configs_with_claude_config_dir(
        &self,
        home: &Path,
        _claude_config_dir: Option<&Path>,
    ) -> Vec<ConfigFileEntry> {
        self.list_global_configs(home)
    }

    /// Detects with an optional Codex home override (resolved at the edge,
    /// e.g. from `CODEX_HOME`); defaults to `detect`. Only the Codex
    /// adapter overrides this.
    fn detect_with_codex_home(&self, home: &Path, _codex_home: Option<&Path>) -> AgentSummary {
        self.detect(home)
    }

    /// Global discovery with an optional Codex home override; defaults to
    /// `list_global_configs`. Only the Codex adapter overrides this.
    fn list_global_configs_with_codex_home(
        &self,
        home: &Path,
        _codex_home: Option<&Path>,
    ) -> Vec<ConfigFileEntry> {
        self.list_global_configs(home)
    }

    /// Discovers native configuration within a project.
    fn list_project_configs(&self, root: &Path) -> Vec<ConfigFileEntry>;

    /// Resolves a canonical sync destination for the given scope, root, category, and slug.
    fn resolve_sync_target(
        &self,
        scope: ConfigScope,
        root: &Path,
        category: ConfigCategory,
        slug: &str,
    ) -> Option<ConfigFileEntry>;

    /// Sync destination honoring an optional Claude config dir override for
    /// the global scope; defaults to `resolve_sync_target`. Only the Claude
    /// Code adapter overrides this.
    fn resolve_sync_target_with_claude_config_dir(
        &self,
        scope: ConfigScope,
        root: &Path,
        category: ConfigCategory,
        slug: &str,
        _claude_config_dir: Option<&Path>,
    ) -> Option<ConfigFileEntry> {
        self.resolve_sync_target(scope, root, category, slug)
    }

    /// Sync destination honoring an optional `CODEX_HOME` override for the
    /// global scope; defaults to `resolve_sync_target`. Only the Codex
    /// adapter overrides this.
    fn resolve_sync_target_with_codex_home(
        &self,
        scope: ConfigScope,
        root: &Path,
        category: ConfigCategory,
        slug: &str,
        _codex_home: Option<&Path>,
    ) -> Option<ConfigFileEntry> {
        self.resolve_sync_target(scope, root, category, slug)
    }

    /// Sync destination dispatching each override to its own adapter (Claude
    /// dir for Claude Code, Codex home for Codex); defaults to the plain
    /// `resolve_sync_target` for every other adapter.
    fn resolve_sync_target_with_config_dirs(
        &self,
        scope: ConfigScope,
        root: &Path,
        category: ConfigCategory,
        slug: &str,
        claude_config_dir: Option<&Path>,
        codex_home: Option<&Path>,
    ) -> Option<ConfigFileEntry> {
        match self.kind() {
            AgentKind::Codex => {
                self.resolve_sync_target_with_codex_home(scope, root, category, slug, codex_home)
            }
            AgentKind::ClaudeCode => self.resolve_sync_target_with_claude_config_dir(
                scope,
                root,
                category,
                slug,
                claude_config_dir,
            ),
            _ => self.resolve_sync_target(scope, root, category, slug),
        }
    }
}

/// Returns instances of all supported agent adapters.
pub fn all_adapters() -> Vec<Box<dyn AgentAdapter>> {
    vec![
        Box::new(claude_code::ClaudeCodeAdapter),
        Box::new(codex::CodexAdapter),
        Box::new(antigravity::AntigravityAdapter),
    ]
}

/// Runs detection for every registered adapter against the provided `home` directory.
pub fn detect_all(home: &Path) -> Vec<AgentSummary> {
    detect_all_with_claude_config_dir(home, None)
}

/// Runs detection honoring an optional Claude config dir override.
pub fn detect_all_with_claude_config_dir(
    home: &Path,
    claude_config_dir: Option<&Path>,
) -> Vec<AgentSummary> {
    detect_all_with_config_dirs(home, claude_config_dir, None)
}

/// Runs detection honoring an optional `CODEX_HOME` override.
pub fn detect_all_with_codex_home(home: &Path, codex_home: Option<&Path>) -> Vec<AgentSummary> {
    detect_all_with_config_dirs(home, None, codex_home)
}

/// Runs detection honoring both optional config-dir overrides: the Claude
/// dir applies to Claude Code, the Codex home only to Codex.
pub fn detect_all_with_config_dirs(
    home: &Path,
    claude_config_dir: Option<&Path>,
    codex_home: Option<&Path>,
) -> Vec<AgentSummary> {
    all_adapters()
        .into_iter()
        .map(|adapter| match adapter.kind() {
            AgentKind::Codex => adapter.detect_with_codex_home(home, codex_home),
            _ => adapter.detect_with_claude_config_dir(home, claude_config_dir),
        })
        .collect()
}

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
fn path_is_utf8(path: &Path) -> bool {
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

/// Discover the native global configuration files for one agent.
pub fn list_agent_configs(kind: AgentKind, home: &Path) -> Vec<ConfigFileEntry> {
    all_adapters()
        .into_iter()
        .find(|adapter| adapter.kind() == kind)
        .map_or_else(Vec::new, |adapter| adapter.list_global_configs(home))
}

/// Global discovery honoring an optional Claude config dir override.
pub fn list_agent_configs_with_claude_config_dir(
    kind: AgentKind,
    home: &Path,
    claude_config_dir: Option<&Path>,
) -> Vec<ConfigFileEntry> {
    list_agent_configs_with_config_dirs(kind, home, claude_config_dir, None)
}

/// Global discovery honoring an optional `CODEX_HOME` override.
pub fn list_agent_configs_with_codex_home(
    kind: AgentKind,
    home: &Path,
    codex_home: Option<&Path>,
) -> Vec<ConfigFileEntry> {
    list_agent_configs_with_config_dirs(kind, home, None, codex_home)
}

/// Global discovery honoring both optional config-dir overrides: the Claude
/// dir applies to Claude Code, the Codex home only to Codex.
pub fn list_agent_configs_with_config_dirs(
    kind: AgentKind,
    home: &Path,
    claude_config_dir: Option<&Path>,
    codex_home: Option<&Path>,
) -> Vec<ConfigFileEntry> {
    all_adapters()
        .into_iter()
        .find(|adapter| adapter.kind() == kind)
        .map_or_else(Vec::new, |adapter| match kind {
            AgentKind::Codex => adapter.list_global_configs_with_codex_home(home, codex_home),
            _ => adapter.list_global_configs_with_claude_config_dir(home, claude_config_dir),
        })
}

/// Discover native configuration files for an agent in a project.
pub fn list_project_configs(kind: AgentKind, root: &Path) -> Vec<ConfigFileEntry> {
    all_adapters()
        .into_iter()
        .find(|adapter| adapter.kind() == kind)
        .map_or_else(Vec::new, |adapter| adapter.list_project_configs(root))
}

/// Resolve a canonical sync destination without accepting caller-provided paths.
pub fn resolve_sync_target(
    agent: AgentKind,
    scope: ConfigScope,
    root: &Path,
    category: ConfigCategory,
    slug: &str,
) -> Option<ConfigFileEntry> {
    if !is_valid_slug(slug) {
        return None;
    }
    all_adapters()
        .into_iter()
        .find(|a| a.kind() == agent)
        .and_then(|a| a.resolve_sync_target(scope, root, category, slug))
}

/// Global sync destination honoring a resolved custom Claude config dir
/// and/or `CODEX_HOME`, each scoped to its own agent (project scope and
/// the other agents keep the plain `resolve_sync_target` mapping). The
/// Tauri local-sync caller in `commands/library.rs` passes the
/// edge-resolved dirs here; SSH targets keep the plain resolver and
/// resolve remotely regardless.
pub fn resolve_sync_target_with_config_dirs(
    agent: AgentKind,
    scope: ConfigScope,
    root: &Path,
    category: ConfigCategory,
    slug: &str,
    claude_config_dir: Option<&Path>,
    codex_home: Option<&Path>,
) -> Option<ConfigFileEntry> {
    if !is_valid_slug(slug) {
        return None;
    }
    all_adapters()
        .into_iter()
        .find(|a| a.kind() == agent)
        .and_then(|a| {
            a.resolve_sync_target_with_config_dirs(
                scope,
                root,
                category,
                slug,
                claude_config_dir,
                codex_home,
            )
        })
}

/// Global sync destination honoring a resolved `CODEX_HOME` override.
pub fn resolve_sync_target_with_codex_home(
    agent: AgentKind,
    scope: ConfigScope,
    root: &Path,
    category: ConfigCategory,
    slug: &str,
    codex_home: Option<&Path>,
) -> Option<ConfigFileEntry> {
    resolve_sync_target_with_config_dirs(agent, scope, root, category, slug, None, codex_home)
}

/// Global sync destination honoring a resolved `CLAUDE_CONFIG_DIR` override.
pub fn resolve_sync_target_with_claude_config_dir(
    agent: AgentKind,
    scope: ConfigScope,
    root: &Path,
    category: ConfigCategory,
    slug: &str,
    claude_config_dir: Option<&Path>,
) -> Option<ConfigFileEntry> {
    resolve_sync_target_with_config_dirs(
        agent,
        scope,
        root,
        category,
        slug,
        claude_config_dir,
        None,
    )
}

/// Reject symlink traversal in destination ancestors, while leaving the final link
/// (or skill directory link) for the sync engine to validate.
pub fn safe_sync_target(root: &Path, target: &Path, skill: bool) -> bool {
    let Some(parent) = target.parent() else {
        return false;
    };
    let ancestor = if skill {
        parent.parent().unwrap_or(parent)
    } else {
        parent
    };
    ancestor == root || safe_relative(root, ancestor)
}

/// Resolves `path` canonically when it exists; for a missing file (a
/// discovered `exists=false` entry being created through the UI) resolves
/// the parent directory and re-appends the file name, so a symlink whose
/// canonical target stays under the root still resolves inside it.
fn has_parent_component(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
}

/// Fail-closed resolution: a missing file resolves through the nearest
/// ancestor that canonicalizes, with the remaining suffix re-appended —
/// so a discovered entry under an absent subdirectory (e.g. a project
/// without `.claude/` yet) still resolves inside its root. When an
/// *existing* suffix component is a symlink (checked with `lstat`, so a
/// dangling/pending symlink counts), return `None` instead of the
/// lexical spelling — a pending symlinked parent pointing outside must
/// never authorize by lexical fallback. Likewise, an existing ancestor
/// or suffix component that is not a directory (a regular file used as a
/// path component) returns `None`: downstream would fail visibly anyway,
/// but a file component must not authorize by lexical fallback either.
fn resolved_path(path: &Path) -> Option<std::path::PathBuf> {
    if let Ok(canonical) = path.canonicalize() {
        return Some(canonical);
    }
    for ancestor in path.ancestors().skip(1) {
        let Ok(canonical_ancestor) = ancestor.canonicalize() else {
            continue;
        };
        if !canonical_ancestor.is_dir() {
            continue;
        }
        let suffix = path.strip_prefix(ancestor).ok()?;
        let mut current = ancestor.to_path_buf();
        for component in suffix.components() {
            if !matches!(component, std::path::Component::Normal(name) if !name.is_empty()) {
                return None;
            }
            current.push(component.as_os_str());
            if let Ok(metadata) = std::fs::symlink_metadata(&current)
                && (metadata.file_type().is_symlink() || !metadata.is_dir())
            {
                return None;
            }
        }
        return Some(canonical_ancestor.join(suffix));
    }
    None
}

/// Resolve a path only when it belongs to a registered project and is discovered.
pub fn allowed_project_config(
    roots: &[std::path::PathBuf],
    path: &Path,
) -> Option<ConfigFileEntry> {
    // Platforms such as macOS report canonical roots (/private/var) while
    // callers may register either form. Resolve the root itself, reject a
    // symlinked root, then match the discovered entry by its resolved path.
    // Resolution (not `safe_relative`) is what admits a symlink whose
    // canonical target stays under the root — mirroring into the global
    // `allowed_config` below — while a symlinked root stays rejected.
    // Missing discovered files resolve via their parent so they can be
    // created through the UI (`exists=false` entries are openable).
    if has_parent_component(path) {
        return None;
    }
    let requested = resolved_path(path)?;
    roots
        .iter()
        .filter_map(|root| {
            if std::fs::symlink_metadata(root)
                .is_ok_and(|metadata| metadata.file_type().is_symlink())
            {
                return None;
            }
            let canonical_root = root.canonicalize().ok()?;
            if !requested.starts_with(&canonical_root) {
                return None;
            }
            Some(canonical_root)
        })
        .flat_map(|root| {
            [
                AgentKind::ClaudeCode,
                AgentKind::Codex,
                AgentKind::Antigravity,
            ]
            .into_iter()
            .flat_map(move |kind| list_project_configs(kind, &root))
        })
        .find(|entry| {
            let entry_path = Path::new(&entry.path);
            entry_path == path || resolved_path(entry_path).is_some_and(|r| r == requested)
        })
}

fn safe_relative(root: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(root) else {
        return false;
    };
    let mut current = root.to_path_buf();
    for component in relative.components() {
        if !matches!(component, std::path::Component::Normal(_)) {
            return false;
        }
        current.push(component);
        if std::fs::symlink_metadata(&current)
            .is_ok_and(|metadata| metadata.file_type().is_symlink())
        {
            return false;
        }
    }
    true
}

pub(crate) fn is_valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

pub(crate) fn build_config_entry(
    root: &Path,
    agent: AgentKind,
    category: ConfigCategory,
    format: ConfigFormat,
    relative: &str,
) -> ConfigFileEntry {
    let path = root.join(relative);
    entry_from_path(root, agent, category, format, &path)
}

/// Builds an entry from the original `PathBuf` (never round-tripped through a
/// lossy string) for the usable probe, but `exists` additionally requires
/// the path to be valid UTF-8: a non-round-trippable `path: String` must
/// never advertise `exists=true` for a file the transport cannot denote
/// (Configs honestly shows `exists=false`; detection surfaces the
/// present-but-unusable state as `Unavailable` via the probes).
pub(crate) fn entry_from_path(
    root: &Path,
    agent: AgentKind,
    category: ConfigCategory,
    format: ConfigFormat,
    path: &Path,
) -> ConfigFileEntry {
    ConfigFileEntry {
        agent,
        category,
        format,
        label: path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        ),
        path: path.to_string_lossy().into_owned(),
        exists: usable_file(root, path) && path_is_utf8(path),
    }
}

pub(crate) fn build_skill_sync_entry(
    root: &Path,
    agent: AgentKind,
    skills_dir: &str,
    slug: &str,
) -> Option<ConfigFileEntry> {
    if !is_valid_slug(slug) {
        return None;
    }
    Some(build_config_entry(
        root,
        agent,
        ConfigCategory::Skills,
        ConfigFormat::Markdown,
        &format!("{skills_dir}/{slug}/SKILL.md"),
    ))
}

pub(crate) fn add(
    entries: &mut Vec<ConfigFileEntry>,
    home: &Path,
    agent: AgentKind,
    category: ConfigCategory,
    format: ConfigFormat,
    relative: &str,
) {
    entries.push(build_config_entry(home, agent, category, format, relative));
}

pub(crate) fn add_children(
    entries: &mut Vec<ConfigFileEntry>,
    home: &Path,
    agent: AgentKind,
    category: ConfigCategory,
    relative: &str,
    skills: bool,
) {
    let Ok(children) = std::fs::read_dir(home.join(relative)) else {
        return;
    };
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
        // Coherent with `allowed_config`: symlinked skill dirs/files are
        // excluded instead of being advertised as existing.
        if !usable_file(home, &path) || (!skills && path.extension().is_none_or(|ext| ext != "md"))
        {
            continue;
        }
        entries.push(entry_from_path(
            home,
            agent,
            category,
            ConfigFormat::Markdown,
            &path,
        ));
    }
}

/// Resolve only an exact discovered path, rejecting symbolic-link traversal.
pub fn allowed_config(home: &Path, path: &Path) -> Option<ConfigFileEntry> {
    allowed_config_with_claude_config_dir(home, path, None)
}

/// Like `allowed_config`, additionally accepting exact discovered entries
/// under a custom Claude config dir.
///
/// Authorization aligns with the project rule (`allowed_project_config`):
/// a path is accepted when its *resolved* form (canonical target for an
/// existing symlink, canonical parent + name for a missing file) stays
/// under the canonical home and matches a discovered entry by resolved
/// path. The discovered `entry.exists` keeps the stricter round-1 rule
/// (usable = file with no symlink component), so a symlinked config is
/// readable/savable through the link — and `save_config` canonicalizes
/// before persisting, preserving the link — without being advertised or
/// detected as usable evidence. Symlinks escaping home stay rejected.
pub fn allowed_config_with_claude_config_dir(
    home: &Path,
    path: &Path,
    claude_config_dir: Option<&Path>,
) -> Option<ConfigFileEntry> {
    allowed_config_with_config_dirs(home, path, claude_config_dir, None)
}

/// Like `allowed_config`, additionally accepting exact discovered entries
/// under a custom Codex home (`CODEX_HOME`), scoped to that resolved dir.
pub fn allowed_config_with_codex_home(
    home: &Path,
    path: &Path,
    codex_home: Option<&Path>,
) -> Option<ConfigFileEntry> {
    allowed_config_with_config_dirs(home, path, None, codex_home)
}

/// Like `allowed_config`, additionally accepting exact discovered entries
/// under a custom Claude config dir and/or a custom Codex home, each scoped
/// to its own resolved dir (siblings of those dirs stay unauthorized).
pub fn allowed_config_with_config_dirs(
    home: &Path,
    path: &Path,
    claude_config_dir: Option<&Path>,
    codex_home: Option<&Path>,
) -> Option<ConfigFileEntry> {
    // A symlinked custom root is never followed (parity with the default
    // symlink-is-unusable rule): dropping it here also keeps the branches
    // below from resurrecting its entries through home-relative matching.
    let claude_config_dir = claude_config_dir.filter(|dir| !is_symlinked_root(dir));
    let codex_home = codex_home.filter(|dir| !is_symlinked_root(dir));
    // Lexical `..` spellings stay rejected even when they resolve inside
    // home; confinement decisions use resolved paths, not traversal tricks.
    if has_parent_component(path) {
        return None;
    }
    if safe_relative(home, path)
        && let Some(entry) = [
            AgentKind::ClaudeCode,
            AgentKind::Codex,
            AgentKind::Antigravity,
        ]
        .into_iter()
        .flat_map(|kind| {
            list_agent_configs_with_config_dirs(kind, home, claude_config_dir, codex_home)
        })
        .find(|entry| Path::new(&entry.path) == path)
    {
        return Some(entry);
    }
    let requested = resolved_path(path)?;
    if let Ok(canonical_home) = home.canonicalize()
        && requested.starts_with(&canonical_home)
        && let Some(entry) = [
            AgentKind::ClaudeCode,
            AgentKind::Codex,
            AgentKind::Antigravity,
        ]
        .into_iter()
        .flat_map(|kind| {
            list_agent_configs_with_config_dirs(kind, home, claude_config_dir, codex_home)
        })
        .find(|entry| {
            let entry_path = Path::new(&entry.path);
            entry_path == path || resolved_path(entry_path).is_some_and(|r| r == requested)
        })
    {
        return Some(entry);
    }
    // Same fail-closed-but-absent-tolerant resolution as `requested` for
    // each custom dir: a dir that does not exist yet (pending creation)
    // resolves via its nearest existing ancestor, while a pending
    // symlinked dir is rejected by `resolved_path`'s existing-suffix rule.
    // Authorization is scoped to the resolved custom dir only — siblings
    // under the same parent are never opened by this branch.
    let in_custom_dir = |dir: &Path, entries: Vec<ConfigFileEntry>| {
        // Symlinked custom roots are rejected outright (see above), even
        // when their canonical target would stay in scope.
        if is_symlinked_root(dir) {
            return None;
        }
        let canonical_dir = resolved_path(dir)?;
        if !requested.starts_with(&canonical_dir) {
            return None;
        }
        entries.into_iter().find(|entry| {
            let entry_path = Path::new(&entry.path);
            entry_path == path || resolved_path(entry_path).is_some_and(|r| r == requested)
        })
    };
    if let Some(dir) = claude_config_dir
        && let Some(entry) = in_custom_dir(
            dir,
            list_agent_configs_with_claude_config_dir(AgentKind::ClaudeCode, home, Some(dir)),
        )
    {
        return Some(entry);
    }
    if let Some(dir) = codex_home
        && let Some(entry) = in_custom_dir(
            dir,
            list_agent_configs_with_codex_home(AgentKind::Codex, home, Some(dir)),
        )
    {
        return Some(entry);
    }
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn detect_all_returns_all_agents_when_none_present() {
        let temp = tempdir().unwrap();
        let summaries = detect_all(temp.path());

        assert_eq!(summaries.len(), 3);
        assert!(
            summaries
                .iter()
                .all(|summary| summary.detection == AgentDetection::Missing)
        );
    }

    #[test]
    fn detect_all_reports_detected_agents_only() {
        let temp = tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".claude")).unwrap();
        fs::write(temp.path().join(".claude/settings.json"), "{}").unwrap();
        fs::create_dir_all(temp.path().join(".gemini/config")).unwrap();
        fs::write(temp.path().join(".gemini/config/config.json"), "{}").unwrap();

        let summaries = detect_all(temp.path());
        assert_eq!(summaries.len(), 3);

        let claude = summaries
            .iter()
            .find(|s| s.kind == AgentKind::ClaudeCode)
            .unwrap();
        assert!(claude.detection.config_path().unwrap().ends_with(".claude"));

        let codex = summaries
            .iter()
            .find(|s| s.kind == AgentKind::Codex)
            .unwrap();
        assert_eq!(codex.detection, AgentDetection::Missing);

        let antigravity = summaries
            .iter()
            .find(|s| s.kind == AgentKind::Antigravity)
            .unwrap();
        assert!(
            antigravity
                .detection
                .config_path()
                .unwrap()
                .ends_with(".gemini/config")
        );
    }

    #[test]
    fn resolve_sync_target_maps_all_agent_scope_category_pairs() {
        let root = tempdir().unwrap();
        let slug = "my_skill-1";
        let cases = [
            (
                AgentKind::ClaudeCode,
                ConfigScope::Global,
                ConfigCategory::Mcps,
                ".claude.json",
                ConfigFormat::Json,
            ),
            (
                AgentKind::ClaudeCode,
                ConfigScope::Project,
                ConfigCategory::Mcps,
                ".mcp.json",
                ConfigFormat::Json,
            ),
            (
                AgentKind::ClaudeCode,
                ConfigScope::Global,
                ConfigCategory::Settings,
                ".claude/settings.json",
                ConfigFormat::Json,
            ),
            (
                AgentKind::ClaudeCode,
                ConfigScope::Project,
                ConfigCategory::Settings,
                ".claude/settings.json",
                ConfigFormat::Json,
            ),
            (
                AgentKind::ClaudeCode,
                ConfigScope::Global,
                ConfigCategory::Rules,
                ".claude/CLAUDE.md",
                ConfigFormat::Markdown,
            ),
            (
                AgentKind::ClaudeCode,
                ConfigScope::Project,
                ConfigCategory::Rules,
                "CLAUDE.md",
                ConfigFormat::Markdown,
            ),
            (
                AgentKind::ClaudeCode,
                ConfigScope::Global,
                ConfigCategory::Skills,
                ".claude/skills/my_skill-1/SKILL.md",
                ConfigFormat::Markdown,
            ),
            (
                AgentKind::ClaudeCode,
                ConfigScope::Project,
                ConfigCategory::Skills,
                ".claude/skills/my_skill-1/SKILL.md",
                ConfigFormat::Markdown,
            ),
            (
                AgentKind::Codex,
                ConfigScope::Global,
                ConfigCategory::Mcps,
                ".codex/config.toml",
                ConfigFormat::Toml,
            ),
            (
                AgentKind::Codex,
                ConfigScope::Project,
                ConfigCategory::Mcps,
                ".codex/config.toml",
                ConfigFormat::Toml,
            ),
            (
                AgentKind::Codex,
                ConfigScope::Global,
                ConfigCategory::Settings,
                ".codex/config.toml",
                ConfigFormat::Toml,
            ),
            (
                AgentKind::Codex,
                ConfigScope::Project,
                ConfigCategory::Settings,
                ".codex/config.toml",
                ConfigFormat::Toml,
            ),
            (
                AgentKind::Codex,
                ConfigScope::Global,
                ConfigCategory::Rules,
                ".codex/AGENTS.md",
                ConfigFormat::Markdown,
            ),
            (
                AgentKind::Codex,
                ConfigScope::Project,
                ConfigCategory::Rules,
                "AGENTS.md",
                ConfigFormat::Markdown,
            ),
            (
                AgentKind::Codex,
                ConfigScope::Global,
                ConfigCategory::Skills,
                ".codex/skills/my_skill-1/SKILL.md",
                ConfigFormat::Markdown,
            ),
            (
                AgentKind::Codex,
                ConfigScope::Project,
                ConfigCategory::Skills,
                ".agents/skills/my_skill-1/SKILL.md",
                ConfigFormat::Markdown,
            ),
            (
                AgentKind::Antigravity,
                ConfigScope::Global,
                ConfigCategory::Mcps,
                ".gemini/config/mcp_config.json",
                ConfigFormat::Json,
            ),
            (
                AgentKind::Antigravity,
                ConfigScope::Project,
                ConfigCategory::Mcps,
                ".gemini/mcp_config.json",
                ConfigFormat::Json,
            ),
            (
                AgentKind::Antigravity,
                ConfigScope::Global,
                ConfigCategory::Settings,
                ".gemini/config/config.json",
                ConfigFormat::Json,
            ),
            (
                AgentKind::Antigravity,
                ConfigScope::Project,
                ConfigCategory::Settings,
                ".gemini/settings.json",
                ConfigFormat::Json,
            ),
            (
                AgentKind::Antigravity,
                ConfigScope::Global,
                ConfigCategory::Rules,
                ".gemini/GEMINI.md",
                ConfigFormat::Markdown,
            ),
            (
                AgentKind::Antigravity,
                ConfigScope::Project,
                ConfigCategory::Rules,
                ".gemini/GEMINI.md",
                ConfigFormat::Markdown,
            ),
            (
                AgentKind::Antigravity,
                ConfigScope::Global,
                ConfigCategory::Skills,
                ".gemini/config/skills/my_skill-1/SKILL.md",
                ConfigFormat::Markdown,
            ),
            (
                AgentKind::Antigravity,
                ConfigScope::Project,
                ConfigCategory::Skills,
                ".gemini/skills/my_skill-1/SKILL.md",
                ConfigFormat::Markdown,
            ),
        ];

        for (agent, scope, category, relative, format) in cases {
            let entry = resolve_sync_target(agent, scope, root.path(), category, slug).unwrap();
            assert_eq!(entry.agent, agent);
            assert_eq!(entry.category, category);
            assert_eq!(entry.format, format);
            assert_eq!(entry.path, root.path().join(relative).to_string_lossy());
        }
    }

    #[test]
    fn resolve_sync_target_antigravity_global_settings_fallback() {
        let root = tempdir().unwrap();

        let default_entry = resolve_sync_target(
            AgentKind::Antigravity,
            ConfigScope::Global,
            root.path(),
            ConfigCategory::Settings,
            "example",
        )
        .unwrap();
        assert!(default_entry.path.ends_with(".gemini/config/config.json"));

        fs::create_dir_all(root.path().join(".gemini")).unwrap();
        fs::write(root.path().join(".gemini/settings.json"), "{}").unwrap();
        let legacy_entry = resolve_sync_target(
            AgentKind::Antigravity,
            ConfigScope::Global,
            root.path(),
            ConfigCategory::Settings,
            "example",
        )
        .unwrap();
        assert!(legacy_entry.path.ends_with(".gemini/settings.json"));

        fs::create_dir_all(root.path().join(".gemini/config")).unwrap();
        fs::write(root.path().join(".gemini/config/config.json"), "{}").unwrap();
        let config_entry = resolve_sync_target(
            AgentKind::Antigravity,
            ConfigScope::Global,
            root.path(),
            ConfigCategory::Settings,
            "example",
        )
        .unwrap();
        assert!(config_entry.path.ends_with(".gemini/config/config.json"));
    }

    #[cfg(unix)]
    #[test]
    fn fifo_candidate_is_unusable_and_never_blocks() {
        let temp = tempdir().unwrap();
        let fifo = temp.path().join("settings.json");
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if !made {
            return;
        }
        // usable_file/unavailable_reason open O_NONBLOCK and validate on
        // the fd: reaching these assertions at all proves neither blocked
        // on the FIFO (a blocking open would hang the test binary).
        assert!(!usable_file(temp.path(), &fifo));
        let entry = entry_from_path(
            temp.path(),
            AgentKind::ClaudeCode,
            ConfigCategory::Settings,
            ConfigFormat::Json,
            &fifo,
        );
        assert!(!entry.exists);
        assert!(
            unavailable_reason(&[], std::slice::from_ref(&fifo))
                .is_some_and(|reason| reason.contains("settings.json"))
        );
    }

    #[test]
    fn resolve_sync_target_rejects_invalid_slugs() {
        let root = tempdir().unwrap();
        for bad in ["", "../escape", "nested/skill", "UpperCase", "bad.dot"] {
            assert!(
                resolve_sync_target(
                    AgentKind::ClaudeCode,
                    ConfigScope::Global,
                    root.path(),
                    ConfigCategory::Skills,
                    bad,
                )
                .is_none(),
                "expected None for slug {bad:?}"
            );
            assert!(
                resolve_sync_target(
                    AgentKind::Codex,
                    ConfigScope::Global,
                    root.path(),
                    ConfigCategory::Mcps,
                    bad,
                )
                .is_none(),
                "expected None for slug {bad:?}"
            );
        }
    }
}
