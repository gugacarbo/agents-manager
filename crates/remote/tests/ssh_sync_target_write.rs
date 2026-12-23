#![allow(clippy::unwrap_used)]
//! Library sync-target writes must be conditional, atomic, refuse links and
//! keep strict host keys. These cases were covered through the single-file
//! editor, which is gone; they now run against the write that remains.
#[cfg(target_os = "linux")]
#[allow(clippy::duplicate_mod)]
mod common;

#[cfg(target_os = "linux")]
#[test]
fn real_openssh_sync_target_writes_are_conditional_atomic_and_fail_closed() {
    use agents_manager_core::{
        domain::{AgentKind, ConfigCategory, SshConnection, SshEnvironmentDraft, SshErrorKind},
        error::CoreError,
    };
    use agents_manager_remote::{remote_config, ssh::SshTransport};
    use sha2::Digest;
    use std::{
        fs,
        net::TcpListener,
        net::TcpStream,
        os::unix::fs::{MetadataExt, PermissionsExt, symlink},
        process::{Child, Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    use tempfile::tempdir;

    struct Guard(Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    fn key(path: &std::path::Path) {
        assert!(
            Command::new("ssh-keygen")
                .args(["-q", "-t", "ed25519", "-N", ""])
                .arg("-f")
                .arg(path)
                .status()
                .unwrap()
                .success()
        );
    }

    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let home = root.join("synthetic-home");
    fs::create_dir_all(home.join(".claude")).unwrap();
    let file = home.join(".claude/settings.json");
    fs::write(&file, b"{\"theme\":\"dark\"}\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();

    let shim = root.join("pwshim.c");
    fs::write(&shim,r#"#define _GNU_SOURCE
#include <pwd.h>
#include <stdlib.h>
#include <dlfcn.h>
struct passwd *getpwuid(uid_t id) { static struct passwd copy; struct passwd *(*original)(uid_t)=dlsym(RTLD_NEXT,"getpwuid"); struct passwd *p=original(id); if (!p) return p; copy=*p; copy.pw_dir=getenv("AM_TEST_HOME"); return &copy; }
int getpwuid_r(uid_t id, struct passwd *pwd, char *buf, size_t len, struct passwd **result) { int (*original)(uid_t,struct passwd*,char*,size_t,struct passwd**)=dlsym(RTLD_NEXT,"getpwuid_r"); int ret=original(id,pwd,buf,len,result); if (!ret && *result) pwd->pw_dir=getenv("AM_TEST_HOME"); return ret; }
"#).unwrap();
    let so = root.join("pwshim.so");
    assert!(
        Command::new("cc")
            .args(["-shared", "-fPIC"])
            .arg(&shim)
            .args(["-o"])
            .arg(&so)
            .arg("-ldl")
            .status()
            .unwrap()
            .success()
    );

    let host = root.join("host");
    let client = root.join("client");
    key(&host);
    key(&client);
    let other_host = root.join("other-host");
    key(&other_host);
    fs::copy(root.join("client.pub"), root.join("authorized_keys")).unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let user = String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout)
        .unwrap()
        .trim()
        .to_owned();

    let wrapper = root.join("force.sh");
    let wrapper_body = format!(
        "#!/bin/sh\nexport AM_TEST_HOME='{}' LD_PRELOAD='{}'\n[ \"$(/usr/bin/python3 -c 'import os,pwd; print(pwd.getpwuid(os.getuid()).pw_dir)')\" = \"$AM_TEST_HOME\" ] || exit 99\nexec /bin/sh -c \"$SSH_ORIGINAL_COMMAND\"\n",
        home.display(),
        so.display(),
    );
    fs::write(&wrapper, wrapper_body).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();

    let Some(sshd) = common::sshd_or_skip() else {
        return;
    };
    let mut extra = String::new();
    if let Some(base) = sshd.parent().and_then(std::path::Path::parent) {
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
    let cfg = root.join("sshd_config");
    fs::write(&cfg,format!("Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nPidFile {}\nAuthorizedKeysFile {}\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nUsePAM no\nStrictModes no\nAllowUsers {user}\nForceCommand {}\nSetEnv HOME={}\n{extra}",host.display(),root.join("pid").display(),root.join("authorized_keys").display(),wrapper.display(),home.display())).unwrap();
    let child = Command::new(sshd)
        .args(["-D", "-e", "-f"])
        .arg(cfg)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _server = Guard(child);
    let start = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(20));
    }

    let known = root.join("known_hosts");
    fs::write(
        &known,
        format!(
            "[127.0.0.1]:{port} {}",
            fs::read_to_string(root.join("host.pub")).unwrap()
        ),
    )
    .unwrap();
    let ssh_config = |known_hosts: &std::path::Path| {
        let cfg = root.join("ssh_config");
        fs::write(&cfg,format!("Host fixture\n HostName 127.0.0.1\n User {user}\n Port {port}\n IdentityFile {}\n IdentitiesOnly yes\n IdentityAgent none\n UserKnownHostsFile {}\n GlobalKnownHostsFile /dev/null\n",client.display(),known_hosts.display())).unwrap();
        cfg
    };
    let transport = SshTransport::new(
        "ssh".into(),
        Some(ssh_config(&known)),
        Duration::from_secs(10),
    );
    let draft = SshEnvironmentDraft {
        name: "fixture".into(),
        connection: SshConnection::Alias {
            alias: "fixture".into(),
        },
    };
    let write = |expected: Option<&str>, content: &str| {
        remote_config::write_remote_sync_target(
            &transport,
            &draft,
            AgentKind::ClaudeCode,
            ConfigCategory::Settings,
            "",
            expected,
            content,
            None,
            &[],
        )
    };

    // Read the current digest, then write conditionally on it.
    let first = remote_config::read_remote_sync_target(
        &transport,
        &draft,
        AgentKind::ClaudeCode,
        ConfigCategory::Settings,
        "",
    )
    .unwrap();
    assert!(first.exists);
    assert_eq!(first.path, file.display().to_string());
    let first_sha = first.sha256.clone().unwrap();
    let before = fs::metadata(&file).unwrap();

    // A stale expectation is a conflict and leaves the file untouched.
    assert!(matches!(
        write(Some("stale"), "{\"theme\":\"stale\"}"),
        Err(CoreError::ExternalConflict)
    ));
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"theme\":\"dark\"}\n");

    // The conditional write replaces the file atomically, keeps its mode and
    // leaves no temporary behind.
    let written = write(Some(&first_sha), "{\"theme\":\"light\"}").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"theme\":\"light\"}");
    assert_eq!(
        written,
        format!("{:x}", sha2::Sha256::digest(b"{\"theme\":\"light\"}"))
    );
    let after = fs::metadata(&file).unwrap();
    assert_eq!(before.mode() & 0o7777, after.mode() & 0o7777);
    let leftovers: Vec<_> = fs::read_dir(home.join(".claude"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".agents-manager-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    // A change made after the read is detected, not overwritten.
    let seen = remote_config::read_remote_sync_target(
        &transport,
        &draft,
        AgentKind::ClaudeCode,
        ConfigCategory::Settings,
        "",
    )
    .unwrap();
    fs::write(&file, "{}\n").unwrap();
    assert!(matches!(
        write(seen.sha256.as_deref(), "{\"theme\":\"late\"}"),
        Err(CoreError::ExternalConflict)
    ));
    assert_eq!(fs::read_to_string(&file).unwrap(), "{}\n");

    // A symbolic link at the target is refused and its destination untouched.
    let outside = home.join("outside.json");
    fs::write(&outside, "outside\n").unwrap();
    fs::remove_file(&file).unwrap();
    symlink(&outside, &file).unwrap();
    assert!(matches!(
        write(None, "{\"theme\":\"link\"}"),
        Err(CoreError::PathNotAllowed { .. })
    ));
    assert!(
        fs::symlink_metadata(&file)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&outside).unwrap(), "outside\n");
    fs::remove_file(&file).unwrap();
    fs::write(&file, "{}\n").unwrap();

    // Strict host keys: a pinned key that does not match refuses the write
    // before anything is sent.
    let wrong_known = root.join("wrong_known_hosts");
    fs::write(
        &wrong_known,
        format!(
            "[127.0.0.1]:{port} {}",
            fs::read_to_string(root.join("other-host.pub")).unwrap()
        ),
    )
    .unwrap();
    let strict = SshTransport::new(
        "ssh".into(),
        Some(ssh_config(&wrong_known)),
        Duration::from_secs(10),
    );
    let refused = remote_config::write_remote_sync_target(
        &strict,
        &draft,
        AgentKind::ClaudeCode,
        ConfigCategory::Settings,
        "",
        None,
        "{\"theme\":\"pinned\"}",
        None,
        &[],
    );
    assert!(
        matches!(
            refused,
            Err(CoreError::SshError {
                kind: SshErrorKind::HostKey,
                ..
            })
        ),
        "{refused:?}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "{}\n");
}

#[cfg(unix)]
#[test]
fn lost_confirmation_on_sync_target_write_is_unconfirmed_and_not_retried() {
    use agents_manager_core::{
        domain::{AgentKind, ConfigCategory, SshConnection, SshEnvironmentDraft},
        error::CoreError,
    };
    use agents_manager_remote::{remote_config, ssh::SshTransport};
    use sha2::Digest;
    use std::{fs, os::unix::fs::OpenOptionsExt, time::Duration};
    use tempfile::tempdir;

    let tmp = tempdir().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(home.join(".claude")).unwrap();
    let target = home.join(".claude/settings.json");
    let original = "{\"theme\":\"dark\"}";
    fs::write(&target, original).unwrap();
    let counter = tmp.path().join("attempts");
    let program = tmp.path().join("ssh-fixture");
    // The fake client writes the requested content and then drops the session
    // before answering, which is the lost-confirmation case.
    let code = format!(
        r#"#!/usr/bin/env python3
import json,sys
if '-G' in sys.argv: print('port 22'); sys.exit(0)
print('debug1: Connecting to fixture port 22',file=sys.stderr,flush=True)
print('debug1: Server host key: ssh-ed25519 SHA256:fixture',file=sys.stderr,flush=True)
print(json.dumps({{'host':'fixture','user':'fixture','home':{home:?}}}),flush=True)
for line in sys.stdin:
 req=json.loads(line)
 open({counter:?},'a').write('x')
 open({target:?},'w').write(req['content'])
 sys.exit(1)
"#,
        home = home.to_str().unwrap(),
        target = target.to_str().unwrap(),
        counter = counter.to_str().unwrap()
    );
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o700)
            .open(&program)
            .unwrap();
        file.write_all(code.as_bytes()).unwrap();
        file.sync_all().unwrap();
    }
    let transport = SshTransport::new(program, None, Duration::from_secs(15));
    let draft = SshEnvironmentDraft {
        name: "fixture".into(),
        connection: SshConnection::Alias {
            alias: "fixture".into(),
        },
    };
    let requested = "{\"theme\":\"light\"}";
    let expected = format!("{:x}", sha2::Sha256::digest(original.as_bytes()));
    let result = remote_config::write_remote_sync_target(
        &transport,
        &draft,
        AgentKind::ClaudeCode,
        ConfigCategory::Settings,
        "",
        Some(&expected),
        requested,
        None,
        &[],
    );
    assert!(
        matches!(result, Err(CoreError::RemoteUnconfirmed)),
        "{result:?}"
    );
    assert_eq!(fs::read_to_string(&target).unwrap(), requested);
    assert_eq!(fs::read_to_string(counter).unwrap(), "x");
}
