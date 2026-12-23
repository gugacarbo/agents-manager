#![allow(clippy::unwrap_used)]
//! Runs `remote_config_ops.py`, which executes the remote script against temp directories.

#[cfg(target_os = "linux")]
#[test]
fn remote_script_destructive_operations() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = std::process::Command::new("/usr/bin/python3")
        .arg(root.join("tests/remote_config_ops.py"))
        .env("PYTHONPATH", root.join("src"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env(
            "AGENTS_MANAGER_MANIFEST",
            agents_manager_adapters::manifest::global_manifest_json(),
        )
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
