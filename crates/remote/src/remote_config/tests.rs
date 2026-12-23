#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::*;

fn claude_home_doc(content: &str) -> RemoteConfigDocument {
    RemoteConfigDocument {
        entry: entry(RemoteConfigId::ClaudeHome),
        host: "h".into(),
        user: "u".into(),
        port: 22,
        path: "/home/u/.claude.json".into(),
        content: content.into(),
        sha256: hash(content.as_bytes()),
        secret_spans: vec![],
        host_key: "k".into(),
        device: 1,
        inode: 1,
        mode: 0o600,
        uid: 1,
        gid: 1,
        metadata_hash: "m".into(),
    }
}

#[test]
fn duplicate_json_keys_are_rejected_for_claude_home_and_nested() {
    let doc = claude_home_doc("{\"projects\":{}}");
    assert!(validate_draft(&doc, "{\"theme\":\"dark\",\"projects\":{}}").is_ok());
    // Duplicated protected key at the top level.
    assert!(matches!(
        validate_draft(&doc, "{\"projects\":{},\"projects\":{\"a\":1}}"),
        Err(CoreError::SyntaxError { .. })
    ));
    // Duplicated key nested inside an object value.
    assert!(validate_draft(&doc, "{\"projects\":{\"a\":1,\"a\":2}}").is_err());
    // Duplicates inside arrays of objects are caught too.
    assert!(validate_draft(&doc, "{\"list\":[{\"x\":1,\"x\":2}]}").is_err());
    // Escaped key that decodes to a duplicate.
    assert!(validate_draft(&doc, "{\"a\":1,\"\\u0061\":2}").is_err());
    // Braces inside strings do not confuse the scanner.
    assert!(validate_draft(&doc, "{\"theme\":\"}{[\",\"projects\":{}}").is_ok());
    // A surrogate pair in a value decodes to its scalar (😀) and is valid.
    assert!(validate_draft(&doc, "{\"theme\":\"\\ud83d\\ude00\",\"projects\":{}}").is_ok());
    // The same pair as an escaped duplicate key is rejected as a duplicate
    // of the literal emoji key.
    assert!(
        validate_draft(
            &doc,
            "{\"\u{1f600}\":1,\"\\ud83d\\ude00\":2,\"projects\":{}}"
        )
        .is_err()
    );
    let nested = RemoteConfigDocument {
        entry: entry(RemoteConfigId::ClaudeNested),
        ..claude_home_doc("{\"projects\":{}}")
    };
    assert!(validate_draft(&nested, "{\"projects\":{},\"projects\":{}}").is_err());
}

#[test]
fn base64_decoder_handles_padding_and_rejects_invalid_input() {
    assert_eq!(decode_base64("").unwrap(), b"");
    assert_eq!(decode_base64("YQ==").unwrap(), b"a");
    assert_eq!(decode_base64("YWI=").unwrap(), b"ab");
    assert_eq!(decode_base64("YWJj").unwrap(), b"abc");
    assert_eq!(decode_base64("aGVsbG8gd29ybGQ=").unwrap(), b"hello world");
    assert!(decode_base64("abc").is_err());
    assert!(decode_base64("!!!!").is_err());
    assert!(decode_base64("YQ=a").is_err());
}

#[test]
fn base64_roundtrips_arbitrary_bytes() {
    for sample in [b"".as_slice(), b"a", b"ab", b"abc", b"\x00\xff\x80hello!"] {
        let encoded = encode_base64(sample);
        assert_eq!(decode_base64(&encoded).unwrap(), sample);
    }
}

