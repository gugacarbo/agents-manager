//! Resolves user shell environment variables and `PATH` for desktop-launched sessions.
//!
//! When the app is launched from a Linux desktop launcher (GNOME/AppImage/deb) rather than a
//! terminal, its process environment comes from `systemd --user` and misses `PATH` entries (such as
//! `~/.local/bin`, nvm, bun, cargo) and exported variables defined in `~/.zshrc`, `~/.bashrc`, or
//! `~/.profile`. Probing the user's login shell through [`HostCommandExt::host_env`] recovers both
//! without inheriting AppImage library overrides.

use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    io::Read,
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::PermissionsExt,
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Mutex, OnceLock,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use agents_manager_core::host_command::HostCommandExt;

const START_SENTINEL: &[u8] = b"__AGENTS_MANAGER_ENV_START__\0";
const END_SENTINEL: &[u8] = b"__AGENTS_MANAGER_ENV_END__\0";
const ENV_SCRIPT: &str =
    "printf '__AGENTS_MANAGER_ENV_START__\\0'; env -0; printf '__AGENTS_MANAGER_ENV_END__\\0'";
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(20);
const MAX_OUTPUT_BYTES: u64 = 2 * 1024 * 1024;
const CACHE_TTL: Duration = Duration::from_secs(5 * 60);
/// How soon a failed probe is tried again while the previous environment is still served.
const RETRY_TTL: Duration = Duration::from_secs(5);

const FALLBACK_SHELLS: [&str; 3] = ["/bin/zsh", "/bin/bash", "/bin/sh"];
const USER_BIN_FALLBACKS: [&str; 5] = [
    ".local/bin",
    ".codex/packages/standalone/current/bin",
    ".bun/bin",
    ".npm-global/bin",
    ".cargo/bin",
];

#[derive(Default)]
struct ShellEnvCache {
    vars: Option<HashMap<OsString, OsString>>,
    next_probe: Option<Instant>,
}

fn cache() -> &'static Mutex<ShellEnvCache> {
    static CACHE: OnceLock<Mutex<ShellEnvCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(ShellEnvCache::default()))
}

/// Reads an environment variable from the current process first, falling back to the user's shell
/// environment when unset or empty.
pub(crate) fn var(name: &str) -> Option<String> {
    if let Ok(value) = std::env::var(name)
        && !value.is_empty()
    {
        return Some(value);
    }
    let key = OsStr::new(name);
    with_cached_shell_env(|vars| {
        vars.get(key)
            .and_then(|value| value.to_str())
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
    })
}

/// Returns `true` when `program` already contains a path separator (explicit path, not a bare name).
pub(crate) fn has_path_separator(program: &OsStr) -> bool {
    program.as_bytes().contains(&b'/')
}

/// Returns a deduplicated `PATH` combining the user's shell `PATH`, the current process `PATH`
/// (with AppImage `$APPDIR` entries removed), and common user binary directories.
pub(crate) fn merged_path() -> Option<OsString> {
    let shell_path = with_cached_shell_env(|vars| vars.get(OsStr::new("PATH")).cloned());
    let process_path = std::env::var_os("PATH");
    let appdir = std::env::var_os("APPDIR").filter(|value| !value.is_empty());
    let home = std::env::var_os("HOME").map(PathBuf::from);
    merge_path_entries(
        shell_path.as_deref(),
        process_path.as_deref(),
        appdir.as_deref(),
        home.as_deref(),
    )
}

/// Resolves a bare executable name against [`merged_path`], returning `program` unchanged when it
/// already contains a path separator or cannot be located.
pub(crate) fn resolve_executable(program: &OsStr) -> OsString {
    if program.is_empty() || has_path_separator(program) {
        return program.to_os_string();
    }
    let Some(path_env) = merged_path() else {
        return program.to_os_string();
    };
    find_executable_in_path(program, &path_env)
        .map(PathBuf::into_os_string)
        .unwrap_or_else(|| program.to_os_string())
}

fn with_cached_shell_env<T>(
    read: impl FnOnce(&HashMap<OsString, OsString>) -> Option<T>,
) -> Option<T> {
    let mut guard = cache().lock().ok()?;
    refresh_cache(&mut guard, Instant::now(), probe_user_shell);
    guard.vars.as_ref().and_then(read)
}

