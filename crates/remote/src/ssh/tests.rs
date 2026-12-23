#![allow(clippy::unwrap_used)]
//! Unit tests for the SSH registry and transport helpers.
use super::*;
use std::{fs, path::Path};

fn joined(args: &[String]) -> String {
    args.join(" ")
}

#[test]
fn hardened_args_are_shared_and_proxy_overrides_skip_config_mode() {
    let run_args = joined(&hardened_args(false, Duration::from_secs(15)));
    assert!(
        run_args.contains("ConnectTimeout=15"),
        "run args: {run_args}"
    );
    for expected in PROXY_HARDENED_ARGS {
        assert!(run_args.contains(expected), "run args missing {expected}");
    }
    let config_args = joined(&hardened_args(true, Duration::from_secs(7)));
    assert!(
        config_args.contains("ConnectTimeout=7"),
        "ConnectTimeout must derive from the transport timeout: {config_args}"
    );
    assert_eq!(
        connect_timeout_arg(Duration::from_millis(200)),
        "ConnectTimeout=1"
    );
    for expected in BASE_HARDENED_ARGS {
        assert!(config_args.contains(expected), "-G args missing {expected}");
    }
    assert!(
        !config_args.contains("ProxyJump") && !config_args.contains("ProxyCommand"),
        "-G mode must not hide a configured proxy: {config_args}"
    );
    // remote_command uses the same helper, so its argv carries the full set.
    let draft = SshEnvironmentDraft {
        name: "x".into(),
        connection: SshConnection::Alias {
            alias: "lab".into(),
        },
    };
    let command = SshTransport::default()
        .remote_command(&draft, "true")
        .unwrap();
    let argv = command
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    for expected in PROXY_HARDENED_ARGS.iter().chain(BASE_HARDENED_ARGS.iter()) {
        assert!(
            argv.contains(expected),
            "remote argv missing {expected}: {argv}"
        );
    }
    assert!(
        argv.starts_with("-v -T"),
        "remote argv keeps -v -T prefix: {argv}"
    );
}

#[test]
fn child_env_is_an_allowlist_with_c_locale() {
    let mut command = Command::new("ssh");
    configure_child_env(&mut command);
    let envs: Vec<(String, String)> = command
        .get_envs()
        .filter_map(|(key, value)| {
            value.map(|v| {
                (
                    key.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                )
            })
        })
        .collect();
    assert!(
        envs.iter()
            .any(|(k, _)| CHILD_ENV_ALLOWLIST.contains(&k.as_str()))
    );
    assert!(
        envs.iter()
            .all(|(k, _)| CHILD_ENV_ALLOWLIST.contains(&k.as_str()) || k == "LC_MESSAGES"),
        "non-allowlisted variables leaked: {envs:?}"
    );
    assert!(envs.iter().any(|(k, v)| k == "LC_MESSAGES" && v == "C"));
    assert!(!envs.iter().any(|(k, _)| k == "LD_PRELOAD"));
}

#[test]
fn bare_ssh_resolves_to_absolute_system_path() {
    let resolved = ssh_program(Path::new("ssh"));
    if Path::new("/usr/bin/ssh").exists() {
        assert_eq!(resolved, PathBuf::from("/usr/bin/ssh"));
    }
    assert_eq!(
        ssh_program(Path::new("/custom/ssh")),
        PathBuf::from("/custom/ssh")
    );
    assert_eq!(ssh_program(Path::new("./ssh")), PathBuf::from("./ssh"));
}

#[test]
fn stderr_classification_covers_host_key_auth_and_timeout() {
    let kind = |msg: &str| match classify_stderr(msg) {
        CoreError::SshError { kind, .. } => kind,
        other => panic!("expected SshError, got {other:?}"),
    };
    assert_eq!(kind("host key verification failed"), SshErrorKind::HostKey);
    assert_eq!(
        kind("warning: remote host identification has changed"),
        SshErrorKind::HostKey
    );
    assert_eq!(kind("no matching host key type"), SshErrorKind::HostKey);
    assert_eq!(
        kind("permission denied (publickey,password)"),
        SshErrorKind::Authentication
    );
    assert_eq!(
        kind("keyboard-interactive/pam: authentication failed"),
        SshErrorKind::Authentication
    );
    assert_eq!(kind("connection timed out"), SshErrorKind::Timeout);
    assert_eq!(kind("connect timeout"), SshErrorKind::Timeout);
    assert_eq!(
        kind("could not resolve hostname x"),
        SshErrorKind::Connection
    );
}

