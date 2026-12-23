//! SSH removal of rule blocks, against a real OpenSSH server whose home is a
//! temporary directory.
#![allow(clippy::unwrap_used)]
use super::remove_from_targets;
use agents_manager_core::{
    domain::{AgentKind, SshConnection, SshEnvironment},
    error::CoreError,
    library::RemoteRuleTarget,
};
use agents_manager_remote::ssh::SshTransport;
use std::{
    fs,
    net::{TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[path = "../../../../../crates/remote/tests/common/mod.rs"]
mod common;

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn key(path: &Path) {
    let status = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", ""])
        .arg("-f")
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

/// Serves `home` as the alias `fixture`; the alias `down` has no server.
fn serve(root: &Path, home: &Path, sshd: &Path) -> (Server, SshTransport) {
    // The account's home cannot be changed by env, so `getpwuid` is shimmed.
    let shim = root.join("pwshim.c");
    fs::write(&shim, r#"#define _GNU_SOURCE
#include <pwd.h>
#include <stdlib.h>
#include <dlfcn.h>
struct passwd *getpwuid(uid_t id) { static struct passwd copy; struct passwd *(*original)(uid_t)=dlsym(RTLD_NEXT,"getpwuid"); struct passwd *p=original(id); if (!p) return p; copy=*p; copy.pw_dir=getenv("AM_TEST_HOME"); return &copy; }
int getpwuid_r(uid_t id, struct passwd *pwd, char *buf, size_t len, struct passwd **result) { int (*original)(uid_t,struct passwd*,char*,size_t,struct passwd**)=dlsym(RTLD_NEXT,"getpwuid_r"); int ret=original(id,pwd,buf,len,result); if (!ret && *result) pwd->pw_dir=getenv("AM_TEST_HOME"); return ret; }
"#).unwrap();
    let so = root.join("pwshim.so");
    let compiled = Command::new("cc")
        .args(["-shared", "-fPIC"])
        .arg(&shim)
        .arg("-o")
        .arg(&so)
        .arg("-ldl")
        .status()
        .unwrap();
    assert!(compiled.success());
    let (host, client) = (root.join("host"), root.join("client"));
    key(&host);
    key(&client);
    fs::copy(root.join("client.pub"), root.join("authorized_keys")).unwrap();
    let wrapper = root.join("force.sh");
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nexport AM_TEST_HOME='{}' LD_PRELOAD='{}'\nexec /bin/sh -c \"$SSH_ORIGINAL_COMMAND\"\n",
            home.display(),
            so.display(),
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    let port = free_port();
    let user = String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout)
        .unwrap()
        .trim()
        .to_owned();
    let mut extra = String::new();
    if let Some(base) = sshd.parent().and_then(Path::parent) {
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
    fs::write(&cfg, format!("Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nPidFile {}\nAuthorizedKeysFile {}\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nUsePAM no\nStrictModes no\nAllowUsers {user}\nForceCommand {}\n{extra}", host.display(), root.join("pid").display(), root.join("authorized_keys").display(), wrapper.display())).unwrap();
    let server = Server(
        Command::new(sshd)
            .args(["-D", "-e", "-f"])
            .arg(cfg)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let start = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(20));
    }
    let host_key = fs::read_to_string(root.join("host.pub")).unwrap();
    let known = root.join("known_hosts");
    fs::write(&known, format!("[127.0.0.1]:{port} {host_key}")).unwrap();
    let ssh_config = root.join("ssh_config");
    let alias = |name: &str, port: u16| {
        format!(
            "Host {name}\n HostName 127.0.0.1\n User {user}\n Port {port}\n IdentityFile {}\n IdentitiesOnly yes\n IdentityAgent none\n UserKnownHostsFile {}\n GlobalKnownHostsFile /dev/null\n",
            client.display(),
            known.display()
        )
    };
    fs::write(
        &ssh_config,
        alias("fixture", port) + &alias("down", free_port()),
    )
    .unwrap();
    let transport = SshTransport::new("ssh".into(), Some(ssh_config), Duration::from_secs(10));
    (server, transport)
}

fn env(alias: &str) -> SshEnvironment {
    SshEnvironment {
        id: alias.into(),
        name: alias.into(),
        connection: SshConnection::Alias {
            alias: alias.into(),
        },
    }
}

#[test]
fn removes_only_the_block_and_writes_nothing_when_a_target_fails() {
    let Some(sshd) = common::sshd_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let home = root.join("home");
    let claude = home.join(".claude/CLAUDE.md");
    let codex = home.join(".codex/AGENTS.md");
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    let block = "<!-- agents-manager:rule rules--one start -->\r\nbody\r\n<!-- agents-manager:rule rules--one end -->";
    let original = "\u{feff}mine\r\nno final newline";
    let synced = format!("{original}\r\n{block}");
    let (_server, transport) = serve(root, &home, &sshd);
    let envs = [env("fixture"), env("down")];
    let backups = root.join("backups");
    let target = |env: &str, agent, path: &Path| RemoteRuleTarget {
        ssh_env_id: env.into(),
        agent,
        target_path: path.display().to_string(),
    };
    let claude_target = target("fixture", AgentKind::ClaudeCode, &claude);
    let remove = |targets| remove_from_targets(&transport, &envs, &backups, "rules--one", targets);

    // A second target that cannot be reached, or cannot be edited safely,
    // leaves the first one as it was.
    fs::write(&claude, &synced).unwrap();
    let unreachable = target("down", AgentKind::Codex, &codex);
    let refused = remove(vec![claude_target.clone(), unreachable]);
    assert!(
        matches!(refused, Err(CoreError::SshError { .. })),
        "{refused:?}"
    );
    let broken = "<!-- agents-manager:rule rules--one start -->\n";
    fs::write(&codex, broken).unwrap();
    let codex_target = target("fixture", AgentKind::Codex, &codex);
    let refused = remove(vec![claude_target.clone(), codex_target.clone()]);
    assert!(
        matches!(refused, Err(CoreError::MalformedRuleMarkers { .. })),
        "{refused:?}"
    );
    assert_eq!(fs::read_to_string(&claude).unwrap(), synced);
    assert_eq!(fs::read_to_string(&codex).unwrap(), broken);

    // An unregistered environment and a missing file are skipped.
    fs::remove_file(&codex).unwrap();
    let gone = target("gone", AgentKind::Codex, &codex);
    remove(vec![claude_target, codex_target, gone]).unwrap();
    assert_eq!(fs::read_to_string(&claude).unwrap(), original);
    assert!(!codex.exists());
    let saved: Vec<String> = fs::read_dir(&backups)
        .unwrap()
        .map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    assert!(saved.contains(&synced), "{saved:?}");
}