fn refresh_cache(
    cache: &mut ShellEnvCache,
    now: Instant,
    probe: impl FnOnce() -> Option<HashMap<OsString, OsString>>,
) {
    let expired = cache.next_probe.is_none_or(|next| now >= next);
    if cache.vars.is_some() && !expired {
        return;
    }
    let ttl = match probe() {
        Some(probed) => {
            cache.vars = Some(probed);
            CACHE_TTL
        }
        None => RETRY_TTL,
    };
    // Counted from the end of the probe, which can itself take several seconds.
    cache.next_probe = Some(now.max(Instant::now()) + ttl);
}

fn resolve_user_shell() -> Option<PathBuf> {
    if let Some(shell) = std::env::var_os("SHELL").filter(|value| !value.is_empty()) {
        let path = PathBuf::from(shell);
        if path.is_file() {
            return Some(path);
        }
    }
    FALLBACK_SHELLS
        .iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
}

fn probe_user_shell() -> Option<HashMap<OsString, OsString>> {
    let shell = resolve_user_shell()?;
    probe_shell_with(&shell, PROBE_TIMEOUT)
}

fn probe_shell_with(shell: &Path, timeout: Duration) -> Option<HashMap<OsString, OsString>> {
    run_shell_probe(shell, &["-l", "-i", "-c", ENV_SCRIPT], timeout)
        .or_else(|| run_shell_probe(shell, &["-l", "-c", ENV_SCRIPT], timeout))
}

