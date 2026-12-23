#![allow(clippy::unwrap_used)]

#[cfg(target_os = "linux")]
#[test]
fn discovers_global_configs_for_all_agents_and_refuses_symlinks_over_real_ssh() {
    use agents_manager_core::{
        domain::{AgentKind, ConfigCategory, ConfigFormat, SshConnection, SshEnvironmentDraft},
        error::CoreError,
    };
    use agents_manager_remote::{remote_config, ssh::SshTransport};
    use std::{
        fs,
        io::Write,
        net::{TcpListener, TcpStream},
        os::unix::fs::{OpenOptionsExt, symlink},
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

    fn write_executable(path: &std::path::Path, contents: &str) {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o700)
            .open(path)
            .unwrap();
        file.write_all(contents.as_bytes()).unwrap();
        file.sync_all().unwrap();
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

    // Claude Code global files
    fs::create_dir_all(home.join(".claude/skills/deploy/scripts")).unwrap();
    fs::write(
        home.join(".claude.json"),
        r#"{"mcpServers":{"gh":{"command":"npx"}}}"#,
    )
    .unwrap();
    fs::write(home.join(".claude/settings.json"), r#"{"theme":"dark"}"#).unwrap();
    fs::write(home.join(".claude/CLAUDE.md"), "# Claude Rules").unwrap();
    fs::write(
        home.join(".claude/skills/deploy/SKILL.md"),
        "# Deploy Skill",
    )
    .unwrap();
    fs::write(
        home.join(".claude/skills/deploy/scripts/run.sh"),
        "#!/bin/sh\necho hi\n",
    )
    .unwrap();

    // Symlink traps for Claude
    symlink("/etc/hosts", home.join(".claude/.claude.json")).unwrap();
    symlink("/etc", home.join(".claude/skills/escape-dir")).unwrap();
    fs::create_dir_all(home.join(".claude/skills/tainted")).unwrap();
    fs::write(home.join(".claude/skills/tainted/SKILL.md"), "# Tainted").unwrap();
    symlink("/etc/hosts", home.join(".claude/skills/tainted/leak.txt")).unwrap();

    // Codex global files
    fs::create_dir_all(home.join(".codex/skills/review")).unwrap();
    fs::write(
        home.join(".codex/config.toml"),
        "model = \"gpt-5\"\n[mcp_servers.docs]\ncommand = \"uvx\"\n",
    )
    .unwrap();
    fs::write(home.join(".codex/AGENTS.md"), "# Codex Rules").unwrap();
    fs::write(home.join(".codex/skills/review/SKILL.md"), "# Review Skill").unwrap();

    // Antigravity global files
    fs::create_dir_all(home.join(".gemini/config/rules")).unwrap();
    fs::create_dir_all(home.join(".gemini/config/skills/design/references")).unwrap();
    fs::write(
        home.join(".gemini/config/config.json"),
        r#"{"telemetry":false}"#,
    )
    .unwrap();
    fs::write(
        home.join(".gemini/config/mcp_config.json"),
        r#"{"mcpServers":{"figma":{"url":"https://mcp.figma.com"}}}"#,
    )
    .unwrap();
    fs::write(home.join(".gemini/GEMINI.md"), "# Antigravity Global").unwrap();
    fs::write(
        home.join(".gemini/config/rules/coding.md"),
        "# Coding Standards",
    )
    .unwrap();
    fs::write(
        home.join(".gemini/config/skills/design/SKILL.md"),
        "# Design Skill",
    )
    .unwrap();
    fs::write(
        home.join(".gemini/config/skills/design/references/tokens.md"),
        "# Tokens",
    )
    .unwrap();

    // Compile pwshim.so so remote_config.py resolves synthetic home
    let shim = root.join("pwshim.c");
    fs::write(
        &shim,
        r#"#define _GNU_SOURCE
#include <pwd.h>
#include <stdlib.h>
#include <dlfcn.h>
struct passwd *getpwuid(uid_t id) { static struct passwd copy; struct passwd *(*original)(uid_t)=dlsym(RTLD_NEXT,"getpwuid"); struct passwd *p=original(id); if (!p) return p; copy=*p; copy.pw_dir=getenv("AM_TEST_HOME"); return &copy; }
int getpwuid_r(uid_t id, struct passwd *pwd, char *buf, size_t len, struct passwd **result) { int (*original)(uid_t,struct passwd*,char*,size_t,struct passwd**)=dlsym(RTLD_NEXT,"getpwuid_r"); int ret=original(id,pwd,buf,len,result); if (!ret && *result) pwd->pw_dir=getenv("AM_TEST_HOME"); return ret; }
"#,
    )
    .unwrap();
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
    write_executable(
        &wrapper,
        &format!(
            "#!/bin/sh\nexport AM_TEST_HOME='{}' LD_PRELOAD='{}'\nexec /bin/sh -c \"$SSH_ORIGINAL_COMMAND\"\n",
            home.display(),
            so.display()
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
    fs::write(
        &cfg,
        format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nPidFile {}\nAuthorizedKeysFile {}\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nUsePAM no\nStrictModes no\nAllowUsers {user}\nForceCommand {}\nSetEnv HOME={}\n{extra}",
            host.display(),
            root.join("pid").display(),
            root.join("authorized_keys").display(),
            wrapper.display(),
            home.display()
        ),
    )
    .unwrap();
    let child = Command::new(sshd)
        .args(["-D", "-e", "-f"])
        .arg(cfg)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut server = Guard(child);
    let start = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(server.0.try_wait().unwrap().is_none());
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
    let ssh_cfg = root.join("ssh_config");
    fs::write(
        &ssh_cfg,
        format!(
            "Host fixture\n HostName 127.0.0.1\n User {user}\n Port {port}\n IdentityFile {}\n IdentitiesOnly yes\n IdentityAgent none\n UserKnownHostsFile {}\n GlobalKnownHostsFile /dev/null\n",
            client.display(),
            known.display()
        ),
    )
    .unwrap();
    let transport = SshTransport::new("ssh".into(), Some(ssh_cfg), Duration::from_secs(10));
    let draft = SshEnvironmentDraft {
        name: "fixture".into(),
        connection: SshConnection::Alias {
            alias: "fixture".into(),
        },
    };

    let sources = remote_config::discover_library_sources(&transport, &draft).unwrap();

    // Verify all 3 agents and all 4 categories are discovered
    assert!(sources.iter().any(|s| s.agent == AgentKind::ClaudeCode
        && s.category == ConfigCategory::Mcps
        && s.relative_path == ".claude.json"));
    assert!(sources.iter().any(|s| s.agent == AgentKind::ClaudeCode
        && s.category == ConfigCategory::Settings
        && s.relative_path == ".claude/settings.json"));
    assert!(sources.iter().any(|s| s.agent == AgentKind::ClaudeCode
        && s.category == ConfigCategory::Rules
        && s.relative_path == ".claude/CLAUDE.md"));
    let deploy_skill = sources
        .iter()
        .find(|s| s.relative_path == ".claude/skills/deploy/SKILL.md")
        .unwrap();
    assert_eq!(deploy_skill.aux_files.len(), 1);
    assert_eq!(deploy_skill.aux_files[0].relative_path, "scripts/run.sh");
    assert_eq!(deploy_skill.aux_files[0].bytes, b"#!/bin/sh\necho hi\n");

    assert!(sources.iter().any(|s| s.agent == AgentKind::Codex
        && s.category == ConfigCategory::Settings
        && s.format == ConfigFormat::Toml
        && s.relative_path == ".codex/config.toml"));
    assert!(sources.iter().any(|s| s.agent == AgentKind::Codex
        && s.category == ConfigCategory::Rules
        && s.relative_path == ".codex/AGENTS.md"));
    assert!(sources.iter().any(|s| s.agent == AgentKind::Codex
        && s.category == ConfigCategory::Skills
        && s.relative_path == ".codex/skills/review/SKILL.md"));

    assert!(sources.iter().any(|s| s.agent == AgentKind::Antigravity
        && s.category == ConfigCategory::Settings
        && s.relative_path == ".gemini/config/config.json"));
    assert!(sources.iter().any(|s| s.agent == AgentKind::Antigravity
        && s.category == ConfigCategory::Mcps
        && s.relative_path == ".gemini/config/mcp_config.json"));
    assert!(sources.iter().any(|s| s.agent == AgentKind::Antigravity
        && s.category == ConfigCategory::Rules
        && s.relative_path == ".gemini/GEMINI.md"));
    assert!(sources.iter().any(|s| s.agent == AgentKind::Antigravity
        && s.category == ConfigCategory::Rules
        && s.relative_path == ".gemini/config/rules/coding.md"));
    let design_skill = sources
        .iter()
        .find(|s| s.relative_path == ".gemini/config/skills/design/SKILL.md")
        .unwrap();
    assert_eq!(design_skill.aux_files.len(), 1);
    assert_eq!(
        design_skill.aux_files[0].relative_path,
        "references/tokens.md"
    );

    // Symlink traps were NOT followed
    assert!(
        !sources
            .iter()
            .any(|s| s.relative_path == ".claude/.claude.json")
    );
    assert!(
        !sources
            .iter()
            .any(|s| s.relative_path.contains("escape-dir"))
    );
    let tainted = sources
        .iter()
        .find(|s| s.relative_path == ".claude/skills/tainted/SKILL.md")
        .unwrap();
    assert!(tainted.aux_files.is_empty());

    // Direct skill read works for clean skills and fails closed on symlinks & traversal
    let (content, aux, _) = remote_config::read_remote_skill_files(
        &transport,
        &draft,
        ".claude/skills/deploy/SKILL.md",
    )
    .unwrap();
    assert_eq!(content, "# Deploy Skill");
    assert_eq!(aux.len(), 1);
    assert_eq!(aux[0].relative_path, "scripts/run.sh");

    let sym_err = remote_config::read_remote_skill_files(
        &transport,
        &draft,
        ".claude/skills/tainted/SKILL.md",
    );
    assert!(matches!(sym_err, Err(CoreError::PathNotAllowed { .. })));

    let trav_err = remote_config::read_remote_skill_files(&transport, &draft, "../etc/passwd");
    assert!(matches!(trav_err, Err(CoreError::PathNotAllowed { .. })));
}
