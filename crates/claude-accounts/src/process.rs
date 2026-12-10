pub use crate::desktop::{DesktopLaunch, DesktopProcessController, ProcessError, cookies_saved};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use agents_manager_core::host_command::HostCommandExt;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use nix::sys::signal::{Signal, kill};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use nix::unistd::{Pid, Uid};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::process::{Command, Stdio};
use std::sync::Arc;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::thread;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::time::{Duration, Instant};

#[cfg(any(target_os = "linux", target_os = "macos"))]
const QUIT_TERM_TIMEOUT: Duration = Duration::from_secs(8);
#[cfg(any(target_os = "linux", target_os = "macos"))]
const QUIT_KILL_TIMEOUT: Duration = Duration::from_secs(10);
#[cfg(any(target_os = "linux", target_os = "macos"))]
const POLL_INTERVAL: Duration = Duration::from_millis(300);
#[cfg(any(target_os = "linux", target_os = "macos"))]
const SETTLE_AFTER_QUIT: Duration = Duration::from_millis(700);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcKind {
    Main,
    Helper,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn signal_pids(pids: &[i32], sig: Signal) {
    for &pid in pids {
        let _ = kill(Pid::from_raw(pid), sig);
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn wait_gone_with<F: FnMut() -> bool>(timeout: Duration, mut is_empty: F) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if is_empty() {
            thread::sleep(SETTLE_AFTER_QUIT);
            return true;
        }
        thread::sleep(POLL_INTERVAL);
    }
    false
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::collections::HashMap;
    use std::fs;
    use std::io;
    use std::os::unix::fs::MetadataExt;

    const DESKTOP_BINARY: &str = "claude-desktop";
    const DEB_PATH: &str = "/usr/bin/claude-desktop";

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct DesktopProc {
        pub pid: i32,
        pub exe: PathBuf,
        pub kind: ProcKind,
        pub args: Vec<String>,
    }

    /// Parses a `/proc/<pid>/exe` link target, stripping `" (deleted)"` and checking
    /// whether the binary name is `claude-desktop`.
    pub fn desktop_exe(link: &str) -> (PathBuf, bool) {
        let trimmed = link.strip_suffix(" (deleted)").unwrap_or(link);
        let path = PathBuf::from(trimmed);
        let is_desktop = path.file_name() == Some(OsStr::new(DESKTOP_BINARY));
        (path, is_desktop)
    }

    /// Classifies a `claude-desktop` process as `Helper` if any arg starts with `--type=`,
    /// otherwise `Main`.
    pub fn process_kind(args: &[String]) -> ProcKind {
        if args.iter().any(|arg| arg.starts_with("--type=")) {
            ProcKind::Helper
        } else {
            ProcKind::Main
        }
    }

    /// Retains only persistent, recognized Electron/Chromium launch flags from the main process.
    /// Positional arguments (e.g. deep links or files) are never replayed.
    pub fn desktop_restart_command(procs: &[DesktopProc]) -> DesktopLaunch {
        let flags: HashMap<&str, bool> = [
            ("--no-sandbox", false),
            ("--disable-gpu", false),
            ("--disable-gpu-sandbox", false),
            ("--disable-dev-shm-usage", false),
            ("--ozone-platform", true),
            ("--ozone-platform-hint", true),
            ("--enable-features", true),
            ("--disable-features", true),
            ("--password-store", true),
            ("--use-gl", true),
            ("--class", true),
        ]
        .into_iter()
        .collect();

        for proc_info in procs {
            if proc_info.kind != ProcKind::Main {
                continue;
            }
            let mut kept = Vec::new();
            let mut i = 1usize;
            while i < proc_info.args.len() {
                let arg = &proc_info.args[i];
                if arg == "--" {
                    break;
                }
                let (key, has_equals) = match arg.split_once('=') {
                    Some((k, _)) => (k, true),
                    None => (arg.as_str(), false),
                };
                let Some(&takes_value) = flags.get(key) else {
                    i += 1;
                    continue;
                };
                if has_equals {
                    if takes_value {
                        kept.push(arg.clone());
                    }
                    i += 1;
                    continue;
                }
                if takes_value {
                    if i + 1 >= proc_info.args.len() || proc_info.args[i + 1].starts_with('-') {
                        i += 1;
                        continue;
                    }
                    kept.push(arg.clone());
                    kept.push(proc_info.args[i + 1].clone());
                    i += 2;
                    continue;
                }
                kept.push(arg.clone());
                i += 1;
            }
            return DesktopLaunch {
                exe: Some(proc_info.exe.clone()),
                args: kept,
            };
        }
        DesktopLaunch::default()
    }

    fn read_cmdline(proc_dir: &Path) -> io::Result<Vec<String>> {
        let raw = fs::read(proc_dir.join("cmdline"))?;
        let trimmed = raw.strip_suffix(&[0]).unwrap_or(&raw);
        Ok(trimmed
            .split(|&b| b == 0)
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect())
    }

    /// Scans `/proc` for running `claude-desktop` processes owned by the current user.
    pub fn scan_desktop() -> Vec<DesktopProc> {
        let Ok(entries) = fs::read_dir("/proc") else {
            return Vec::new();
        };
        let own_pid = std::process::id();
        let current_uid = Uid::current().as_raw();
        let mut procs = Vec::new();

        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            let Ok(pid_u32) = name_str.parse::<u32>() else {
                continue;
            };
            if pid_u32 == own_pid {
                continue;
            }
            let Ok(pid) = i32::try_from(pid_u32) else {
                continue;
            };
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.uid() != current_uid {
                continue;
            }
            let proc_dir = entry.path();
            let Ok(link) = fs::read_link(proc_dir.join("exe")) else {
                continue;
            };
            let (exe, is_desktop) = desktop_exe(&link.to_string_lossy());
            if !is_desktop {
                continue;
            }
            let Ok(args) = read_cmdline(&proc_dir) else {
                continue;
            };
            let kind = process_kind(&args);
            procs.push(DesktopProc {
                pid,
                exe,
                kind,
                args,
            });
        }
        procs
    }

    fn signal_desktop(sig: Signal, all: bool) {
        let pids: Vec<i32> = scan_desktop()
            .into_iter()
            .filter(|proc_info| all || proc_info.kind == ProcKind::Main)
            .map(|proc_info| proc_info.pid)
            .collect();
        signal_pids(&pids, sig);
    }

    /// Resolves the Claude Desktop executable from a previous exe, `$PATH`, or `/usr/bin/claude-desktop`.
    pub fn desktop_command(exe: Option<&Path>) -> Result<PathBuf, ProcessError> {
        if let Some(path) = exe
            && path.is_file()
        {
            return Ok(path.to_path_buf());
        }
        if let Some(path_env) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_env) {
                let candidate = dir.join(DESKTOP_BINARY);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
        let deb = Path::new(DEB_PATH);
        if deb.is_file() {
            return Ok(deb.to_path_buf());
        }
        Err(ProcessError::NotFound)
    }

    fn start_detached(path: &Path, args: &[String]) -> Result<(), ProcessError> {
        match Command::new("setsid")
            .host_env()
            .arg("--fork")
            .arg(path)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(mut child) => match child.wait() {
                Ok(status) if status.success() => return Ok(()),
                Ok(_) | Err(_) => {}
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(_) => {}
        }

        let mut child = Command::new(path)
            .host_env()
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| ProcessError::LaunchFailed)?;
        thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    /// Linux implementation of `DesktopProcessController` using `/proc`, `nix::sys::signal::kill`,
    /// and `setsid --fork` detached launch without `unsafe`.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct LinuxDesktopProcessController;

    impl DesktopProcessController for LinuxDesktopProcessController {
        fn is_running(&self) -> bool {
            !scan_desktop().is_empty()
        }

        fn restart_launch(&self) -> DesktopLaunch {
            desktop_restart_command(&scan_desktop())
        }

        fn quit(&self) -> Result<(), ProcessError> {
            if !self.is_running() {
                return Ok(());
            }
            signal_desktop(Signal::SIGTERM, false);
            if wait_gone_with(QUIT_TERM_TIMEOUT, || scan_desktop().is_empty()) {
                return Ok(());
            }
            signal_desktop(Signal::SIGKILL, true);
            if wait_gone_with(QUIT_KILL_TIMEOUT, || scan_desktop().is_empty()) {
                return Ok(());
            }
            Err(ProcessError::QuitTimeout)
        }

        fn start(&self, exe: Option<&Path>, args: &[String]) -> Result<(), ProcessError> {
            let path = desktop_command(exe)?;
            start_detached(&path, args)
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::{
    DesktopProc, LinuxDesktopProcessController, desktop_command, desktop_exe,
    desktop_restart_command, process_kind, scan_desktop,
};

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
struct MacosDesktopProc {
    pid: i32,
    exe: PathBuf,
    kind: ProcKind,
}

#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn classify_macos_comm(comm: &str) -> Option<ProcKind> {
    if comm == "Claude" || comm.ends_with("/Claude.app/Contents/MacOS/Claude") {
        return Some(ProcKind::Main);
    }
    if comm.contains("/Claude.app/Contents/Frameworks/Claude Helper")
        || comm == "Claude Helper"
        || comm.starts_with("Claude Helper (")
    {
        return Some(ProcKind::Helper);
    }
    None
}

#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn parse_macos_ps_output(ps_output: &str, current_uid: u32, own_pid: u32) -> Vec<MacosDesktopProc> {
    let mut procs = Vec::new();
    for line in ps_output.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        let Some((pid_str, rest)) = trimmed.split_once(char::is_whitespace) else {
            continue;
        };
        let rest = rest.trim_start();
        let Some((uid_str, comm_raw)) = rest.split_once(char::is_whitespace) else {
            continue;
        };
        let Ok(pid_u32) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid_u32 == own_pid {
            continue;
        }
        let Ok(pid) = i32::try_from(pid_u32) else {
            continue;
        };
        let Ok(uid) = uid_str.parse::<u32>() else {
            continue;
        };
        if uid != current_uid {
            continue;
        }
        let comm = comm_raw.trim();
        let Some(kind) = classify_macos_comm(comm) else {
            continue;
        };
        procs.push(MacosDesktopProc {
            pid,
            exe: PathBuf::from(comm),
            kind,
        });
    }
    procs
}