fn run_shell_probe(
    shell: &Path,
    args: &[&str],
    timeout: Duration,
) -> Option<HashMap<OsString, OsString>> {
    let mut command = Command::new(shell);
    command
        .host_env()
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);

    let mut child = command.spawn().ok()?;
    let stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    // Detached: a background child that inherited stdout keeps this reader alive, so the probe
    // never waits for EOF. It stops on its own once the pipe closes.
    thread::spawn(move || {
        let mut reader = stdout.take(MAX_OUTPUT_BYTES);
        let mut chunk = [0u8; 8192];
        while let Ok(read) = reader.read(&mut chunk) {
            if read == 0 || tx.send(chunk[..read].to_vec()).is_err() {
                break;
            }
        }
    });

    let deadline = Instant::now() + timeout;
    let mut output = Vec::new();
    loop {
        if find_subslice(&output, END_SENTINEL).is_some() {
            break;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match rx.recv_timeout(remaining.min(POLL_INTERVAL)) {
            Ok(chunk) => output.extend_from_slice(&chunk),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    // Stop leftovers in the probe's process group on every path, not only on timeout.
    stop_process_group(&mut child);
    parse_sentinel_env(&output)
}

fn stop_process_group(child: &mut Child) {
    if let Ok(pid) = i32::try_from(child.id()) {
        let _ = nix::sys::signal::killpg(
            nix::unistd::Pid::from_raw(pid),
            nix::sys::signal::Signal::SIGKILL,
        );
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn parse_sentinel_env(output: &[u8]) -> Option<HashMap<OsString, OsString>> {
    let start = find_subslice(output, START_SENTINEL)? + START_SENTINEL.len();
    let tail = output.get(start..)?;
    let end = find_subslice(tail, END_SENTINEL)?;
    let payload = &tail[..end];

    let mut env = HashMap::new();
    for entry in payload.split(|byte| *byte == 0) {
        if entry.is_empty() {
            continue;
        }
        let Some(eq) = entry.iter().position(|byte| *byte == b'=') else {
            continue;
        };
        if eq == 0 {
            continue;
        }
        let key = OsString::from_vec(entry[..eq].to_vec());
        let value = OsString::from_vec(entry[eq + 1..].to_vec());
        env.insert(key, value);
    }
    Some(env)
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn merge_path_entries(
    shell_path: Option<&OsStr>,
    process_path: Option<&OsStr>,
    appdir: Option<&OsStr>,
    home: Option<&Path>,
) -> Option<OsString> {
    let appdir_prefix = appdir
        .and_then(|dir| dir.to_str())
        .map(|dir| dir.trim_end_matches('/'))
        .filter(|dir| !dir.is_empty());

    let mut seen = HashSet::new();
    let mut dirs: Vec<PathBuf> = Vec::new();

    let mut push_dir = |dir: PathBuf| {
        if dir.as_os_str().is_empty() {
            return;
        }
        if let Some(prefix) = appdir_prefix
            && dir.to_str().is_some_and(|path| path.starts_with(prefix))
        {
            return;
        }
        if seen.insert(dir.clone()) {
            dirs.push(dir);
        }
    };

    if let Some(path) = shell_path {
        for dir in std::env::split_paths(path) {
            push_dir(dir);
        }
    }
    if let Some(path) = process_path {
        for dir in std::env::split_paths(path) {
            push_dir(dir);
        }
    }
    if let Some(home) = home {
        for relative in USER_BIN_FALLBACKS {
            push_dir(home.join(relative));
        }
    }
    push_dir(PathBuf::from("/usr/local/bin"));
    #[cfg(target_os = "macos")]
    {
        push_dir(PathBuf::from("/opt/homebrew/bin"));
        push_dir(PathBuf::from("/opt/homebrew/sbin"));
    }

    std::env::join_paths(dirs).ok()
}

fn find_executable_in_path(program: &OsStr, path_env: &OsStr) -> Option<PathBuf> {
    for dir in std::env::split_paths(path_env) {
        let candidate = dir.join(program);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|meta| meta.is_file() && (meta.permissions().mode() & 0o111 != 0))
        .unwrap_or(false)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn parses_null_delimited_env_between_sentinels_ignoring_banner_noise() {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"Welcome to zsh!\nSome MOTD\n");
        raw.extend_from_slice(START_SENTINEL);
        raw.extend_from_slice(b"PATH=/home/u/.local/bin:/usr/bin\0");
        raw.extend_from_slice(b"PLATON_LLM_KEY=secret=with=equals\0");
        raw.extend_from_slice(b"MULTILINE=line1\nline2\0");
        raw.extend_from_slice(b"EMPTY=\0");
        raw.extend_from_slice(b"=ignored\0");
        raw.extend_from_slice(END_SENTINEL);
        raw.extend_from_slice(b"trailing noise\n");

        let parsed = parse_sentinel_env(&raw).expect("valid sentinel env");
        assert_eq!(
            parsed.get(OsStr::new("PATH")),
            Some(&OsString::from("/home/u/.local/bin:/usr/bin"))
        );
        assert_eq!(
            parsed.get(OsStr::new("PLATON_LLM_KEY")),
            Some(&OsString::from("secret=with=equals"))
        );
        assert_eq!(
            parsed.get(OsStr::new("MULTILINE")),
            Some(&OsString::from("line1\nline2"))
        );
        assert_eq!(parsed.get(OsStr::new("EMPTY")), Some(&OsString::new()));
        assert!(!parsed.contains_key(OsStr::new("")));
    }

    #[test]
    fn returns_none_when_sentinels_are_missing() {
        assert!(parse_sentinel_env(b"PATH=/usr/bin\0").is_none());
        assert!(parse_sentinel_env(START_SENTINEL).is_none());
    }

    #[test]
    fn merges_shell_path_before_process_path_and_filters_appdir() {
        let merged = merge_path_entries(
            Some(OsStr::new("/home/u/.nvm/bin:/usr/bin")),
            Some(OsStr::new("/tmp/.mount_app123/usr/bin:/usr/bin:/bin")),
            Some(OsStr::new("/tmp/.mount_app123")),
            Some(Path::new("/home/u")),
        )
        .expect("merged path");

        let entries: Vec<PathBuf> = std::env::split_paths(&merged).collect();
        assert_eq!(entries[0], PathBuf::from("/home/u/.nvm/bin"));
        assert_eq!(entries[1], PathBuf::from("/usr/bin"));
        assert_eq!(entries[2], PathBuf::from("/bin"));
        assert!(entries.contains(&PathBuf::from("/home/u/.local/bin")));
        assert!(entries.contains(&PathBuf::from("/usr/local/bin")));
        assert!(!entries.iter().any(|p| p.starts_with("/tmp/.mount_app123")));
        // Deduplicated: /usr/bin appears once
        assert_eq!(
            entries
                .iter()
                .filter(|p| *p == Path::new("/usr/bin"))
                .count(),
            1
        );
    }

    #[test]
    fn finds_only_executable_files_in_path() {
        let dir = tempdir().unwrap();
        let non_exec_dir = dir.path().join("first");
        let exec_dir = dir.path().join("second");
        fs::create_dir_all(&non_exec_dir).unwrap();
        fs::create_dir_all(&exec_dir).unwrap();

        let non_exec = non_exec_dir.join("codex");
        fs::write(&non_exec, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).unwrap();

        let exec = exec_dir.join("codex");
        fs::write(&exec, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&exec, fs::Permissions::from_mode(0o755)).unwrap();

        let path_env = std::env::join_paths([&non_exec_dir, &exec_dir]).unwrap();
        assert_eq!(
            find_executable_in_path(OsStr::new("codex"), &path_env),
            Some(exec)
        );
        assert_eq!(
            find_executable_in_path(OsStr::new("missing"), &path_env),
            None
        );
    }

    #[test]
    fn probes_fake_shell_and_falls_back_from_interactive_to_login() {
        let dir = tempdir().unwrap();
        let fake_shell = dir.path().join("fake-shell.sh");
        fs::write(
            &fake_shell,
            "#!/bin/sh\n\
             if [ \"$1\" = \"-l\" ] && [ \"$2\" = \"-i\" ]; then\n\
               exit 1\n\
             fi\n\
             printf 'banner\\n'\n\
             printf '__AGENTS_MANAGER_ENV_START__\\0'\n\
             printf 'PLATON_LLM_KEY=from-login-shell\\0'\n\
             printf 'PATH=/custom/bin:/usr/bin\\0'\n\
             printf '__AGENTS_MANAGER_ENV_END__\\0'\n",
        )
        .unwrap();
        fs::set_permissions(&fake_shell, fs::Permissions::from_mode(0o755)).unwrap();

        let env =
            probe_shell_with(&fake_shell, Duration::from_secs(2)).expect("fallback succeeded");
        assert_eq!(
            env.get(OsStr::new("PLATON_LLM_KEY")),
            Some(&OsString::from("from-login-shell"))
        );
        assert_eq!(
            env.get(OsStr::new("PATH")),
            Some(&OsString::from("/custom/bin:/usr/bin"))
        );
    }

    #[test]
    fn a_failed_refresh_is_retried_soon_instead_of_after_the_full_ttl() {
        let env = |value: &str| HashMap::from([(OsString::from("A"), OsString::from(value))]);
        let mut cache = ShellEnvCache::default();
        refresh_cache(&mut cache, Instant::now(), || Some(env("first")));

        let expired = Instant::now() + CACHE_TTL;
        refresh_cache(&mut cache, expired, || None);
        assert_eq!(cache.vars, Some(env("first")), "the old environment stays");

        refresh_cache(&mut cache, expired + RETRY_TTL, || Some(env("second")));
        assert_eq!(cache.vars, Some(env("second")));
    }

    #[test]
    fn times_out_hanging_shell_probe() {
        let dir = tempdir().unwrap();
        let hanging_shell = dir.path().join("hanging-shell.sh");
        fs::write(&hanging_shell, "#!/bin/sh\nsleep 30\n").unwrap();
        fs::set_permissions(&hanging_shell, fs::Permissions::from_mode(0o755)).unwrap();

        let started = Instant::now();
        let result = run_shell_probe(
            &hanging_shell,
            &["-l", "-c", "true"],
            Duration::from_millis(100),
        );
        assert!(result.is_none());
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn probe_returns_at_its_timeout_when_a_background_child_keeps_stdout_open() {
        let dir = tempdir().unwrap();
        let shell = dir.path().join("background-shell.sh");
        fs::write(
            &shell,
            "#!/bin/sh\n\
             printf '__AGENTS_MANAGER_ENV_START__\\0'\n\
             printf 'PATH=/custom/bin\\0'\n\
             printf '__AGENTS_MANAGER_ENV_END__\\0'\n\
             sleep 30 &\n",
        )
        .unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o755)).unwrap();

        let started = Instant::now();
        let env = run_shell_probe(&shell, &["-l", "-c", "true"], Duration::from_secs(10))
            .expect("sentinel was printed before the background child");
        assert_eq!(
            env.get(OsStr::new("PATH")),
            Some(&OsString::from("/custom/bin"))
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