#[test]
fn remote_root_path_validation_and_resolution() {
    assert_eq!(
        resolve_expected_root("/home/alice", "~").unwrap(),
        PathBuf::from("/home/alice")
    );
    assert_eq!(
        resolve_expected_root("/home/alice", "~/agents-lib").unwrap(),
        PathBuf::from("/home/alice/agents-lib")
    );
    assert_eq!(
        resolve_expected_root("/home/alice", "agents-lib/v2").unwrap(),
        PathBuf::from("/home/alice/agents-lib/v2")
    );
    assert_eq!(
        resolve_expected_root("/home/alice", "/opt/shared/library").unwrap(),
        PathBuf::from("/opt/shared/library")
    );
    for bad in [
        "",
        "   ",
        "../escape",
        "~/../escape",
        "a/./b",
        "~bob/lib",
        "lib\0x",
        "lib\\sub",
    ] {
        assert!(
            validate_remote_root_path(bad).is_err(),
            "expected rejection for {bad:?}"
        );
    }
}

#[test]
fn library_rel_path_enforces_strict_allowlist() {
    assert!(!validate_library_rel_path("mcps/github.json").unwrap());
    assert!(!validate_library_rel_path("rules/coding.md").unwrap());
    assert!(!validate_library_rel_path("settings/base.json").unwrap());
    assert!(!validate_library_rel_path("settings/claude-code/main.json").unwrap());
    assert!(!validate_library_rel_path("settings/codex/main.toml").unwrap());
    assert!(validate_library_rel_path("skills/deploy_v1/SKILL.md").unwrap());

    for bad in [
        "",
        "sync-state.json",
        "index.json",
        "/mcps/github.json",
        "mcps/../secret.json",
        "mcps/.json",
        "mcps/sub/a.json",
        "mcps/a.txt",
        "rules/a.json",
        "settings/unknown-agent/a.json",
        "skills/deploy/other.md",
        "skills/deploy",
        "skills/../SKILL.md",
        "rules/a\\b.md",
        "rules/a\0.md",
    ] {
        assert!(
            validate_library_rel_path(bad).is_err(),
            "expected rejection for {bad:?}"
        );
    }
}

#[test]
fn sync_target_paths_and_slug_validation() {
    assert!(validate_sync_target_args(ConfigCategory::Skills, "").is_err());
    assert!(validate_sync_target_args(ConfigCategory::Skills, "../evil").is_err());
    assert!(validate_sync_target_args(ConfigCategory::Skills, "bad.slug").is_err());
    assert!(validate_sync_target_args(ConfigCategory::Skills, "good_slug-1").is_ok());
    assert!(validate_sync_target_args(ConfigCategory::Mcps, "").is_ok());
    assert!(validate_sync_target_args(ConfigCategory::Mcps, "../bad").is_err());

    assert_eq!(
        allowed_sync_target_paths("/home/u", AgentKind::ClaudeCode, ConfigCategory::Mcps, "")
            .unwrap(),
        vec![PathBuf::from("/home/u/.claude.json")]
    );
    assert_eq!(
        allowed_sync_target_paths("/home/u", AgentKind::Codex, ConfigCategory::Settings, "")
            .unwrap(),
        vec![PathBuf::from("/home/u/.codex/config.toml")]
    );
    assert_eq!(
        allowed_sync_target_paths(
            "/home/u",
            AgentKind::Antigravity,
            ConfigCategory::Settings,
            ""
        )
        .unwrap(),
        vec![
            PathBuf::from("/home/u/.gemini/config/config.json"),
            PathBuf::from("/home/u/.gemini/settings.json"),
        ]
    );
    assert_eq!(
        allowed_sync_target_paths(
            "/home/u",
            AgentKind::Antigravity,
            ConfigCategory::Skills,
            "design"
        )
        .unwrap(),
        vec![PathBuf::from(
            "/home/u/.gemini/config/skills/design/SKILL.md"
        )]
    );
}

