//! Running the discovery script on a host through hardened, non-interactive `ssh`.

use agents_manager_core::host_command::HostCommandExt;
use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const MAX_SSH_STDOUT_BYTES: u64 = 16 * 1024 * 1024;

/// Injectable SSH remote execution interface for testing.
pub trait SshRunner: Send + Sync {
    fn run_python(&self, host: &str, stdin: &str, timeout: Duration) -> io::Result<Vec<u8>>;
}

/// Validates an SSH host specification and rejects option-like or control-character values.
pub fn is_valid_ssh_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 255
        && !host.starts_with('-')
        && host.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'.' | b'_' | b'-' | b'@' | b':' | b'[' | b']' | b'%')
        })
}

fn ssh_command_args(host: &str) -> [&str; 17] {
    [
        "-T",
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=10",
        "-o",
        "ForwardAgent=no",
        "-o",
        "ClearAllForwardings=yes",
        "-o",
        "PermitLocalCommand=no",
        "-o",
        "StrictHostKeyChecking=yes",
        "--",
        host,
        "python3",
        "-",
    ]
}

/// Non-interactive OpenSSH runner using strict `ssh` options and `python3 -`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemSshRunner;

impl SshRunner for SystemSshRunner {
    fn run_python(&self, host: &str, stdin: &str, timeout: Duration) -> io::Result<Vec<u8>> {
        if !is_valid_ssh_host(host) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid ssh host",
            ));
        }
        let mut child = Command::new("ssh")
            .host_env()
            .args(ssh_command_args(host))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;

        let mut child_stdin = child.stdin.take();
        let mut child_stdout = child.stdout.take();

        thread::scope(|scope| {
            let writer = scope.spawn(move || {
                if let Some(mut stream) = child_stdin.take() {
                    let _ = stream.write_all(stdin.as_bytes());
                }
            });
            let reader = scope.spawn(move || -> io::Result<Vec<u8>> {
                let mut out = Vec::new();
                if let Some(stream) = child_stdout.take() {
                    stream
                        .take(MAX_SSH_STDOUT_BYTES + 1)
                        .read_to_end(&mut out)?;
                    if out.len() as u64 > MAX_SSH_STDOUT_BYTES {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "ssh output exceeds limit",
                        ));
                    }
                }
                Ok(out)
            });

            let deadline = Instant::now() + timeout;
            let status = loop {
                if let Some(status) = child.try_wait()? {
                    break status;
                }
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "ssh timed out"));
                }
                thread::sleep(Duration::from_millis(25));
            };

            let _ = writer.join();
            let output = reader
                .join()
                .map_err(|_| io::Error::other("ssh reader panicked"))??;
            if !status.success() {
                return Err(io::Error::other("ssh command failed"));
            }
            Ok(output)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_host_validation_and_args_are_hardened() {
        assert!(is_valid_ssh_host("devbox"));
        assert!(is_valid_ssh_host("user@host.example.com"));
        assert!(is_valid_ssh_host("[::1]:2222"));
        assert!(is_valid_ssh_host("fe80::1%eth0"));

        assert!(!is_valid_ssh_host(""));
        assert!(!is_valid_ssh_host("-oProxyCommand=id"));
        assert!(!is_valid_ssh_host("bad host"));
        assert!(!is_valid_ssh_host("bad\nhost"));
        assert!(!is_valid_ssh_host("bad;id"));
        assert!(!is_valid_ssh_host(&"a".repeat(256)));

        let args = ssh_command_args("devbox");
        assert_eq!(
            args,
            [
                "-T",
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=10",
                "-o",
                "ForwardAgent=no",
                "-o",
                "ClearAllForwardings=yes",
                "-o",
                "PermitLocalCommand=no",
                "-o",
                "StrictHostKeyChecking=yes",
                "--",
                "devbox",
                "python3",
                "-",
            ]
        );

        let runner = SystemSshRunner;
        for bad in ["", "-oProxyCommand=id", "bad host", "bad\nhost"] {
            let Err(err) = runner.run_python(bad, "", Duration::from_secs(1)) else {
                panic!("invalid host {bad:?} must be rejected");
            };
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        }
    }
}
