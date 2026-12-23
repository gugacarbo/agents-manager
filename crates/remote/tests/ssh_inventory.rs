#![allow(clippy::unwrap_used)]
use agents_manager_core::domain::{SshConnection, SshEnvironmentDraft};
use agents_manager_remote::ssh;
use tempfile::tempdir;

/// Writes an executable with its final mode in a single `open` (no writable intermediate state).
fn write_executable(path: &std::path::Path, contents: &str) {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o700)
        .open(path)
        .unwrap();
    file.write_all(contents.as_bytes()).unwrap();
    file.sync_all().unwrap();
    drop(file);
}

#[test]
fn registry_persists_and_rejects_invalid_before_saving() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("data/ssh.json");
    let invalid = SshEnvironmentDraft {
        name: "server".into(),
        connection: SshConnection::Alias {
            alias: "-F/etc/passwd".into(),
        },
    };
    assert!(ssh::save_environment(&path, None, &invalid).is_err());
    assert!(!path.exists());
    let good = SshEnvironmentDraft {
        name: "server".into(),
        connection: SshConnection::Manual {
            host: "example.org".into(),
            user: "alice".into(),
            port: 22,
        },
    };
    let saved = ssh::save_environment(&path, None, &good).unwrap();
    assert_eq!(ssh::list_environments(&path).unwrap(), vec![saved.clone()]);
    ssh::remove_environment(&path, &saved.id).unwrap();
    assert!(ssh::list_environments(&path).unwrap().is_empty());
}

#[test]
fn registry_listing_skips_invalid_entries_but_saving_refuses_them() {
    use std::fs;
    let temp = tempdir().unwrap();
    let path = temp.path().join("ssh.json");
    let entry = |id: &str, alias: &str| serde_json::json!({"id":id,"name":"n","connection":{"mode":"alias","alias":alias}});
    let draft = SshEnvironmentDraft {
        name: "new".into(),
        connection: SshConnection::Alias {
            alias: "fresh".into(),
        },
    };
    // A duplicate id keeps the first entry; the repeat is skipped, not fatal.
    fs::write(
        &path,
        serde_json::to_string(&vec![entry("a", "one"), entry("a", "two")]).unwrap(),
    )
    .unwrap();
    let listed = ssh::list_environments(&path).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        listed[0].connection,
        SshConnection::Alias {
            alias: "one".into()
        }
    );
    // An entry failing backend validation is skipped while valid ones remain.
    fs::write(
        &path,
        serde_json::to_string(&vec![entry("bad", "-bad"), entry("good", "two")]).unwrap(),
    )
    .unwrap();
    let listed = ssh::list_environments(&path).unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec!["good"]
    );
    // Empty id is skipped too.
    fs::write(
        &path,
        serde_json::to_string(&vec![entry("", "one")]).unwrap(),
    )
    .unwrap();
    assert!(ssh::list_environments(&path).unwrap().is_empty());
    // Saving over a corrupt registry is still refused, so nothing is dropped.
    assert!(ssh::save_environment(&path, None, &draft).is_err());
    // A file that is not a JSON array remains a hard error.
    fs::write(&path, "{}").unwrap();
    assert!(ssh::list_environments(&path).is_err());
}

#[test]
fn removing_an_entry_keeps_invalid_siblings_for_repair() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("ssh.json");
    let entry = |id: &str, alias: &str| serde_json::json!({"id":id,"name":"n","connection":{"mode":"alias","alias":alias}});
    std::fs::write(
        &path,
        serde_json::to_string(&vec![entry("a", "one"), entry("b", "-bad")]).unwrap(),
    )
    .unwrap();
    ssh::remove_environment(&path, "a").unwrap();
    let remaining: Vec<serde_json::Value> =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(remaining, vec![entry("b", "-bad")]);
}

