#![allow(clippy::unwrap_used)]
//! `mark_executable` must never change a file outside the skill directory.

#[cfg(unix)]
#[test]
fn symlinks_on_the_way_are_refused() {
    use agents_manager_remote::remote_config::mark_executable;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    let dir = tempfile::tempdir().unwrap();
    let skill = dir.path().join("skill");
    let outside = dir.path().join("outside");
    fs::create_dir_all(&skill).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let target = outside.join("run.sh");
    fs::write(&target, "x").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
    symlink(&target, skill.join("run.sh")).unwrap();
    symlink(&outside, skill.join("bin")).unwrap();
    let inside = skill.join("own.sh");
    fs::write(&inside, "x").unwrap();
    fs::set_permissions(&inside, fs::Permissions::from_mode(0o600)).unwrap();
    mark_executable(&skill, &["own.sh".to_owned()]).unwrap();
    assert_eq!(
        fs::metadata(&inside).unwrap().permissions().mode() & 0o777,
        0o700
    );

    for relative in ["run.sh", "bin/run.sh"] {
        assert!(mark_executable(&skill, &[relative.to_owned()]).is_err());
        let mode = fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{relative}");
    }
}
