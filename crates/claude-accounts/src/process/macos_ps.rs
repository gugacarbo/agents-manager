use super::ProcKind;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
pub(super) struct MacosDesktopProc {
    pub(super) pid: i32,
    pub(super) exe: PathBuf,
    pub(super) kind: ProcKind,
}

#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn classify_macos_comm(comm: &str) -> Option<ProcKind> {
    if comm == "Claude" || comm.ends_with("/Claude.app/Contents/MacOS/Claude") {
        return Some(ProcKind::Main);
    }
    if comm.contains("/Claude.app/Contents/Frameworks/Claude Helper")
        || comm == "Claude Helper"
        || comm.starts_with("Claude Helper (")
    {
        return Some(ProcKind::Helper);
    }
    None
}

#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
pub(super) fn parse_macos_ps_output(
    ps_output: &str,
    current_uid: u32,
    own_pid: u32,
) -> Vec<MacosDesktopProc> {
    let mut procs = Vec::new();
    for line in ps_output.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        let Some((pid_str, rest)) = trimmed.split_once(char::is_whitespace) else {
            continue;
        };
        let rest = rest.trim_start();
        let Some((uid_str, comm_raw)) = rest.split_once(char::is_whitespace) else {
            continue;
        };
        let Ok(pid_u32) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid_u32 == own_pid {
            continue;
        }
        let Ok(pid) = i32::try_from(pid_u32) else {
            continue;
        };
        let Ok(uid) = uid_str.parse::<u32>() else {
            continue;
        };
        if uid != current_uid {
            continue;
        }
        let comm = comm_raw.trim();
        let Some(kind) = classify_macos_comm(comm) else {
            continue;
        };
        procs.push(MacosDesktopProc {
            pid,
            exe: PathBuf::from(comm),
            kind,
        });
    }
    procs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_macos_ps_output_identifies_claude_desktop_and_ignores_unrelated() {
        let sample = "\
  101   501 /Applications/Claude.app/Contents/MacOS/Claude
  102   501 /Applications/Claude.app/Contents/Frameworks/Claude Helper.app/Contents/MacOS/Claude Helper
  103   501 /Applications/Claude.app/Contents/Frameworks/Claude Helper (Renderer).app/Contents/MacOS/Claude Helper (Renderer)
  104   501 Claude
  105   501 /Users/alice/Applications/Claude.app/Contents/MacOS/Claude
  106   501 /Users/alice/.local/bin/claude-code
  107   501 /usr/local/bin/claude
  108   501 /Applications/Agents Manager.app/Contents/MacOS/agents-manager
  109   502 /Applications/Claude.app/Contents/MacOS/Claude
  999   501 /Applications/Claude.app/Contents/MacOS/Claude
  bad line
";
        let procs = parse_macos_ps_output(sample, 501, 999);
        assert_eq!(
            procs,
            vec![
                MacosDesktopProc {
                    pid: 101,
                    exe: PathBuf::from("/Applications/Claude.app/Contents/MacOS/Claude"),
                    kind: ProcKind::Main,
                },
                MacosDesktopProc {
                    pid: 102,
                    exe: PathBuf::from(
                        "/Applications/Claude.app/Contents/Frameworks/Claude Helper.app/Contents/MacOS/Claude Helper"
                    ),
                    kind: ProcKind::Helper,
                },
                MacosDesktopProc {
                    pid: 103,
                    exe: PathBuf::from(
                        "/Applications/Claude.app/Contents/Frameworks/Claude Helper (Renderer).app/Contents/MacOS/Claude Helper (Renderer)"
                    ),
                    kind: ProcKind::Helper,
                },
                MacosDesktopProc {
                    pid: 104,
                    exe: PathBuf::from("Claude"),
                    kind: ProcKind::Main,
                },
                MacosDesktopProc {
                    pid: 105,
                    exe: PathBuf::from(
                        "/Users/alice/Applications/Claude.app/Contents/MacOS/Claude"
                    ),
                    kind: ProcKind::Main,
                },
            ]
        );
    }
}