#[test]
fn registry_edit_replaces_in_place_and_duplicate_destination_is_refused() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("ssh.json");
    let draft = |alias: &str| SshEnvironmentDraft {
        name: "n".into(),
        connection: SshConnection::Alias {
            alias: alias.into(),
        },
    };
    let first = ssh::save_environment(&path, None, &draft("one")).unwrap();
    let second = ssh::save_environment(&path, None, &draft("two")).unwrap();
    // Same destination under a new registration is refused.
    assert!(ssh::save_environment(&path, None, &draft("one")).is_err());
    // Editing keeps the original position.
    let renamed = SshEnvironmentDraft {
        name: "renamed".into(),
        ..draft("one")
    };
    ssh::save_environment(&path, Some(&first.id), &renamed).unwrap();
    let ids: Vec<String> = ssh::list_environments(&path)
        .unwrap()
        .into_iter()
        .map(|env| env.id)
        .collect();
    assert_eq!(ids, vec![first.id.clone(), second.id.clone()]);
    assert_eq!(ssh::list_environments(&path).unwrap()[0].name, "renamed");
}

#[cfg(unix)]
#[test]
fn inventory_discards_result_when_config_port_changes_midway() {
    use agents_manager_core::{domain::SshErrorKind, error::CoreError};
    let tmp = tempdir().unwrap();
    let counter = tmp.path().join("count");
    // First `-G` reports port 22, later ones 2222: the re-resolution after
    // connecting must discard the inventory instead of reporting 22.
    let body = format!(
        "#!/bin/sh\nfor a in \"$@\"; do if [ \"$a\" = \"-G\" ]; then \
         n=$(cat '{c}' 2>/dev/null || echo 0); n=$((n+1)); echo $n > '{c}'; \
         if [ $n -eq 1 ]; then printf 'port 22\\n'; else printf 'port 2222\\n'; fi; \
         exit 0; fi; done\n{VALID_INVENTORY}\n",
        c = counter.display()
    );
    let transport = fake_ssh_transport(&tmp, &body, 5_000);
    match transport.inventory(&alias_draft()) {
        Err(CoreError::SshError {
            kind: SshErrorKind::Protocol,
            message,
        }) => assert!(message.contains("changed"), "{message}"),
        other => panic!("expected TOCTOU discard, got {other:?}"),
    }
}

#[cfg(unix)]
#[test]
fn errors_are_typed_and_timeout_does_not_wait_for_children() {
    use agents_manager_core::{domain::SshErrorKind, error::CoreError};
    use std::time::{Duration, Instant};
    let tmp = tempdir().unwrap();
    let script = tmp.path().join("ssh");
    write_executable(&script, "#!/bin/sh\nsleep 2 &\nwait\n");
    let draft = SshEnvironmentDraft {
        name: "x".into(),
        connection: SshConnection::Alias {
            alias: "lab".into(),
        },
    };
    let transport = ssh::SshTransport::new(script, None, Duration::from_millis(100));
    let start = Instant::now();
    assert!(matches!(
        transport.inventory(&draft),
        Err(CoreError::SshError {
            kind: SshErrorKind::Timeout,
            ..
        })
    ));
    assert!(start.elapsed() < Duration::from_secs(1));
    let missing = ssh::SshTransport::new(tmp.path().join("missing"), None, Duration::from_secs(1));
    assert!(matches!(
        missing.inventory(&draft),
        Err(CoreError::SshError {
            kind: SshErrorKind::ClientUnavailable,
            ..
        })
    ));
    for draft in [
        SshEnvironmentDraft {
            name: "x".into(),
            connection: SshConnection::Manual {
                host: "host".into(),
                user: "--option".into(),
                port: 22,
            },
        },
        SshEnvironmentDraft {
            name: "x".into(),
            connection: SshConnection::Manual {
                host: "host".into(),
                user: "user".into(),
                port: 0,
            },
        },
    ] {
        assert!(matches!(
            transport.inventory(&draft),
            Err(CoreError::SshError {
                kind: SshErrorKind::InvalidInput,
                ..
            })
        ));
    }
}

#[cfg(unix)]
fn fake_ssh_transport(tmp: &tempfile::TempDir, body: &str, timeout_ms: u64) -> ssh::SshTransport {
    let script = tmp.path().join("ssh");
    write_executable(&script, body);
    ssh::SshTransport::new(script, None, std::time::Duration::from_millis(timeout_ms))
}