#[test]
fn drain_capped_keeps_cap_plus_one_and_reports_overflow() {
    let (kept, overflow) = drain_capped(std::io::Cursor::new(vec![b'a'; 70_000]), 65536);
    assert_eq!(kept.len(), 65537);
    assert!(overflow);
    let (kept, overflow) = drain_capped(std::io::Cursor::new(vec![b'a'; 65536]), 65536);
    assert_eq!(kept.len(), 65536);
    assert!(!overflow);
    let (kept, overflow) = drain_capped(std::io::Cursor::new(vec![b'a'; 10]), 65536);
    assert_eq!(kept.len(), 10);
    assert!(!overflow);
}

#[test]
fn remove_environment_tolerates_corrupt_sibling_entries() {
    let temp = tempfile::tempdir().unwrap();
    let registry = temp.path().join("ssh-environments.json");
    fs::write(
        &registry,
        r#"[
          {"id":"good","name":"Good","connection":{"mode":"alias","alias":"work"}},
          {"id":"bad-alias","name":"Bad","connection":{"mode":"alias","alias":"-bad"}},
          {"id":"shapeless"}
        ]"#,
    )
    .unwrap();
    // Listing skips the invalid siblings and keeps the valid entry...
    let ids: Vec<String> = list_environments(&registry)
        .unwrap()
        .into_iter()
        .map(|item| item.id)
        .collect();
    assert_eq!(ids, vec!["good".to_owned()]);
    // ...removing the valid entry works without a manual edit, and the
    // invalid siblings stay on disk verbatim for repair.
    remove_environment(&registry, "good").unwrap();
    assert_eq!(list_environments(&registry).unwrap(), vec![]);
    let remaining: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(&registry).unwrap()).unwrap();
    assert_eq!(remaining.len(), 2);
    // An invalid entry itself can also be removed by its raw id.
    fs::write(
        &registry,
        r#"[
          {"id":"broken","name":"","connection":{"mode":"alias","alias":"x"}},
          {"id":"kept","name":"Kept","connection":{"mode":"alias","alias":"y"}}
        ]"#,
    )
    .unwrap();
    remove_environment(&registry, "broken").unwrap();
    let items = list_environments(&registry).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, "kept");
}

#[test]
fn child_env_allowlist_keeps_agent_socket_and_kerberos_cache() {
    assert!(CHILD_ENV_ALLOWLIST.contains(&"XDG_RUNTIME_DIR"));
    assert!(CHILD_ENV_ALLOWLIST.contains(&"KRB5CCNAME"));
}

#[test]
fn session_failure_ignores_ssh_debug_lines() {
    let log = "debug1: sending command: /bin/sh -c '/usr/bin/python3 -u'\n\
               debug1: load_hostkeys: fopen /etc/ssh/ssh_known_hosts2: no such file or directory\n";
    assert!(classify_session_failure(log).is_none());
    let missing = format!("{log}/bin/sh: 1: /usr/bin/python3: not found\n");
    let text = format!("{:?}", classify_session_failure(&missing));
    assert!(text.contains("/usr/bin/python3"), "{text}");
}

#[test]
fn remove_environment_refuses_duplicate_ids_and_keeps_both() {
    let temp = tempfile::tempdir().unwrap();
    let registry = temp.path().join("ssh-environments.json");
    fs::write(
        &registry,
        r#"[
          {"id":"dup","name":"First","connection":{"mode":"alias","alias":"one"}},
          {"id":"dup","name":"Second","connection":{"mode":"alias","alias":"two"}}
        ]"#,
    )
    .unwrap();
    // Listing shows only the first entry; removing must not delete the hidden one.
    assert!(remove_environment(&registry, "dup").is_err());
    let remaining: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(&registry).unwrap()).unwrap();
    assert_eq!(remaining.len(), 2);
}
