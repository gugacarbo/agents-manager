use super::*;

#[test]
fn command_runner_captures_output_and_stdin() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "cat"]);
    let output =
        run_command_with_timeout(&mut command, Some(b"hello\n"), true, Duration::from_secs(2))
            .expect("command completes before timeout");
    assert!(output.status.success());
    assert_eq!(output.stdout, b"hello\n");
}

#[test]
fn command_runner_times_out_hanging_process() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "sleep 30"]);
    let started = Instant::now();
    let result = run_command_with_timeout(&mut command, None, true, Duration::from_millis(100));
    assert_eq!(result.expect_err("command times out"), RunError::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn linux_lookup_output_handles_absence_trims_newlines_and_rejects_oversized() {
    assert_eq!(parse_linux_lookup_output(Some(1), b"", b"").unwrap(), None);
    assert!(parse_linux_lookup_output(Some(1), b"", b"locked").is_err());
    assert_eq!(
        parse_linux_lookup_output(Some(0), b"secret-key\r\n", b"").unwrap(),
        Some("secret-key".to_owned())
    );
    assert_eq!(
        parse_linux_lookup_output(Some(0), b"\n", b"").unwrap(),
        None
    );
    assert!(parse_linux_lookup_output(Some(0), &[0xff, 0xfe], b"").is_err());
    let oversized = vec![b'a'; MAX_SECRET_BYTES + 1];
    assert!(parse_linux_lookup_output(Some(0), &oversized, b"").is_err());
}

#[test]
fn linux_clear_output_requires_verification_only_on_empty_exit_1() {
    assert_eq!(
        classify_linux_clear_output(Some(0), b"", b""),
        LinuxClearOutcome::Removed
    );
    assert_eq!(
        classify_linux_clear_output(Some(1), b"", b""),
        LinuxClearOutcome::VerifyAbsence
    );
    assert_eq!(
        classify_linux_clear_output(Some(1), b"", b"dbus error"),
        LinuxClearOutcome::Error
    );
    assert_eq!(
        classify_linux_clear_output(Some(2), b"", b""),
        LinuxClearOutcome::Error
    );
    assert_eq!(
        classify_linux_clear_output(None, b"", b""),
        LinuxClearOutcome::Error
    );
}

#[test]
fn macos_lookup_and_remove_handle_item_not_found_44() {
    assert_eq!(parse_macos_lookup_output(Some(44), b"").unwrap(), None);
    assert_eq!(
        parse_macos_lookup_output(Some(0), b"sk-test\n").unwrap(),
        Some("sk-test".to_owned())
    );
    assert_eq!(parse_macos_lookup_output(Some(0), b"\r\n").unwrap(), None);
    assert!(parse_macos_lookup_output(Some(36), b"").is_err());
    let oversized = vec![b'a'; MAX_SECRET_BYTES + 1];
    assert!(parse_macos_lookup_output(Some(0), &oversized).is_err());

    assert!(parse_macos_remove_status(Some(0)).is_ok());
    assert!(parse_macos_remove_status(Some(44)).is_ok());
    assert!(parse_macos_remove_status(Some(1)).is_err());
    assert!(parse_macos_remove_status(None).is_err());
}

#[test]
fn macos_interactive_add_command_quotes_and_escapes_safely() {
    let cmd = format_macos_security_add_command(
        "agents-manager-openrouter",
        "acct-1",
        "OpenRouter API key",
        r#"sk-"quote"\slash $HOME; rm -rf /"#,
    )
    .expect("valid interactive args");
    assert_eq!(
        cmd,
        "add-generic-password -U -s \"agents-manager-openrouter\" -a \"acct-1\" -l \"OpenRouter API key\" -w \"sk-\\\"quote\\\"\\\\slash $HOME; rm -rf /\"\n"
    );
}

#[test]
fn macos_interactive_add_command_rejects_control_characters() {
    assert!(format_macos_security_add_command("app", "acct", "label", "line1\nline2").is_err());
    assert!(format_macos_security_add_command("app", "acct", "label", "line1\rline2").is_err());
    assert!(format_macos_security_add_command("app", "acct", "label", "part1\0part2").is_err());
    assert!(format_macos_security_add_command("app\n", "acct", "label", "secret").is_err());
    assert!(format_macos_security_add_command("app", "acct\0", "label", "secret").is_err());
    assert!(format_macos_security_add_command("app", "acct", "bad\rlabel", "secret").is_err());
}