#[cfg(unix)]
fn alias_draft() -> SshEnvironmentDraft {
    SshEnvironmentDraft {
        name: "x".into(),
        connection: SshConnection::Alias {
            alias: "lab".into(),
        },
    }
}

/// Branch helper emitted at the top of every fake `ssh`: `-G` calls print a
/// minimal resolved config, other calls run `OTHER`.
#[cfg(unix)]
fn fake_ssh_script(config_output: &str, other: &str) -> String {
    format!(
        "#!/bin/sh\nfor a in \"$@\"; do if [ \"$a\" = \"-G\" ]; then printf '%s' \"{config_output}\"; exit 0; fi; done\n{other}\n"
    )
}

#[cfg(unix)]
const VALID_INVENTORY: &str = "printf 'AM_SSH_INVENTORY_V1\\nhost=remote\\nuser=alice\\nclaude=0\\ncodex=1\\nAM_SSH_END_V1\\n'";

#[cfg(unix)]
#[test]
fn inventory_drains_oversized_stderr_instead_of_timing_out() {
    use std::time::{Duration, Instant};
    let tmp = tempdir().unwrap();
    let body = fake_ssh_script(
        "port 22\n",
        &format!("head -c 200000 /dev/zero >&2\n{VALID_INVENTORY}"),
    );
    let transport = fake_ssh_transport(&tmp, &body, 5_000);
    let start = Instant::now();
    let result = transport.inventory(&alias_draft()).unwrap();
    assert!(start.elapsed() < Duration::from_secs(4));
    assert_eq!(result.host, "remote");
    assert_eq!(result.user, "alice");
    assert_eq!(result.port, 22);
    assert!(!result.claude && result.codex);
}

#[cfg(unix)]
#[test]
fn inventory_oversized_stdout_is_protocol_not_timeout() {
    use agents_manager_core::{domain::SshErrorKind, error::CoreError};
    use std::time::{Duration, Instant};
    let tmp = tempdir().unwrap();
    let body = fake_ssh_script("port 22\n", "head -c 200000 /dev/zero");
    let transport = fake_ssh_transport(&tmp, &body, 5_000);
    let start = Instant::now();
    assert!(matches!(
        transport.inventory(&alias_draft()),
        Err(CoreError::SshError {
            kind: SshErrorKind::Protocol,
            ..
        })
    ));
    assert!(start.elapsed() < Duration::from_secs(4));
}

#[cfg(unix)]
#[test]
fn inventory_descendant_holding_pipe_fails_fast_with_protocol() {
    use agents_manager_core::{domain::SshErrorKind, error::CoreError};
    use std::time::{Duration, Instant};
    let tmp = tempdir().unwrap();
    // Background sleeper inherits stdout/stderr and outlives the fake ssh exit,
    // so the reader threads never see EOF until it finishes (3s).
    let body = fake_ssh_script("port 22\n", &format!("(sleep 3) &\n{VALID_INVENTORY}"));
    let transport = fake_ssh_transport(&tmp, &body, 500);
    let start = Instant::now();
    assert!(matches!(
        transport.inventory(&alias_draft()),
        Err(CoreError::SshError {
            kind: SshErrorKind::Protocol,
            ..
        })
    ));
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "join must be bounded by the timeout, took {:?}",
        start.elapsed()
    );
}

