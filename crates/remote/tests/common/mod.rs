//! Shared helpers for the tests that drive a real OpenSSH server.
#![allow(dead_code)]
use std::path::PathBuf;

/// Returns the sshd binary to use, or `None` to skip the calling test.
///
/// Set `AGENTS_MANAGER_REQUIRE_SSHD=1` (CI and dedicated hosts) to fail
/// instead of skipping when sshd is missing.
pub fn sshd_or_skip() -> Option<PathBuf> {
    let sshd = std::env::var_os("AGENTS_MANAGER_SSHD")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/usr/sbin/sshd".into());
    if sshd.is_file() {
        return Some(sshd);
    }
    let required = std::env::var("AGENTS_MANAGER_REQUIRE_SSHD").is_ok_and(|value| value == "1");
    assert!(
        !required,
        "sshd not found at {} but AGENTS_MANAGER_REQUIRE_SSHD=1 requires it",
        sshd.display()
    );
    eprintln!(
        "skipping: sshd not found at {} (set AGENTS_MANAGER_SSHD or install openssh-server)",
        sshd.display()
    );
    None
}