#[test]
fn parse_library_source_list_and_reject_mismatched_roots() {
    let payload = serde_json::json!({
        "root": "/home/u/lib",
        "index": [{"id": "mcps--gh", "category": "mcps", "name": "GitHub"}],
        "items": [
            {
                "id_hint": "mcps--gh",
                "category": "mcps",
                "agent": null,
                "name": "GitHub",
                "rel_path": "mcps/gh.json",
                "path": "/home/u/lib/mcps/gh.json",
                "content": "{\"mcpServers\":{}}",
                "aux_files": []
            },
            {
                "id_hint": "skills--deploy",
                "category": "skills",
                "agent": null,
                "name": "deploy",
                "rel_path": "skills/deploy/SKILL.md",
                "path": "/home/u/lib/skills/deploy/SKILL.md",
                "content": "# Deploy",
                "aux_files": [{"relative_path": "scripts/run.sh", "content_base64": "IyEvYmluL3NoCg=="}]
            }
        ]
    });
    let entries = parse_library_source_list_response(payload, "/home/u", "~/lib").unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].id_hint, "mcps--gh");
    assert_eq!(entries[0].name, "GitHub");
    assert_eq!(entries[1].aux_files[0].relative_path, "scripts/run.sh");
    assert_eq!(entries[1].aux_files[0].bytes, b"#!/bin/sh\n");

    let bad_root = serde_json::json!({
        "root": "/etc",
        "items": [],
        "index": []
    });
    assert!(matches!(
        parse_library_source_list_response(bad_root, "/home/u", "~/lib"),
        Err(CoreError::RemoteDestinationChanged)
    ));

    let bad_aux = serde_json::json!({
        "root": "/home/u/lib",
        "items": [{
            "id_hint": "skills--deploy",
            "category": "skills",
            "agent": null,
            "name": "deploy",
            "rel_path": "skills/deploy/SKILL.md",
            "path": "/home/u/lib/skills/deploy/SKILL.md",
            "content": "# Deploy",
            "aux_files": [{"relative_path": "../escape", "content_base64": "YQ=="}]
        }]
    });
    assert!(matches!(
        parse_library_source_list_response(bad_aux, "/home/u", "~/lib"),
        Err(CoreError::RemoteDestinationChanged)
    ));
}

#[test]
fn parse_sync_target_snapshot_validates_hash_and_allowlist() {
    let content = "{\"theme\":\"dark\"}";
    let sha = hash(content.as_bytes());
    let ok_payload = serde_json::json!({
        "exists": true,
        "path": "/home/u/.gemini/settings.json",
        "content": content,
        "sha256": sha,
        "fingerprint": sha,
        "aux_files": []
    });
    let snap = parse_sync_target_snapshot_response(
        ok_payload,
        "/home/u",
        AgentKind::Antigravity,
        ConfigCategory::Settings,
        "",
    )
    .unwrap();
    assert!(snap.exists);
    assert_eq!(snap.path, "/home/u/.gemini/settings.json");
    assert_eq!(snap.sha256.as_deref(), Some(sha.as_str()));

    let bad_path = serde_json::json!({
        "exists": false,
        "path": "/home/u/.ssh/authorized_keys",
        "content": null,
        "sha256": null,
        "fingerprint": null,
        "aux_files": []
    });
    assert!(matches!(
        parse_sync_target_snapshot_response(
            bad_path,
            "/home/u",
            AgentKind::ClaudeCode,
            ConfigCategory::Settings,
            ""
        ),
        Err(CoreError::RemoteDestinationChanged)
    ));

    let bad_sha = serde_json::json!({
        "exists": true,
        "path": "/home/u/.claude/settings.json",
        "content": content,
        "sha256": "0000",
        "fingerprint": "0000",
        "aux_files": []
    });
    assert!(
        parse_sync_target_snapshot_response(
            bad_sha,
            "/home/u",
            AgentKind::ClaudeCode,
            ConfigCategory::Settings,
            ""
        )
        .is_err()
    );
}