#[cfg(unix)]
#[test]
fn inventory_rejects_proxy_and_records_hardened_args() {
    use agents_manager_core::{domain::SshErrorKind, error::CoreError};
    let tmp = tempdir().unwrap();
    let record = tmp.path().join("argv.log");
    let record_line = format!("printf '%s\\n' \"$@\" >> '{}'\n", record.display());
    // Proxy advertised by -G: inventory must refuse before any real connection.
    let body = fake_ssh_script(
        "port 22\nproxyjump bastion\n",
        &format!("{record_line}{VALID_INVENTORY}"),
    );
    let transport = fake_ssh_transport(&tmp, &body, 5_000);
    match transport.inventory(&alias_draft()) {
        Err(CoreError::SshError {
            kind: SshErrorKind::Protocol,
            message,
        }) => assert!(
            message.contains("ProxyJump"),
            "proxy rejection must be actionable in the Environments UI: {message}"
        ),
        other => panic!("expected proxy rejection, got {other:?}"),
    }
    assert!(
        !record.exists(),
        "no non-config ssh invocation may run for a proxy destination"
    );

    // Clean destination: the non-config call carries hardened args, -G does not.
    let body = fake_ssh_script(
        "port 22\n",
        &format!(
            "printf 'CALL\\n%s\\n' \"$@\" >> '{}'\n{VALID_INVENTORY}",
            record.display()
        ),
    );
    // The -G branch exits before recording, so this asserts the real
    // (non-config) invocation argv; the absence of overrides under -G is
    // covered by the hardened_args unit test in ssh.rs.
    let transport = fake_ssh_transport(&tmp, &body, 5_000);
    transport.inventory(&alias_draft()).unwrap();
    let logged = std::fs::read_to_string(&record).unwrap();
    for expected in [
        "ProxyJump=none",
        "ProxyCommand=none",
        "ControlMaster=no",
        "ControlPath=none",
        "BatchMode=yes",
        "StrictHostKeyChecking=yes",
    ] {
        assert!(
            logged.contains(expected),
            "argv missing {expected}: {logged}"
        );
    }
}

