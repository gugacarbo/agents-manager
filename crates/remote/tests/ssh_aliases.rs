#![allow(clippy::unwrap_used)]

use agents_manager_remote::ssh_aliases::discover_aliases_from;
use std::fs;

#[test]
fn discovers_literal_unique_aliases_from_includes_without_reading_other_directives() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let ssh = home.join(".ssh");
    fs::create_dir_all(ssh.join("hosts")).unwrap();
    fs::write(ssh.join("config"), "Host work prod *.example !skip\n  HostName hidden.example\nInclude hosts/*.conf\nHost work\n").unwrap();
    fs::write(
        ssh.join("hosts/a.conf"),
        "Host staging\nInclude ~/.ssh/config\n",
    )
    .unwrap();
    // Hermetic: no system config, so the expectation is exact.
    assert_eq!(
        discover_aliases_from(home, None).unwrap().0,
        vec!["prod", "staging", "work"]
    );
}

#[test]
fn missing_configuration_returns_an_empty_list() {
    let temp = tempfile::tempdir().unwrap();
    assert!(
        discover_aliases_from(temp.path(), None)
            .unwrap()
            .0
            .is_empty()
    );
}

#[test]
fn unreadable_configuration_reports_an_error() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join(".ssh/config")).unwrap();
    assert!(discover_aliases_from(temp.path(), None).is_err());
}

#[test]
fn reads_quoted_include_paths_with_spaces() {
    let temp = tempfile::tempdir().unwrap();
    let ssh = temp.path().join(".ssh");
    fs::create_dir_all(ssh.join("host configs")).unwrap();
    fs::write(ssh.join("config"), "Include \"host configs/*.conf\"\n").unwrap();
    fs::write(ssh.join("host configs/test.conf"), "Host quoted\n").unwrap();
    assert_eq!(
        discover_aliases_from(temp.path(), None).unwrap().0,
        vec!["quoted"]
    );
}