#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn macos_app_bundle(path: &Path) -> Option<PathBuf> {
    if path.extension() == Some(OsStr::new("app")) {
        return Some(path.to_path_buf());
    }
    let mut current = path.parent();
    while let Some(dir) = current {
        if dir.extension() == Some(OsStr::new("app")) {
            return Some(dir.to_path_buf());
        }
        current = dir.parent();
    }
    None
}

#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn macos_open_args(target: &OsStr, args: &[String]) -> Vec<OsString> {
    let mut open_args = vec![OsString::from("-a"), target.to_os_string()];
    if !args.is_empty() {
        open_args.push(OsString::from("--args"));
        open_args.extend(args.iter().map(OsString::from));
    }
    open_args
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;

    fn scan_macos_desktop() -> Vec<MacosDesktopProc> {
        let Ok(output) = Command::new("/bin/ps")
            .host_env()
            .args(["-axo", "pid=,uid=,comm="])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        else {
            return Vec::new();
        };
        if !output.status.success() {
            return Vec::new();
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_macos_ps_output(&stdout, Uid::current().as_raw(), std::process::id())
    }

    fn run_open(target: &OsStr, args: &[String]) -> Result<(), ProcessError> {
        let status = Command::new("/usr/bin/open")
            .host_env()
            .args(macos_open_args(target, args))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| ProcessError::LaunchFailed)?;
        if status.success() {
            Ok(())
        } else {
            Err(ProcessError::LaunchFailed)
        }
    }

    /// macOS implementation of `DesktopProcessController` using `ps`, `nix::sys::signal::kill`,
    /// and `/usr/bin/open -a Claude`.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct MacosDesktopProcessController;

    impl DesktopProcessController for MacosDesktopProcessController {
        fn is_running(&self) -> bool {
            !scan_macos_desktop().is_empty()
        }

        fn restart_launch(&self) -> DesktopLaunch {
            let exe = scan_macos_desktop()
                .into_iter()
                .find(|proc_info| proc_info.kind == ProcKind::Main && proc_info.exe.is_absolute())
                .map(|proc_info| proc_info.exe);
            DesktopLaunch {
                exe,
                args: Vec::new(),
            }
        }

        fn quit(&self) -> Result<(), ProcessError> {
            let procs = scan_macos_desktop();
            if procs.is_empty() {
                return Ok(());
            }
            let main_pids: Vec<i32> = procs
                .iter()
                .filter(|proc_info| proc_info.kind == ProcKind::Main)
                .map(|proc_info| proc_info.pid)
                .collect();
            let initial_pids: Vec<i32> = if main_pids.is_empty() {
                procs.iter().map(|proc_info| proc_info.pid).collect()
            } else {
                main_pids
            };
            signal_pids(&initial_pids, Signal::SIGTERM);
            if wait_gone_with(QUIT_TERM_TIMEOUT, || scan_macos_desktop().is_empty()) {
                return Ok(());
            }
            let remaining_pids: Vec<i32> = scan_macos_desktop()
                .into_iter()
                .map(|proc_info| proc_info.pid)
                .collect();
            signal_pids(&remaining_pids, Signal::SIGKILL);
            if wait_gone_with(QUIT_KILL_TIMEOUT, || scan_macos_desktop().is_empty()) {
                return Ok(());
            }
            Err(ProcessError::QuitTimeout)
        }

        fn start(&self, exe: Option<&Path>, args: &[String]) -> Result<(), ProcessError> {
            if let Some(path) = exe {
                if let Some(bundle) = macos_app_bundle(path)
                    && bundle.exists()
                {
                    return run_open(bundle.as_os_str(), args);
                }
                if path.is_file() {
                    let mut child = Command::new(path)
                        .host_env()
                        .args(args)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .map_err(|_| ProcessError::LaunchFailed)?;
                    thread::spawn(move || {
                        let _ = child.wait();
                    });
                    return Ok(());
                }
            }
            run_open(OsStr::new("Claude"), args)
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::MacosDesktopProcessController;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[derive(Clone, Copy, Debug, Default)]
struct UnsupportedDesktopProcessController;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl DesktopProcessController for UnsupportedDesktopProcessController {
    fn is_running(&self) -> bool {
        false
    }

    fn restart_launch(&self) -> DesktopLaunch {
        DesktopLaunch::default()
    }

    fn quit(&self) -> Result<(), ProcessError> {
        Err(ProcessError::NotFound)
    }

    fn start(&self, _exe: Option<&Path>, _args: &[String]) -> Result<(), ProcessError> {
        Err(ProcessError::NotFound)
    }
}

/// Returns the default `DesktopProcessController` for the current Unix OS.
pub fn default_process_controller() -> Arc<dyn DesktopProcessController> {
    #[cfg(target_os = "linux")]
    {
        Arc::new(LinuxDesktopProcessController)
    }
    #[cfg(target_os = "macos")]
    {
        Arc::new(MacosDesktopProcessController)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        Arc::new(UnsupportedDesktopProcessController)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::{
        MacosDesktopProc, ProcKind, macos_app_bundle, macos_open_args, parse_macos_ps_output,
    };
    use std::ffi::{OsStr, OsString};
    use std::path::{Path, PathBuf};

    #[test]
    fn parse_macos_ps_output_identifies_claude_desktop_and_ignores_unrelated() {
        let sample = "\
  101   501 /Applications/Claude.app/Contents/MacOS/Claude
  102   501 /Applications/Claude.app/Contents/Frameworks/Claude Helper.app/Contents/MacOS/Claude Helper
  103   501 /Applications/Claude.app/Contents/Frameworks/Claude Helper (Renderer).app/Contents/MacOS/Claude Helper (Renderer)
  104   501 Claude
  105   501 /Users/alice/Applications/Claude.app/Contents/MacOS/Claude
  106   501 /Users/alice/.local/bin/claude-code
  107   501 /usr/local/bin/claude
  108   501 /Applications/Agents Manager.app/Contents/MacOS/agents-manager
  109   502 /Applications/Claude.app/Contents/MacOS/Claude
  999   501 /Applications/Claude.app/Contents/MacOS/Claude
  bad line
";
        let procs = parse_macos_ps_output(sample, 501, 999);
        assert_eq!(
            procs,
            vec![
                MacosDesktopProc {
                    pid: 101,
                    exe: PathBuf::from("/Applications/Claude.app/Contents/MacOS/Claude"),
                    kind: ProcKind::Main,
                },
                MacosDesktopProc {
                    pid: 102,
                    exe: PathBuf::from(
                        "/Applications/Claude.app/Contents/Frameworks/Claude Helper.app/Contents/MacOS/Claude Helper"
                    ),
                    kind: ProcKind::Helper,
                },
                MacosDesktopProc {
                    pid: 103,
                    exe: PathBuf::from(
                        "/Applications/Claude.app/Contents/Frameworks/Claude Helper (Renderer).app/Contents/MacOS/Claude Helper (Renderer)"
                    ),
                    kind: ProcKind::Helper,
                },
                MacosDesktopProc {
                    pid: 104,
                    exe: PathBuf::from("Claude"),
                    kind: ProcKind::Main,
                },
                MacosDesktopProc {
                    pid: 105,
                    exe: PathBuf::from(
                        "/Users/alice/Applications/Claude.app/Contents/MacOS/Claude"
                    ),
                    kind: ProcKind::Main,
                },
            ]
        );
    }

    #[test]
    fn macos_app_bundle_and_open_args_handle_bundles_and_custom_args() {
        assert_eq!(
            macos_app_bundle(Path::new("/Applications/Claude.app/Contents/MacOS/Claude")),
            Some(PathBuf::from("/Applications/Claude.app"))
        );
        assert_eq!(
            macos_app_bundle(Path::new("/Applications/Claude.app")),
            Some(PathBuf::from("/Applications/Claude.app"))
        );
        assert_eq!(
            macos_app_bundle(Path::new("/usr/local/bin/custom-claude")),
            None
        );

        assert_eq!(
            macos_open_args(OsStr::new("Claude"), &[]),
            vec![OsString::from("-a"), OsString::from("Claude")]
        );
        assert_eq!(
            macos_open_args(
                OsStr::new("/Applications/Claude.app"),
                &["--remote-debugging-port=9222".to_owned()]
            ),
            vec![
                OsString::from("-a"),
                OsString::from("/Applications/Claude.app"),
                OsString::from("--args"),
                OsString::from("--remote-debugging-port=9222"),
            ]
        );
    }
}