#[cfg(unix)]
#[test]
fn real_openssh_alias_and_manual_auth_identity_and_host_key_failures() {
    use agents_manager_core::{domain::SshErrorKind, error::CoreError};
    use std::{
        fs,
        net::{TcpListener, TcpStream},
        os::unix::fs::{PermissionsExt, symlink},
        process::{Child, Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    fn run_keygen(path: &std::path::Path) {
        let status = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", ""])
            .arg("-f")
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success());
    }
    let temp = tempdir().unwrap();
    let root = temp.path();
    let server_key = root.join("host_key");
    let client_key = root.join("client_key");
    let wrong_key = root.join("wrong_key");
    run_keygen(&server_key);
    run_keygen(&client_key);
    run_keygen(&wrong_key);
    fs::copy(root.join("client_key.pub"), root.join("authorized_keys")).unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let user = String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout)
        .unwrap()
        .trim()
        .to_owned();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    for name in ["hostname", "id"] {
        let source = ["/usr/bin", "/bin", "/usr/local/bin"]
            .iter()
            .map(|dir| std::path::Path::new(dir).join(name))
            .find(|candidate| candidate.is_file())
            .unwrap_or_else(|| panic!("{name} not found on this platform"));
        symlink(source, bin.join(name)).unwrap();
    }
    let claude = bin.join("claude");
    let marker = root.join("agent_was_executed");
    write_executable(
        &claude,
        &format!("#!/bin/sh\nprintf executed > '{}'\n", marker.display()),
    );
    let forced = root.join("command.sh");
    write_executable(
        &forced,
        &format!(
            "#!/bin/sh\nPATH='{}'; export PATH\nexec /bin/sh -c \"$SSH_ORIGINAL_COMMAND\"\n",
            bin.display()
        ),
    );
    let sshd = std::env::var_os("AGENTS_MANAGER_SSHD")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "/usr/sbin/sshd".into());
    if !sshd.is_file() {
        eprintln!(
            "skipping: sshd not found at {} (set AGENTS_MANAGER_SSHD or install openssh-server)",
            sshd.display()
        );
        return;
    }
    let mut extra = String::new();
    if let Some(base) = sshd.parent().and_then(|p| p.parent()) {
        let session = base.join("lib/openssh/sshd-session");
        let auth = base.join("lib/openssh/sshd-auth");
        if session.exists() && auth.exists() {
            extra = format!(
                "SshdSessionPath {}\nSshdAuthPath {}\n",
                session.display(),
                auth.display()
            );
        }
    }
    let server_config = root.join("sshd_config");
    fs::write(&server_config,format!("Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nPidFile {}\nAuthorizedKeysFile {}\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nUsePAM no\nStrictModes no\nAllowUsers {user}\nForceCommand {}\nSetEnv HOME={}\n{extra}",server_key.display(),root.join("pid").display(),root.join("authorized_keys").display(),forced.display(),root.display())).unwrap();
    let server = Command::new(&sshd)
        .arg("-D")
        .arg("-e")
        .arg("-f")
        .arg(&server_config)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut server = Server(server);
    let start = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(
            server.0.try_wait().unwrap().is_none(),
            "sshd exited; verify isolated sshd dependencies"
        );
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "sshd did not start"
        );
        thread::sleep(Duration::from_millis(20));
    }
    let hostkey = fs::read_to_string(root.join("host_key.pub")).unwrap();
    let known = root.join("known_hosts");
    fs::write(&known, format!("[127.0.0.1]:{port} {hostkey}")).unwrap();
    let config = root.join("ssh_config");
    let make_config = |key: &std::path::Path, known: &std::path::Path| {
        format!(
            "Host lab\n  HostName 127.0.0.1\n  User {user}\n  Port {port}\nHost *\n  IdentityFile {}\n  IdentitiesOnly yes\n  UserKnownHostsFile {}\n  GlobalKnownHostsFile /dev/null\n  IdentityAgent none\n",
            key.display(),
            known.display()
        )
    };
    fs::write(&config, make_config(&client_key, &known)).unwrap();
    let transport =
        ssh::SshTransport::new("ssh".into(), Some(config.clone()), Duration::from_secs(5));
    let alias = SshEnvironmentDraft {
        name: "alias".into(),
        connection: SshConnection::Alias {
            alias: "lab".into(),
        },
    };
    let manual = SshEnvironmentDraft {
        name: "manual".into(),
        connection: SshConnection::Manual {
            host: "127.0.0.1".into(),
            user: user.clone(),
            port,
        },
    };
    for draft in [&alias, &manual] {
        let result = transport.inventory(draft).unwrap();
        assert_eq!(result.user, user);
        assert!(!result.host.is_empty());
        assert_eq!(result.port, port);
        assert!(result.claude);
        assert!(!result.codex);
    }
    assert!(!marker.exists(), "inventory must not execute agents");
    fs::remove_file(claude).unwrap();
    let absent = transport.inventory(&alias).unwrap();
    assert!(!absent.claude && !absent.codex);
    let local_bin = root.join(".local/bin");
    fs::create_dir_all(&local_bin).unwrap();
    let local_claude = local_bin.join("claude");
    let local_codex = local_bin.join("codex");
    for path in [&local_claude, &local_codex] {
        write_executable(
            path,
            &format!("#!/bin/sh\nprintf executed > '{}'\n", marker.display()),
        );
    }
    let outside_path = transport.inventory(&alias).unwrap();
    assert!(outside_path.claude && outside_path.codex);
    assert!(!marker.exists(), "inventory must not execute agents");
    fs::set_permissions(&local_codex, fs::Permissions::from_mode(0o600)).unwrap();
    let not_executable = transport.inventory(&alias).unwrap();
    assert!(not_executable.claude && !not_executable.codex);
    let empty = root.join("empty_known_hosts");
    fs::write(&empty, "").unwrap();
    fs::write(&config, make_config(&client_key, &empty)).unwrap();
    assert!(matches!(
        transport.inventory(&alias),
        Err(CoreError::SshError {
            kind: SshErrorKind::HostKey,
            ..
        })
    ));
    let changed = root.join("changed_known_hosts");
    fs::write(
        &changed,
        format!(
            "[127.0.0.1]:{port} {}",
            fs::read_to_string(root.join("wrong_key.pub")).unwrap()
        ),
    )
    .unwrap();
    fs::write(&config, make_config(&client_key, &changed)).unwrap();
    assert!(matches!(
        transport.inventory(&alias),
        Err(CoreError::SshError {
            kind: SshErrorKind::HostKey,
            ..
        })
    ));
    fs::write(&config, make_config(&wrong_key, &known)).unwrap();
    assert!(matches!(
        transport.inventory(&alias),
        Err(CoreError::SshError {
            kind: SshErrorKind::Authentication,
            ..
        })
    ));
}
