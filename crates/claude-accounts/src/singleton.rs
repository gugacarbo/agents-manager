//! Chromium's `SingletonLock` in the Desktop data directory: a second proof that
//! Desktop is open when its executable is not recognised by the process scan.

use std::fs;
use std::path::Path;
use std::time::SystemTime;
#[cfg(target_os = "linux")]
use std::time::{Duration, UNIX_EPOCH};

/// Kernel ABI unit of the `/proc` start time on Linux.
#[cfg(target_os = "linux")]
const PROC_TICKS_PER_SEC: u64 = 100;
/// Tolerance for the one-second granularity of the boot time.
#[cfg(target_os = "linux")]
const START_SLACK: Duration = Duration::from_secs(5);

/// True when the lock in `data_dir` names a live process. A lock left behind by
/// a process that is gone (or whose PID was reused since) does not count.
pub fn has_live_owner(data_dir: &Path) -> bool {
    let lock = data_dir.join("SingletonLock");
    let Ok(target) = fs::read_link(&lock) else {
        return false;
    };
    // The target is `<hostname>-<pid>`.
    let Some(pid) = target
        .to_str()
        .and_then(|target| target.rsplit_once('-'))
        .and_then(|(_, pid)| pid.parse::<i32>().ok())
        .filter(|&pid| pid > 0)
    else {
        return false;
    };
    let locked_at = fs::symlink_metadata(&lock).and_then(|m| m.modified()).ok();
    is_live(pid, locked_at)
}

#[cfg(target_os = "linux")]
fn is_live(pid: i32, locked_at: Option<SystemTime>) -> bool {
    use std::os::unix::fs::MetadataExt;
    if u32::try_from(pid).is_ok_and(|pid| pid == std::process::id()) {
        return false;
    }
    let proc_dir = Path::new("/proc").join(pid.to_string());
    let Ok(meta) = fs::metadata(&proc_dir) else {
        return false;
    };
    if meta.uid() != nix::unistd::Uid::current().as_raw() {
        return false;
    }
    let Ok(stat) = fs::read_to_string(proc_dir.join("stat")) else {
        return true;
    };
    // Fields after the parenthesised command name: state is first, start time 20th.
    let mut fields = stat
        .rsplit_once(')')
        .map_or("", |(_, rest)| rest)
        .split_whitespace();
    if matches!(fields.next(), Some("Z" | "X")) {
        return false;
    }
    let started = fields
        .nth(18)
        .and_then(|ticks| ticks.parse::<u64>().ok())
        .zip(boot_time())
        .map(|(ticks, boot)| boot + Duration::from_secs(ticks / PROC_TICKS_PER_SEC));
    match (started, locked_at) {
        (Some(started), Some(locked_at)) => started <= locked_at + START_SLACK,
        _ => true,
    }
}

#[cfg(target_os = "linux")]
fn boot_time() -> Option<SystemTime> {
    let stat = fs::read_to_string("/proc/stat").ok()?;
    let secs = stat
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()?;
    Some(UNIX_EPOCH + Duration::from_secs(secs))
}

#[cfg(target_os = "macos")]
fn is_live(pid: i32, _locked_at: Option<SystemTime>) -> bool {
    u32::try_from(pid).is_ok_and(|pid| pid != std::process::id())
        && nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn is_live(_pid: i32, _locked_at: Option<SystemTime>) -> bool {
    false
}
