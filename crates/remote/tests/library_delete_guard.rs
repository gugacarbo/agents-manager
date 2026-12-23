#![allow(clippy::unwrap_used)]
//! Library deletion through a fake `ssh` that runs the remote script locally.

#[cfg(target_os = "linux")]
mod linux {
    use agents_manager_core::domain::{SshConnection, SshEnvironmentDraft};
    use agents_manager_core::error::CoreError;
    use agents_manager_core::library::{
        ImportSkillFile, content_sha256, skill_payload_fingerprint,
    };
    use agents_manager_remote::{remote_config, ssh::SshTransport};
    use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, path::Path, time::Duration};

    fn local_ssh(dir: &Path) -> SshTransport {
        let fake = dir.join("ssh");
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o700)
            .open(&fake)
            .unwrap()
            .write_all(
                b"#!/bin/sh\n\
                  for arg in \"$@\"; do\n\
                  \x20   if [ \"$arg\" = \"-G\" ]; then echo \"port 22\"; exit 0; fi\n\
                  \x20   last=$arg\n\
                  done\n\
                  echo \"debug1: Connecting to local port 22.\" >&2\n\
                  echo \"debug1: Server host key: ssh-ed25519 SHA256:fake\" >&2\n\
                  exec /bin/sh -c \"$last\"\n",
            )
            .unwrap();
        SshTransport::new(fake, None, Duration::from_secs(10))
    }

    fn draft() -> SshEnvironmentDraft {
        SshEnvironmentDraft {
            name: "local".into(),
            connection: SshConnection::Alias {
                alias: "local".into(),
            },
        }
    }

    fn delete(transport: &SshTransport, root: &Path, tree: &str) -> Result<(), CoreError> {
        remote_config::delete_remote_library_item(
            transport,
            &draft(),
            root.to_str().unwrap(),
            "skills/foo/SKILL.md",
            &content_sha256(b"# Foo"),
            Some(tree),
        )
    }

    #[test]
    fn a_skill_changed_by_another_host_is_not_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let transport = local_ssh(dir.path());
        let root = dir.path().join("lib");
        let skill = root.join("skills/foo");
        fs::create_dir_all(skill.join("sub")).unwrap();
        fs::write(skill.join("SKILL.md"), "# Foo").unwrap();
        fs::write(skill.join("sub/a"), "1").unwrap();
        let read = skill_payload_fingerprint(
            "# Foo",
            &[ImportSkillFile {
                relative_path: "sub/a".into(),
                bytes: b"1".to_vec(),
            }],
        );
        fs::write(skill.join("sub/added"), "2").unwrap();

        assert!(matches!(
            delete(&transport, &root, &read),
            Err(CoreError::ExternalConflict)
        ));
        assert!(skill.join("sub/added").is_file());

        fs::remove_file(skill.join("sub/added")).unwrap();
        delete(&transport, &root, &read).unwrap();
        assert!(!skill.exists());
    }

    #[test]
    fn deleting_from_a_vanished_library_is_not_reported_as_success() {
        let dir = tempfile::tempdir().unwrap();
        let transport = local_ssh(dir.path());
        let result = delete(&transport, &dir.path().join("gone"), "unused");
        assert!(
            matches!(result, Err(CoreError::NotFound { .. })),
            "{result:?}"
        );
    }
}
