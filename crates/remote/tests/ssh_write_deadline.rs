#![allow(clippy::unwrap_used)]
//! A remote that stops reading must not hold a write past the operation timeout.

#[cfg(target_os = "linux")]
#[test]
fn request_upload_is_bounded_by_the_timeout() {
    use agents_manager_core::domain::{SshConnection, SshEnvironmentDraft};
    use agents_manager_remote::{remote_config, ssh::SshTransport};
    use std::{io::Write, os::unix::fs::OpenOptionsExt, time::Duration, time::Instant};

    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("ssh");
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o700)
        .open(&fake)
        .unwrap()
        .write_all(
            br#"#!/bin/sh
for arg in "$@"; do
    if [ "$arg" = "-G" ]; then echo "port 22"; exit 0; fi
done
echo "debug1: Connecting to remote [127.0.0.1] port 22." >&2
echo "debug1: Server host key: ssh-ed25519 SHA256:test" >&2
echo '{"host":"remote","user":"user","home":"/home/user"}'
exec sleep 30
"#,
        )
        .unwrap();

    let transport = SshTransport::new(fake, None, Duration::from_secs(2));
    let draft = SshEnvironmentDraft {
        name: "stalled".into(),
        connection: SshConnection::Alias {
            alias: "remote".into(),
        },
    };
    // Larger than any pipe buffer, so the upload cannot complete.
    let content = "x".repeat(900 * 1024);
    let started = Instant::now();
    let result = remote_config::write_remote_sync_target(
        &transport,
        &draft,
        agents_manager_core::domain::AgentKind::ClaudeCode,
        agents_manager_core::domain::ConfigCategory::Rules,
        "",
        None,
        &content,
        None,
        &[],
    );
    assert_eq!(
        result,
        Err(agents_manager_core::error::CoreError::RemoteUnconfirmed)
    );
    assert!(started.elapsed() < Duration::from_secs(10));
}