#[cfg(target_os = "linux")]
#[test]
fn python_remote_config_syntax_and_operations_in_tempdir() {
    use std::os::unix::fs::symlink;
    use std::process::Command;

    let py_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/remote_config.py");
    let compile = Command::new("/usr/bin/python3")
        .args(["-m", "py_compile"])
        .arg(&py_path)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "py_compile failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );

    let tmp = tempfile::tempdir().unwrap();
    let fake_home = tmp.path().join("home");
    let abs_root = tmp.path().join("abs-lib");
    std::fs::create_dir_all(&fake_home).unwrap();
    std::fs::create_dir_all(fake_home.join("sym-target")).unwrap();
    symlink(fake_home.join("sym-target"), fake_home.join("sym-dir")).unwrap();

    let py_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let driver = r##"
import base64, errno, hashlib, json, os, sys
import remote_config as rc

fake_home = sys.argv[1]
abs_root = sys.argv[2]
rc.home = fake_home

# 1. resolve_remote_root_parts
assert rc.resolve_remote_root_parts("~") == (fake_home, ())
assert rc.resolve_remote_root_parts("~/lib") == (fake_home, ("lib",))
assert rc.resolve_remote_root_parts("rel/lib") == (fake_home, ("rel", "lib"))
assert rc.resolve_remote_root_parts(abs_root) == ("/", tuple(abs_root.strip("/").split("/")))
for bad in [123, "", "  ", "../x", "~/../x", "a\\b", "a\0b", "~other/x", "./x"]:
    try:
        rc.resolve_remote_root_parts(bad)
        raise AssertionError(f"expected ValueError for {bad!r}")
    except ValueError:
        pass

# 2. Symlink refusal in open_dir_chain_abs
try:
    rc.open_dir_chain_abs(fake_home, ("sym-dir", "child"), create=True)
    raise AssertionError("expected ELOOP/ENOTDIR on symlink")
except OSError as e:
    assert e.errno in (errno.ELOOP, errno.ENOTDIR), e

# 3. Missing library root returns empty
empty_res = rc.library_source_list("~/missing-lib")
assert empty_res == {"root": os.path.join(fake_home, "missing-lib"), "items": [], "index": []}, empty_res

# 4. Write, list, and delete in configurable absolute root
w1 = rc.library_source_write(abs_root, "mcps/gh.json", '{"mcpServers":{}}')
assert w1["path"] == os.path.join(abs_root, "mcps", "gh.json")
assert w1["sha256"] == hashlib.sha256(b'{"mcpServers":{}}').hexdigest()

w2 = rc.library_source_write(abs_root, "settings/codex/default.toml", 'model = "gpt-5"\n')
assert w2["path"] == os.path.join(abs_root, "settings", "codex", "default.toml")

aux = [{"relative_path": "scripts/run.sh", "content_base64": base64.b64encode(b"echo ok\n").decode("ascii"), "executable": False}]
w3 = rc.library_source_write(abs_root, "skills/deploy/SKILL.md", "# Deploy", aux)
assert w3["path"] == os.path.join(abs_root, "skills", "deploy", "SKILL.md")

# Disallow sync-state.json and index.json writes
for bad_rel in ["sync-state.json", "index.json", "mcps/../x.json"]:
    try:
        rc.library_source_write(abs_root, bad_rel, "{}")
        raise AssertionError(f"expected rejection for {bad_rel}")
    except ValueError:
        pass

# Write read-only index.json on disk to test enrichment
with open(os.path.join(abs_root, "index.json"), "w") as f:
    json.dump([{"id": "mcps--gh", "category": "mcps", "name": "GitHub", "sourcePath": "/local/mcps/gh.json"}], f)

listed = rc.library_source_list(abs_root)
assert listed["root"] == abs_root
assert len(listed["index"]) == 1
assert [i["rel_path"] for i in listed["items"]] == [
    "mcps/gh.json",
    "settings/codex/default.toml",
    "skills/deploy/SKILL.md",
]
assert listed["items"][0]["name"] == "GitHub"
assert listed["items"][1]["agent"] == "codex"
assert listed["items"][2]["aux_files"] == aux

# Delete skill folder and file
assert rc.library_source_delete(abs_root, "skills/deploy/SKILL.md") == {"deleted": True}
assert not os.path.exists(os.path.join(abs_root, "skills", "deploy"))
assert rc.library_source_delete(abs_root, "skills/deploy/SKILL.md") == {"deleted": False}
assert rc.library_source_delete(abs_root, "mcps/gh.json") == {"deleted": True}

# 5. Sync target read/write + conflict + Antigravity settings fallback + skill fingerprint
miss = rc.read_sync_target("claude-code", "settings")
assert miss["exists"] is False and miss["content"] is None and miss["sha256"] is None
assert miss["path"] == os.path.join(fake_home, ".claude", "settings.json")

# Conflict when expected_sha256 provided for missing target
assert rc.write_sync_target("claude-code", "settings", None, "deadbeef", "{}") == {"error": "conflict"}

ws = rc.write_sync_target("claude-code", "settings", None, None, '{"theme":"dark"}')
assert ws["path"] == os.path.join(fake_home, ".claude", "settings.json")
assert rc.write_sync_target("claude-code", "settings", None, None, '{"theme":"light"}') == {"error": "conflict"}
assert rc.write_sync_target("claude-code", "settings", None, "wrong", '{"theme":"light"}') == {"error": "conflict"}
ws2 = rc.write_sync_target("claude-code", "settings", None, ws["sha256"], '{"theme":"light"}')
assert ws2["sha256"] == hashlib.sha256(b'{"theme":"light"}').hexdigest()

# Antigravity settings fallback (.gemini/settings.json when config/config.json missing)
os.makedirs(os.path.join(fake_home, ".gemini"), exist_ok=True)
with open(os.path.join(fake_home, ".gemini", "settings.json"), "w") as f:
    f.write('{"legacy":true}')
ag = rc.read_sync_target("antigravity", "settings")
assert ag["exists"] is True and ag["path"] == os.path.join(fake_home, ".gemini", "settings.json")

# Skill sync target + fingerprint matching Rust fingerprint_path
sk_aux = [{"relative_path": "ref/doc.txt", "content_base64": base64.b64encode(b"doc").decode("ascii"), "executable": False}]
wsk = rc.write_sync_target("codex", "skills", "review", None, "# Review", sk_aux)
rsk = rc.read_sync_target("codex", "skills", "review")
assert rsk["exists"] is True
assert rsk["sha256"] == wsk["sha256"]
assert rsk["fingerprint"] == wsk["fingerprint"]
assert rsk["aux_files"] == sk_aux

# Verify deterministic fingerprint matches Rust fingerprint_path order (sorted: SKILL.md, ref -> doc.txt)
h = hashlib.sha256()
h.update(b"SKILL.md"); h.update(b"# Review")
h.update(b"ref"); h.update(b"doc.txt"); h.update(b"doc")
assert rsk["fingerprint"] == h.hexdigest()

# 6. Orphan sweep on load/save + save() preserves target mode, leaves no temp
import stat as _stat, time as _time
claude_dir = os.path.join(fake_home, ".claude")
os.makedirs(claude_dir, exist_ok=True)
target = os.path.join(claude_dir, "settings.json")
with open(target, "w") as f: f.write('{}')
os.chmod(target, 0o640)
orphan_old = os.path.join(claude_dir, ".agents-manager-oldorphan")
with open(orphan_old, "w") as f: f.write("stale draft")
old = _time.time() - 7200
os.utime(orphan_old, (old, old))
orphan_new = os.path.join(claude_dir, ".agents-manager-freshorphan")
with open(orphan_new, "w") as f: f.write("in-flight draft")
loaded = rc.load((".claude", "settings.json"))
assert not os.path.exists(orphan_old), "stale orphan must be swept on load"
assert os.path.exists(orphan_new), "fresh orphan must be kept on load"
saved = rc.save((".claude", "settings.json"), loaded, '{"theme":"dark"}')
assert saved["sha256"] == hashlib.sha256(b'{"theme":"dark"}').hexdigest(), saved
assert _stat.S_IMODE(os.stat(target).st_mode) == 0o640
leftovers = [n for n in os.listdir(claude_dir) if n.startswith(".agents-manager-") and n != ".agents-manager-freshorphan"]
assert leftovers == [], f"save left temporaries behind: {leftovers}"
os.unlink(orphan_new)
"##;

    let output = Command::new("/usr/bin/python3")
        .arg("-c")
        .arg(driver)
        .arg(&fake_home)
        .arg(&abs_root)
        .env("PYTHONPATH", &py_dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "python driver failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
