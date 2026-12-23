//! Chromium's `SingletonLock` in the Desktop data directory: a second proof that
//! Desktop is open when its executable is not recognised by the process scan.

use std::fs;
use std::path::Path;
#[cfg(target_os = "linux")]
use std::time::UNIX_EPOCH;
use std::time::{Duration, SystemTime};

/// Kernel ABI unit of the `/proc` start time on Linux.
#[cfg(target_os = "linux")]
const PROC_TICKS_PER_SEC: u64 = 100;
/// Tolerance for the one-second granularity of the boot time and of `ps`.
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
fn is_live(pid: i32, locked_at: Option<SystemTime>) -> bool {
    u32::try_from(pid).is_ok_and(|pid| pid != std::process::id())
        && nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok()
        && ps_confirms_owner(pid, locked_at)
}

/// macOS has no `/proc`: asks `ps` whether `pid` can still be the process that
/// took the lock. Fails closed when `ps` cannot be run.
#[cfg(any(target_os = "macos", test))]
fn ps_confirms_owner(pid: i32, locked_at: Option<SystemTime>) -> bool {
    let output = std::process::Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "stat=,lstart="])
        // Fixed month names, and start times that need no time zone.
        .env("LC_ALL", "C")
        .env("TZ", "UTC0")
        .output();
    match output {
        Ok(output) if output.status.success() => {
            ps_line_is_owner(&String::from_utf8_lossy(&output.stdout), locked_at)
        }
        // `ps` exits with 1 when there is no such process.
        Ok(output) => output.status.code() != Some(1),
        Err(_) => true,
    }
}

/// `line` is `<state> <weekday> <month> <day> <time> <year>`, in UTC.
#[cfg(any(target_os = "macos", test))]
fn ps_line_is_owner(line: &str, locked_at: Option<SystemTime>) -> bool {
    let mut fields = line.split_whitespace();
    if fields.next().is_some_and(|state| state.starts_with('Z')) {
        return false;
    }
    let start = fields.collect::<Vec<_>>().join(" ");
    let started = chrono::NaiveDateTime::parse_from_str(&start, "%a %b %d %H:%M:%S %Y")
        .ok()
        .map(|time| SystemTime::from(time.and_utc()));
    match (started, locked_at) {
        (Some(started), Some(locked_at)) => started <= locked_at + START_SLACK,
        _ => true,
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn is_live(_pid: i32, _locked_at: Option<SystemTime>) -> bool {
    false
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{ps_confirms_owner, ps_line_is_owner};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    /// 2026-01-05 10:00:00 UTC, a Monday.
    fn locked_at() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_767_607_200)
    }

    #[test]
    fn ps_line_rejects_zombies_and_reused_pids() {
        let owner = |line: &str| ps_line_is_owner(line, Some(locked_at()));
        assert!(owner("S    Mon Jan  5 09:00:00 2026\n"));
        assert!(owner("R+   Mon Jan  5 10:00:04 2026"));
        assert!(!owner("S    Mon Jan  5 10:00:06 2026"));
        assert!(!owner("Z    Mon Jan  5 09:00:00 2026"));
        // Unreadable start times keep the lock.
        assert!(owner("S    ?"));
    }

    #[test]
    fn ps_tells_a_live_owner_from_a_reused_pid_and_a_zombie() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = i32::try_from(child.id()).unwrap();
        let hour = Duration::from_secs(3600);

        assert!(ps_confirms_owner(pid, Some(SystemTime::now())));
        assert!(!ps_confirms_owner(pid, Some(SystemTime::now() - hour)));

        child.kill().unwrap();
        // Not reaped yet, so it is a zombie until `wait`.
        let zombie = (0..500).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            !ps_confirms_owner(pid, Some(SystemTime::now()))
        });
        assert!(zombie);
        child.wait().unwrap();
        assert!(!ps_confirms_owner(pid, Some(SystemTime::now())));
    }
}
