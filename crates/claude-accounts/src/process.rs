pub use crate::desktop::{DesktopLaunch, DesktopProcessController, ProcessError, cookies_saved};
use agents_manager_core::host_command::HostCommandExt;
use nix::sys::signal::{Signal, kill};
use nix::unistd::{Pid, Uid};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const DESKTOP_BINARY: &str = "claude-desktop";
const DEB_PATH: &str = "/usr/bin/claude-desktop";
const QUIT_TERM_TIMEOUT: Duration = Duration::from_secs(8);
const QUIT_KILL_TIMEOUT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(300);
const SETTLE_AFTER_QUIT: Duration = Duration::from_millis(700);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcKind {
    Main,
    Helper,
}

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
    for proc_info in scan_desktop() {
        if all || proc_info.kind == ProcKind::Main {
            let _ = kill(Pid::from_raw(proc_info.pid), sig);
        }
    }
}

fn wait_gone(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if scan_desktop().is_empty() {
            thread::sleep(SETTLE_AFTER_QUIT);
            return true;
        }
        thread::sleep(POLL_INTERVAL);
    }
    false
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
        if wait_gone(QUIT_TERM_TIMEOUT) {
            return Ok(());
        }
        signal_desktop(Signal::SIGKILL, true);
        if wait_gone(QUIT_KILL_TIMEOUT) {
            return Ok(());
        }
        Err(ProcessError::QuitTimeout)
    }

    fn start(&self, exe: Option<&Path>, args: &[String]) -> Result<(), ProcessError> {
        let path = desktop_command(exe)?;
        start_detached(&path, args)
    }
}
