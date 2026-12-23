#![allow(clippy::unwrap_used)]
//! A remote session that fails to start must say why, from the SSH stderr.

#[cfg(target_os = "linux")]
mod linux {
    use agents_manager_core::domain::{SshConnection, SshEnvironmentDraft, SshErrorKind};
    use agents_manager_core::error::CoreError;
    use agents_manager_remote::{remote_config, ssh::SshTransport};
    use std::{io::Write, os::unix::fs::OpenOptionsExt, time::Duration};

    /// Writes a fake `ssh` whose remote session prints `stderr` and exits.
    /// `ssh -G` still answers, so the transport resolves the port first.
    fn fake_ssh_failing_with(stderr: &str, exit_code: i32) -> (tempfile::TempDir, SshTransport) {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("ssh");
        let script = format!(
            "#!/bin/sh\n\
             for arg in \"$@\"; do\n\
             \x20   if [ \"$arg\" = \"-G\" ]; then echo \"port 22\"; exit 0; fi\n\
             done\n\
             printf '%s\\n' '{stderr}' >&2\n\
             exit {exit_code}\n"
        );
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o700)
            .open(&fake)
            .unwrap()
            .write_all(script.as_bytes())
            .unwrap();
        (dir, SshTransport::new(fake, None, Duration::from_secs(5)))
    }

    fn draft() -> SshEnvironmentDraft {
        SshEnvironmentDraft {
            name: "remote".into(),
            connection: SshConnection::Alias {
                alias: "remote".into(),
            },
        }
    }

    fn ssh_kind(result: Result<impl std::fmt::Debug, CoreError>) -> Option<SshErrorKind> {
        match result {
            Err(CoreError::SshError { kind, .. }) => Some(kind),
            other => panic!("expected an SSH error, got {other:?}"),
        }
    }

    #[test]
    fn auth_failure_is_reported_as_authentication() {
        let (_dir, transport) =
            fake_ssh_failing_with("user@remote: Permission denied (publickey).", 255);
        let result = remote_config::discover_library_sources(&transport, &draft());
        assert_eq!(ssh_kind(result), Some(SshErrorKind::Authentication));
    }

    #[test]
    fn unknown_host_key_is_reported_as_host_key() {
        let (_dir, transport) = fake_ssh_failing_with("Host key verification failed.", 255);
        let result = remote_config::discover_library_sources(&transport, &draft());
        assert_eq!(ssh_kind(result), Some(SshErrorKind::HostKey));
    }

    #[test]
    fn missing_remote_python_is_reported_as_protocol_error() {
        let (_dir, transport) = fake_ssh_failing_with("sh: 1: /usr/bin/python3: not found", 127);
        let result = remote_config::discover_library_sources(&transport, &draft());
        match result {
            Err(CoreError::SshError { kind, message }) => {
                assert_eq!(kind, SshErrorKind::Protocol);
                assert!(message.contains("python3"), "{message}");
            }
            other => panic!("expected a missing-python error, got {other:?}"),
        }
    }
}
