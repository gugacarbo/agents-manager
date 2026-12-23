#![allow(clippy::unwrap_used)]
//! The local fingerprint of a skill must match the one of the files that travel.

use agents_manager_core::library::{
    ImportSkillFile, skill_dir_fingerprint, skill_payload_fingerprint,
};
use std::fs;

#[test]
fn empty_directories_do_not_change_the_fingerprint() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("empty/nested")).unwrap();
    fs::create_dir_all(dir.path().join("sub")).unwrap();
    fs::write(dir.path().join("SKILL.md"), "# Foo").unwrap();
    fs::write(dir.path().join("sub/a"), "1").unwrap();
    let sent = skill_payload_fingerprint(
        "# Foo",
        &[ImportSkillFile {
            relative_path: "sub/a".into(),
            bytes: b"1".to_vec(),
        }],
    );
    assert_eq!(skill_dir_fingerprint(dir.path()).unwrap(), sent);
}
