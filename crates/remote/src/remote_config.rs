use agents_manager_core::{
    domain::{RemoteConfigDocument, RemoteConfigId},
    error::CoreError,
};
/// Minimal JSON scanner rejecting duplicate keys in any object. `serde_json`
/// silently keeps the last duplicate, while the remote Python writer stores
/// the raw text — a duplicated `"projects"` key must not slip through.
fn reject_duplicate_json_keys(content: &str) -> Result<(), CoreError> {
    struct Scanner<'a> {
        chars: std::iter::Peekable<std::str::Chars<'a>>,
    }
    impl<'a> Scanner<'a> {
        fn skip_ws(&mut self) {
            while matches!(self.chars.peek(), Some(c) if c.is_whitespace()) {
                self.chars.next();
            }
        }
        fn parse_string(&mut self) -> Option<String> {
            if self.chars.next()? != '"' {
                return None;
            }
            let mut out = String::new();
            loop {
                match self.chars.next()? {
                    '"' => return Some(out),
                    '\\' => match self.chars.next()? {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        '/' => out.push('/'),
                        '\\' => out.push('\\'),
                        '"' => out.push('"'),
                        'u' => {
                            let read_hex4 =
                                |chars: &mut std::iter::Peekable<std::str::Chars<'a>>| {
                                    let mut code = 0u32;
                                    for _ in 0..4 {
                                        code = code * 16 + chars.next()?.to_digit(16)?;
                                    }
                                    Some(code)
                                };
                            let code = read_hex4(&mut self.chars)?;
                            if (0xD800..0xDC00).contains(&code) {
                                // High surrogate: valid JSON pairs it with a
                                // following \uDC00-\uDFFF escape; combine the
                                // pair into the scalar it encodes.
                                if self.chars.next()? != '\\' || self.chars.next()? != 'u' {
                                    return None;
                                }
                                let low = read_hex4(&mut self.chars)?;
                                if !(0xDC00..0xE000).contains(&low) {
                                    return None;
                                }
                                let scalar = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                out.push(char::from_u32(scalar)?);
                            } else if (0xDC00..0xE000).contains(&code) {
                                // Lone low surrogate: not a valid scalar.
                                return None;
                            } else {
                                out.push(char::from_u32(code)?);
                            }
                        }
                        _ => return None,
                    },
                    other => out.push(other),
                }
            }
        }
        fn parse_value(&mut self) -> Option<()> {
            self.skip_ws();
            match self.chars.peek()? {
                '{' => {
                    self.chars.next();
                    let mut keys = std::collections::HashSet::new();
                    self.skip_ws();
                    if self.chars.peek() == Some(&'}') {
                        self.chars.next();
                        return Some(());
                    }
                    loop {
                        self.skip_ws();
                        let key = self.parse_string()?;
                        if !keys.insert(key) {
                            return None;
                        }
                        self.skip_ws();
                        if self.chars.next()? != ':' {
                            return None;
                        }
                        self.parse_value()?;
                        self.skip_ws();
                        match self.chars.next()? {
                            ',' => continue,
                            '}' => return Some(()),
                            _ => return None,
                        }
                    }
                }
                '[' => {
                    self.chars.next();
                    self.skip_ws();
                    if self.chars.peek() == Some(&']') {
                        self.chars.next();
                        return Some(());
                    }
                    loop {
                        self.parse_value()?;
                        self.skip_ws();
                        match self.chars.next()? {
                            ',' => continue,
                            ']' => return Some(()),
                            _ => return None,
                        }
                    }
                }
                '"' => {
                    self.parse_string()?;
                    Some(())
                }
                _ => {
                    // Number / true / false / null: consume to a delimiter.
                    while matches!(self.chars.peek(), Some(c) if !c.is_whitespace() && !matches!(c, ',' | '}' | ']'))
                    {
                        self.chars.next();
                    }
                    Some(())
                }
            }
        }
    }
    let mut scanner = Scanner {
        chars: content.chars().peekable(),
    };
    // Content was already parsed successfully by serde_json before this runs;
    // a scanner failure here means malformed input, reported the same way.
    scanner.parse_value().ok_or_else(|| CoreError::SyntaxError {
        message: "Duplicate or malformed JSON keys in draft.".into(),
    })
}

pub fn validate_draft(doc: &RemoteConfigDocument, content: &str) -> Result<(), CoreError> {
    match doc.entry.format {
        agents_manager_core::domain::ConfigFormat::Json => {
            let value: serde_json::Value =
                serde_json::from_str(content).map_err(|e| CoreError::SyntaxError {
                    message: e.to_string(),
                })?;
            if matches!(
                doc.entry.id,
                RemoteConfigId::ClaudeHome | RemoteConfigId::ClaudeNested
            ) {
                // The protected-field comparison below is value-based
                // (last-duplicate-wins in serde); reject duplicate keys so
                // the textual remote write cannot disagree with it.
                reject_duplicate_json_keys(content)?;
            }
            if matches!(
                doc.entry.id,
                RemoteConfigId::ClaudeHome | RemoteConfigId::ClaudeNested
            ) {
                let old: serde_json::Value =
                    serde_json::from_str(&doc.content).map_err(|e| CoreError::SyntaxError {
                        message: e.to_string(),
                    })?;
                if old.get("projects") != value.get("projects") {
                    return Err(CoreError::ProtectedField);
                }
            }
        }
        agents_manager_core::domain::ConfigFormat::Toml => {
            content
                .parse::<toml::Table>()
                .map_err(|e| CoreError::SyntaxError {
                    message: e.to_string(),
                })?;
        }
        _ => {
            return Err(CoreError::PathNotAllowed {
                path: doc.path.clone(),
            });
        }
    }
    Ok(())
}

mod executable;
pub use executable::{executable_files, mark_executable};
mod library_write;
use crate::ssh::{self, SshTransport};
use agents_manager_core::{
    config::detect_secrets,
    domain::{
        AgentKind, ConfigCategory, ConfigFormat, RemoteConfigEntry, RemoteSaveResult,
        SshEnvironmentDraft, SshErrorKind,
    },
    library::ImportSkillFile,
};
pub use library_write::{
    RemoteIndexName, RemoteLibraryWrite, delete_remote_library_item, write_remote_library_item,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin},
    sync::mpsc::{self, Receiver},
    thread,
    time::Instant,
};
const SCRIPT: &str = include_str!("remote_config.py");
const MAX_OUTPUT: u64 = 8 * 1024 * 1024;
const INCOMPLETE_SKILL: &str = "The skill has files that cannot be transferred (links, or over the size or count limits). Nothing was changed.";
fn err(message: &str) -> CoreError {
    CoreError::SshError {
        kind: SshErrorKind::Protocol,
        message: message.into(),
    }
}
fn entry(id: RemoteConfigId) -> RemoteConfigEntry {
    let (agent, label, format) = match id {
        RemoteConfigId::ClaudeSettings => {
            (AgentKind::ClaudeCode, "Claude settings", ConfigFormat::Json)
        }
        RemoteConfigId::ClaudeHome => (
            AgentKind::ClaudeCode,
            "Claude configuration",
            ConfigFormat::Json,
        ),
        RemoteConfigId::ClaudeNested => (
            AgentKind::ClaudeCode,
            "Claude nested configuration",
            ConfigFormat::Json,
        ),
        RemoteConfigId::CodexConfig => {
            (AgentKind::Codex, "Codex configuration", ConfigFormat::Toml)
        }
    };
    RemoteConfigEntry {
        id,
        agent,
        label: label.into(),
        format,
    }
}
fn key(id: RemoteConfigId) -> &'static str {
    match id {
        RemoteConfigId::ClaudeSettings => "claude-settings",
        RemoteConfigId::ClaudeHome => "claude-home",
        RemoteConfigId::ClaudeNested => "claude-nested",
        RemoteConfigId::CodexConfig => "codex-config",
    }
}
fn relative(id: RemoteConfigId) -> &'static str {
    match id {
        RemoteConfigId::ClaudeSettings => ".claude/settings.json",
        RemoteConfigId::ClaudeHome => ".claude.json",
        RemoteConfigId::ClaudeNested => ".claude/.claude.json",
        RemoteConfigId::CodexConfig => ".codex/config.toml",
    }
}
#[derive(Deserialize)]
struct Hello {
    host: String,
    user: String,
    home: String,
}
#[derive(Deserialize)]
struct RemoteFile {
    path: String,
    content: String,
    sha256: String,
    device: u64,
    inode: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    metadata_hash: String,
}
struct Session {
    child: Child,
    /// Lent to a writer thread while a request is uploaded.
    input: Option<ChildStdin>,
    output: Receiver<Vec<u8>>,
    deadline: Instant,
    timeout: std::time::Duration,
    host_key: String,
    hello: Hello,
    port: u16,
}
impl Drop for Session {
    fn drop(&mut self) {
        ssh::terminate(&mut self.child);
    }
}
/// Stops a session that never came up and explains why: the captured stderr
/// (auth failure, unknown host key, missing python3) wins over `fallback`.
fn fail_session_start(
    child: &mut std::process::Child,
    stderr_reader: thread::JoinHandle<String>,
    fallback: &str,
) -> CoreError {
    ssh::terminate(child);
    let captured = stderr_reader
        .join()
        .unwrap_or_default()
        .to_ascii_lowercase();
    ssh::classify_session_failure(&captured).unwrap_or_else(|| err(fallback))
}

impl Session {
    fn start(transport: &SshTransport, draft: &SshEnvironmentDraft) -> Result<Self, CoreError> {
        let port = transport.resolved_port(draft)?;
        // The script travels base64-encoded and is decoded by the remote
        // `/bin/sh`, so the login shell (fish, csh, ...) never parses its
        // quoting. Tools are absolute: the session PATH may be minimal.
        let remote = format!(
            "/bin/sh -c '/usr/bin/python3 -u -c \"$(printf %s {} | /usr/bin/base64 -d)\"'",
            encode_base64(SCRIPT.as_bytes())
        );
        let mut command = transport.remote_command(draft, &remote)?;
        let mut child = ssh::spawn_retrying_txtbusy(&mut command).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                CoreError::SshError {
                    kind: SshErrorKind::ClientUnavailable,
                    message: "OpenSSH client is unavailable.".into(),
                }
            } else {
                err("Could not start SSH.")
            }
        })?;
        let input = child
            .stdin
            .take()
            .ok_or_else(|| err("SSH input unavailable."))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| err("SSH output unavailable."))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| err("SSH identity output unavailable."))?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(std::io::Read::take(stdout, MAX_OUTPUT));
            loop {
                let mut line = Vec::new();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if tx.send(line).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let (key_tx, key_rx) = mpsc::channel();
        let stderr_reader = thread::spawn(move || {
            let mut reader = BufReader::new(std::io::Read::take(stderr, MAX_OUTPUT));
            let mut connected_port = None;
            let mut captured = String::new();
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        captured.push_str(&line);
                        if line.contains("Connecting to ")
                            && let Some((_, suffix)) = line.rsplit_once(" port ")
                        {
                            connected_port =
                                suffix.trim().trim_end_matches('.').parse::<u16>().ok();
                        }
                        if line.contains("Server host key:")
                            && let Some(k) =
                                line.split_whitespace().find(|s| s.starts_with("SHA256:"))
                        {
                            let _ = key_tx.send((k.to_owned(), connected_port));
                        }
                    }
                }
            }
            captured
        });
        let deadline = Instant::now() + transport.operation_timeout();
        let (host_key, connected_port) =
            match key_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(key) => key,
                Err(_) => {
                    return Err(fail_session_start(
                        &mut child,
                        stderr_reader,
                        "Unable to verify authenticated SSH host identity.",
                    ));
                }
            };
        if connected_port != Some(port) {
            ssh::terminate(&mut child);
            return Err(CoreError::RemoteDestinationChanged);
        }
        let line = match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => line,
            Err(_) => {
                return Err(fail_session_start(
                    &mut child,
                    stderr_reader,
                    "Remote SSH session did not start.",
                ));
            }
        };
        let hello: Hello = match serde_json::from_slice(&line) {
            Ok(hello) => hello,
            Err(_) => {
                ssh::terminate(&mut child);
                return Err(err("Invalid remote identity response."));
            }
        };
        if hello.user.is_empty() || hello.host.is_empty() || !Path::new(&hello.home).is_absolute() {
            ssh::terminate(&mut child);
            return Err(err("Invalid authenticated remote identity."));
        }
        Ok(Self {
            child,
            input: Some(input),
            output: rx,
            deadline,
            timeout: transport.operation_timeout(),
            host_key,
            hello,
            port,
        })
    }
    fn request(
        &mut self,
        request: &serde_json::Value,
        write: bool,
    ) -> Result<serde_json::Value, CoreError> {
        if write {
            // The write path gets its own full deadline from the moment the
            // request is sent (after the caller's snapshot/revalidation), so
            // a slow session start + snapshot cannot make the SSH client be
            // killed mid-rename and report a spurious RemoteUnconfirmed.
            self.deadline = Instant::now() + self.timeout;
        }
        let mut bytes = serde_json::to_vec(request)?;
        bytes.push(b'\n');
        if !self.upload(bytes) {
            return Err(if write {
                CoreError::RemoteUnconfirmed
            } else {
                err("Remote SSH request failed.")
            });
        }
        let line = self
            .output
            .recv_timeout(self.deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| {
                if write {
                    CoreError::RemoteUnconfirmed
                } else {
                    err("Remote SSH response unavailable.")
                }
            })?;
        let value: serde_json::Value = serde_json::from_slice(&line).map_err(|_| {
            if write {
                CoreError::RemoteUnconfirmed
            } else {
                err("Invalid remote SSH response.")
            }
        })?;
        if let Some(code) = value.get("error").and_then(serde_json::Value::as_str) {
            return Err(match code {
                "missing" if write => CoreError::ExternalConflict,
                "missing" => CoreError::NotFound {
                    target: "Remote configuration".into(),
                },
                "permission" => CoreError::PermissionDenied {
                    message: "Remote configuration is not accessible.".into(),
                },
                "disallowed" => CoreError::PathNotAllowed {
                    path: "Remote configuration".into(),
                },
                "conflict" => CoreError::ExternalConflict,
                "unconfirmed" => CoreError::RemoteUnconfirmed,
                "incomplete" => CoreError::IoError {
                    message: INCOMPLETE_SKILL.into(),
                },
                "encoding" => CoreError::IoError {
                    message: "Remote configuration is not UTF-8.".into(),
                },
                _ => CoreError::IoError {
                    message: "Remote operation failed safely.".into(),
                },
            });
        }
        Ok(value)
    }
    /// A pipe write has no timeout of its own, so it runs on a thread; on
    /// expiry the client is killed, which also releases that thread.
    fn upload(&mut self, bytes: Vec<u8>) -> bool {
        let Some(mut input) = self.input.take() else {
            return false;
        };
        let (done, finished) = mpsc::channel();
        thread::spawn(move || {
            let written = input.write_all(&bytes).and_then(|()| input.flush());
            let _ = done.send((input, written));
        });
        match finished.recv_timeout(self.deadline.saturating_duration_since(Instant::now())) {
            Ok((input, Ok(()))) => {
                self.input = Some(input);
                true
            }
            _ => {
                ssh::terminate(&mut self.child);
                false
            }
        }
    }
    fn read(&mut self, id: RemoteConfigId) -> Result<RemoteFile, CoreError> {
        let value = self.request(&serde_json::json!({"op":"read","id":key(id)}), false)?;
        let f: RemoteFile =
            serde_json::from_value(value).map_err(|_| err("Invalid remote file response."))?;
        let expected = Path::new(&self.hello.home).join(relative(id));
        if Path::new(&f.path) != expected {
            return Err(CoreError::RemoteDestinationChanged);
        }
        Ok(f)
    }
}
fn hash(s: &[u8]) -> String {
    format!("{:x}", Sha256::digest(s))
}
fn document(
    session: &Session,
    id: RemoteConfigId,
    file: RemoteFile,
) -> Result<RemoteConfigDocument, CoreError> {
    if hash(file.content.as_bytes()) != file.sha256 {
        return Err(err("Remote content hash did not match."));
    }
    let secret_spans = detect_secrets(&file.content);
    Ok(RemoteConfigDocument {
        entry: entry(id),
        host: session.hello.host.clone(),
        user: session.hello.user.clone(),
        port: session.port,
        path: file.path,
        content: file.content,
        sha256: file.sha256,
        secret_spans,
        host_key: session.host_key.clone(),
        device: file.device,
        inode: file.inode,
        mode: file.mode,
        uid: file.uid,
        gid: file.gid,
        metadata_hash: file.metadata_hash,
    })
}
pub fn list_files(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
) -> Result<Vec<RemoteConfigEntry>, CoreError> {
    let mut session = Session::start(transport, draft)?;
    let mut entries = Vec::new();
    for id in [
        RemoteConfigId::ClaudeSettings,
        RemoteConfigId::ClaudeHome,
        RemoteConfigId::ClaudeNested,
        RemoteConfigId::CodexConfig,
    ] {
        match session.read(id) {
            Ok(_) | Err(CoreError::PermissionDenied { .. }) => entries.push(entry(id)),
            Err(CoreError::NotFound { .. }) => (),
            Err(error) => return Err(error),
        }
    }
    Ok(entries)
}
pub fn read_config(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    id: RemoteConfigId,
) -> Result<RemoteConfigDocument, CoreError> {
    let mut session = Session::start(transport, draft)?;
    let file = session.read(id)?;
    document(&session, id, file)
}
fn same_file(doc: &RemoteConfigDocument, f: &RemoteFile) -> bool {
    doc.path == f.path
        && doc.sha256 == f.sha256
        && doc.device == f.device
        && doc.inode == f.inode
        && doc.mode == f.mode
        && doc.uid == f.uid
        && doc.gid == f.gid
        && doc.metadata_hash == f.metadata_hash
        && doc.content == f.content
}
fn snapshot(backups: &Path, doc: &RemoteConfigDocument) -> Result<PathBuf, CoreError> {
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(backups)?;
    #[cfg(unix)]
    fs::set_permissions(backups, fs::Permissions::from_mode(0o700))?;
    let prefix = hash(
        format!(
            "{}\0{}\0{}\0{}\0{}",
            doc.host_key, doc.host, doc.user, doc.port, doc.path
        )
        .as_bytes(),
    );
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| CoreError::IoError {
            message: e.to_string(),
        })?
        .as_nanos();
    let mut file = tempfile::Builder::new()
        .prefix(&format!("remote-{prefix}-{nanos:039}-"))
        .tempfile_in(backups)?;
    file.write_all(doc.content.as_bytes())?;
    file.as_file().sync_all()?;
    let (_, path) = file.keep().map_err(|e| CoreError::from(e.error))?;
    let mut snapshots = fs::read_dir(backups)?
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(&format!("remote-{prefix}-"))
        })
        .map(|e| e.path())
        .collect::<Vec<_>>();
    snapshots.sort();
    let excess = snapshots.len().saturating_sub(20);
    for old in snapshots.into_iter().take(excess) {
        fs::remove_file(old)?;
    }
    fs::File::open(backups)?.sync_all()?;
    Ok(path)
}
pub fn save_config(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    doc: &RemoteConfigDocument,
    content: &str,
    backups: &Path,
) -> Result<RemoteSaveResult, CoreError> {
    validate_draft(doc, content)?;
    if doc.entry != entry(doc.entry.id) || hash(doc.content.as_bytes()) != doc.sha256 {
        return Err(CoreError::RemoteDestinationChanged);
    }
    let mut session = Session::start(transport, draft)?;
    if session.host_key != doc.host_key
        || session.hello.host != doc.host
        || session.hello.user != doc.user
        || session.port != doc.port
        || Path::new(&session.hello.home).join(relative(doc.entry.id)) != Path::new(&doc.path)
    {
        return Err(CoreError::RemoteDestinationChanged);
    }
    let current = match session.read(doc.entry.id) {
        Err(CoreError::NotFound { .. }) => return Err(CoreError::ExternalConflict),
        other => other?,
    };
    if !same_file(doc, &current) {
        return Err(CoreError::ExternalConflict);
    }
    let backup = snapshot(backups, doc)?;
    let expected = serde_json::json!({"path":doc.path,"sha256":doc.sha256,"device":doc.device,"inode":doc.inode,"mode":doc.mode,"uid":doc.uid,"gid":doc.gid,"metadata_hash":doc.metadata_hash});
    let result = session.request(
        &serde_json::json!({"op":"save","id":key(doc.entry.id),"expected":expected,"content":content}),
        true,
    )?;
    let sha = result
        .get("sha256")
        .and_then(serde_json::Value::as_str)
        .ok_or(CoreError::RemoteUnconfirmed)?;
    if sha != hash(content.as_bytes()) {
        return Err(CoreError::RemoteUnconfirmed);
    }
    Ok(RemoteSaveResult {
        sha256: sha.into(),
        backup_path: backup.to_string_lossy().into_owned(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteLibrarySource {
    pub agent: AgentKind,
    pub category: ConfigCategory,
    pub format: ConfigFormat,
    pub label: String,
    pub path: String,
    pub relative_path: String,
    pub content: String,
    pub aux_files: Vec<ImportSkillFile>,
}

#[derive(Deserialize)]
struct RawRemoteAuxFile {
    relative_path: String,
    content_base64: String,
    #[serde(default)]
    executable: bool,
}

#[derive(Deserialize)]
struct RawRemoteLibraryItem {
    agent: AgentKind,
    category: ConfigCategory,
    format: ConfigFormat,
    label: String,
    path: String,
    relative_path: String,
    content: String,
    #[serde(default)]
    aux_files: Vec<RawRemoteAuxFile>,
}

#[derive(Deserialize)]
struct RawDiscoverLibraryResponse {
    items: Vec<RawRemoteLibraryItem>,
}

#[derive(Deserialize)]
struct RawRemoteSkillResponse {
    path: String,
    content: String,
    #[serde(default)]
    aux_files: Vec<RawRemoteAuxFile>,
}

fn decode_base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn decode_base64(input: &str) -> Result<Vec<u8>, CoreError> {
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !bytes.len().is_multiple_of(4) {
        return Err(err("Invalid base64 payload from remote."));
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for chunk in bytes.as_chunks::<4>().0 {
        let a = decode_base64_value(chunk[0])
            .ok_or_else(|| err("Invalid base64 payload from remote."))?;
        let b = decode_base64_value(chunk[1])
            .ok_or_else(|| err("Invalid base64 payload from remote."))?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = decode_base64_value(chunk[2])
                .ok_or_else(|| err("Invalid base64 payload from remote."))?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = decode_base64_value(chunk[3])
                    .ok_or_else(|| err("Invalid base64 payload from remote."))?;
                out.push((c << 6) | d);
            }
        } else if chunk[3] != b'=' {
            return Err(err("Invalid base64 padding from remote."));
        }
    }
    Ok(out)
}

fn executables(raw: &[RawRemoteAuxFile]) -> Vec<String> {
    raw.iter()
        .filter(|entry| entry.executable)
        .map(|entry| entry.relative_path.clone())
        .collect()
}

fn decode_aux_files(raw: Vec<RawRemoteAuxFile>) -> Result<Vec<ImportSkillFile>, CoreError> {
    raw.into_iter()
        .map(|entry| {
            Ok(ImportSkillFile {
                relative_path: entry.relative_path,
                bytes: decode_base64(&entry.content_base64)?,
            })
        })
        .collect()
}

fn is_safe_relative(relative_path: &str) -> bool {
    !relative_path.is_empty()
        && !relative_path.starts_with('/')
        && !relative_path.contains('\0')
        && !relative_path.contains('\\')
        && Path::new(relative_path)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

pub fn discover_library_sources(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
) -> Result<Vec<RemoteLibrarySource>, CoreError> {
    let mut session = Session::start(transport, draft)?;
    let value = session.request(&serde_json::json!({ "op": "discover_library" }), false)?;
    let parsed: RawDiscoverLibraryResponse =
        serde_json::from_value(value).map_err(|_| err("Invalid remote library discovery data."))?;
    let home = Path::new(&session.hello.home);
    let mut out = Vec::with_capacity(parsed.items.len());
    for item in parsed.items {
        if !is_safe_relative(&item.relative_path) {
            return Err(CoreError::RemoteDestinationChanged);
        }
        let expected = home.join(&item.relative_path);
        if Path::new(&item.path) != expected {
            return Err(CoreError::RemoteDestinationChanged);
        }
        out.push(RemoteLibrarySource {
            agent: item.agent,
            category: item.category,
            format: item.format,
            label: item.label,
            path: item.path,
            relative_path: item.relative_path,
            content: item.content,
            aux_files: decode_aux_files(item.aux_files)?,
        });
    }
    Ok(out)
}

pub fn read_remote_skill_files(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    relative_path: &str,
) -> Result<(String, Vec<ImportSkillFile>, Vec<String>), CoreError> {
    if !is_safe_relative(relative_path) {
        return Err(CoreError::PathNotAllowed {
            path: relative_path.to_owned(),
        });
    }
    let mut session = Session::start(transport, draft)?;
    let value = session.request(
        &serde_json::json!({ "op": "read_library_skill", "relative_path": relative_path }),
        false,
    )?;
    let parsed: RawRemoteSkillResponse =
        serde_json::from_value(value).map_err(|_| err("Invalid remote skill response."))?;
    let expected = Path::new(&session.hello.home).join(relative_path);
    if Path::new(&parsed.path) != expected {
        return Err(CoreError::RemoteDestinationChanged);
    }
    let executables = executables(&parsed.aux_files);
    let aux_files = decode_aux_files(parsed.aux_files)?;
    Ok((parsed.content, aux_files, executables))
}

const MAX_REMOTE_PAYLOAD_BYTES: usize = 1024 * 1024;
const MAX_SKILL_AUX_FILES: usize = 64;
const MAX_SKILL_AUX_FILE_SIZE: usize = 256 * 1024;
const MAX_SKILL_AUX_TOTAL: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSourceEntry {
    pub id_hint: String,
    pub category: ConfigCategory,
    pub agent: Option<AgentKind>,
    pub name: String,
    pub rel_path: String,
    pub path: String,
    pub content: String,
    pub aux_files: Vec<ImportSkillFile>,
    pub executables: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSyncTargetSnapshot {
    pub exists: bool,
    pub path: String,
    pub content: Option<String>,
    pub sha256: Option<String>,
    pub fingerprint: Option<String>,
    pub aux_files: Vec<ImportSkillFile>,
    pub executables: Vec<String>,
}

#[derive(Deserialize)]
struct RawRemoteSourceItem {
    id_hint: String,
    category: ConfigCategory,
    agent: Option<AgentKind>,
    name: String,
    rel_path: String,
    path: String,
    content: String,
    #[serde(default)]
    aux_files: Vec<RawRemoteAuxFile>,
}

#[derive(Deserialize)]
struct RawLibrarySourceListResponse {
    root: String,
    items: Vec<RawRemoteSourceItem>,
    #[serde(default)]
    #[allow(dead_code)]
    index: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct RawSyncTargetSnapshotResponse {
    exists: bool,
    path: String,
    content: Option<String>,
    sha256: Option<String>,
    fingerprint: Option<String>,
    #[serde(default)]
    aux_files: Vec<RawRemoteAuxFile>,
}

#[derive(Deserialize)]
struct RawSyncTargetWriteResponse {
    path: String,
    sha256: String,
    #[serde(default)]
    #[allow(dead_code)]
    fingerprint: Option<String>,
}

fn agent_str(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::ClaudeCode => "claude-code",
        AgentKind::Codex => "codex",
        AgentKind::Antigravity => "antigravity",
    }
}

fn category_str(category: ConfigCategory) -> &'static str {
    match category {
        ConfigCategory::Mcps => "mcps",
        ConfigCategory::Skills => "skills",
        ConfigCategory::Rules => "rules",
        ConfigCategory::Settings => "settings",
    }
}

pub(crate) fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = if chunk.len() > 1 {
            chunk[1] as usize
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            chunk[2] as usize
        } else {
            0
        };
        out.push(TABLE[b0 >> 2] as char);
        out.push(TABLE[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((b1 & 0x0f) << 2) | (b2 >> 6)] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[b2 & 0x3f] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn is_valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn validate_slug(slug: &str) -> Result<(), CoreError> {
    if !is_valid_slug(slug) {
        return Err(CoreError::PathNotAllowed {
            path: slug.to_owned(),
        });
    }
    Ok(())
}

fn validate_remote_root_path(remote_path: &str) -> Result<(), CoreError> {
    if remote_path.trim().is_empty() || remote_path.contains('\0') || remote_path.contains('\\') {
        return Err(CoreError::PathNotAllowed {
            path: remote_path.to_owned(),
        });
    }
    if remote_path.starts_with('~') && remote_path != "~" && !remote_path.starts_with("~/") {
        return Err(CoreError::PathNotAllowed {
            path: remote_path.to_owned(),
        });
    }
    let rest = if remote_path == "~" {
        ""
    } else if let Some(after) = remote_path.strip_prefix("~/") {
        after
    } else if let Some(after) = remote_path.strip_prefix('/') {
        after
    } else {
        remote_path
    };
    if rest.split('/').any(|seg| seg == "." || seg == "..") {
        return Err(CoreError::PathNotAllowed {
            path: remote_path.to_owned(),
        });
    }
    Ok(())
}

fn resolve_expected_root(home: &str, remote_path: &str) -> Result<PathBuf, CoreError> {
    validate_remote_root_path(remote_path)?;
    if remote_path == "~" {
        return Ok(PathBuf::from(home));
    }
    let (mut base, rest) = if let Some(after) = remote_path.strip_prefix("~/") {
        (PathBuf::from(home), after)
    } else if let Some(after) = remote_path.strip_prefix('/') {
        (PathBuf::from("/"), after)
    } else {
        (PathBuf::from(home), remote_path)
    };
    for segment in rest.split('/').filter(|s| !s.is_empty()) {
        base.push(segment);
    }
    Ok(base)
}

fn validate_library_rel_path(rel_path: &str) -> Result<bool, CoreError> {
    if rel_path.is_empty()
        || rel_path.starts_with('/')
        || rel_path.contains('\0')
        || rel_path.contains('\\')
    {
        return Err(CoreError::PathNotAllowed {
            path: rel_path.to_owned(),
        });
    }
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == "..")
    {
        return Err(CoreError::PathNotAllowed {
            path: rel_path.to_owned(),
        });
    }
    match parts.as_slice() {
        ["mcps", filename] => {
            if let Some(slug) = filename.strip_suffix(".json")
                && is_valid_slug(slug)
            {
                return Ok(false);
            }
        }
        ["rules", filename] => {
            if let Some(slug) = filename.strip_suffix(".md")
                && is_valid_slug(slug)
            {
                return Ok(false);
            }
        }
        ["settings", filename] => {
            if let Some(slug) = filename.strip_suffix(".json")
                && is_valid_slug(slug)
            {
                return Ok(false);
            }
        }
        ["settings", agent, filename]
            if matches!(*agent, "claude-code" | "codex" | "antigravity") =>
        {
            if let Some(slug) = filename
                .strip_suffix(".json")
                .or_else(|| filename.strip_suffix(".toml"))
                && is_valid_slug(slug)
            {
                return Ok(false);
            }
        }
        ["skills", slug, "SKILL.md"] if is_valid_slug(slug) => {
            return Ok(true);
        }
        _ => {}
    }
    Err(CoreError::PathNotAllowed {
        path: rel_path.to_owned(),
    })
}

fn validate_sync_target_args(category: ConfigCategory, slug: &str) -> Result<(), CoreError> {
    if slug.contains('\0')
        || slug.contains('\\')
        || slug.contains('/')
        || slug == "."
        || slug == ".."
    {
        return Err(CoreError::PathNotAllowed {
            path: slug.to_owned(),
        });
    }
    if category == ConfigCategory::Skills {
        validate_slug(slug)?;
    }
    Ok(())
}

fn allowed_sync_target_paths(
    home: &str,
    agent: AgentKind,
    category: ConfigCategory,
    slug: &str,
) -> Result<Vec<PathBuf>, CoreError> {
    validate_sync_target_args(category, slug)?;
    let home_path = Path::new(home);
    let paths = match (agent, category) {
        (AgentKind::ClaudeCode, ConfigCategory::Mcps) => vec![home_path.join(".claude.json")],
        (AgentKind::ClaudeCode, ConfigCategory::Settings) => {
            vec![home_path.join(".claude/settings.json")]
        }
        (AgentKind::ClaudeCode, ConfigCategory::Rules) => {
            vec![home_path.join(".claude/CLAUDE.md")]
        }
        (AgentKind::ClaudeCode, ConfigCategory::Skills) => {
            vec![home_path.join(format!(".claude/skills/{slug}/SKILL.md"))]
        }
        (AgentKind::Codex, ConfigCategory::Mcps | ConfigCategory::Settings) => {
            vec![home_path.join(".codex/config.toml")]
        }
        (AgentKind::Codex, ConfigCategory::Rules) => vec![home_path.join(".codex/AGENTS.md")],
        (AgentKind::Codex, ConfigCategory::Skills) => {
            vec![home_path.join(format!(".codex/skills/{slug}/SKILL.md"))]
        }
        (AgentKind::Antigravity, ConfigCategory::Mcps) => {
            vec![home_path.join(".gemini/config/mcp_config.json")]
        }
        (AgentKind::Antigravity, ConfigCategory::Settings) => vec![
            home_path.join(".gemini/config/config.json"),
            home_path.join(".gemini/settings.json"),
        ],
        (AgentKind::Antigravity, ConfigCategory::Rules) => {
            vec![home_path.join(".gemini/GEMINI.md")]
        }
        (AgentKind::Antigravity, ConfigCategory::Skills) => {
            vec![home_path.join(format!(".gemini/config/skills/{slug}/SKILL.md"))]
        }
    };
    Ok(paths)
}

fn decode_safe_aux_files(raw: Vec<RawRemoteAuxFile>) -> Result<Vec<ImportSkillFile>, CoreError> {
    let mut out = Vec::with_capacity(raw.len());
    for entry in raw {
        if !is_safe_relative(&entry.relative_path) || entry.relative_path == "SKILL.md" {
            return Err(CoreError::RemoteDestinationChanged);
        }
        out.push(ImportSkillFile {
            relative_path: entry.relative_path,
            bytes: decode_base64(&entry.content_base64)?,
        });
    }
    Ok(out)
}

fn encode_aux_payload(
    aux_files: Option<&[ImportSkillFile]>,
    executables: &[String],
    allow_aux: bool,
) -> Result<Vec<serde_json::Value>, CoreError> {
    let Some(files) = aux_files else {
        return Ok(Vec::new());
    };
    if !allow_aux {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        return Err(CoreError::PathNotAllowed {
            path: "aux_files".into(),
        });
    }
    if files.len() > MAX_SKILL_AUX_FILES {
        return Err(CoreError::IoError {
            message: "Too many skill auxiliary files.".into(),
        });
    }
    let mut total_bytes = 0usize;
    let mut out = Vec::with_capacity(files.len());
    for file in files {
        if !is_safe_relative(&file.relative_path) || file.relative_path == "SKILL.md" {
            return Err(CoreError::PathNotAllowed {
                path: file.relative_path.clone(),
            });
        }
        if file.bytes.len() > MAX_SKILL_AUX_FILE_SIZE {
            return Err(CoreError::IoError {
                message: "Skill auxiliary file exceeds size limit.".into(),
            });
        }
        total_bytes = total_bytes.saturating_add(file.bytes.len());
        if total_bytes > MAX_SKILL_AUX_TOTAL {
            return Err(CoreError::IoError {
                message: "Skill auxiliary files exceed total size limit.".into(),
            });
        }
        out.push(serde_json::json!({
            "relative_path": file.relative_path,
            "content_base64": encode_base64(&file.bytes),
            "executable": executables.contains(&file.relative_path),
        }));
    }
    Ok(out)
}

fn parse_library_source_list_response(
    value: serde_json::Value,
    home: &str,
    remote_path: &str,
) -> Result<Vec<RemoteSourceEntry>, CoreError> {
    let expected_root = resolve_expected_root(home, remote_path)?;
    let parsed: RawLibrarySourceListResponse =
        serde_json::from_value(value).map_err(|_| err("Invalid remote library source list."))?;
    if Path::new(&parsed.root) != expected_root {
        return Err(CoreError::RemoteDestinationChanged);
    }
    let mut out = Vec::with_capacity(parsed.items.len());
    for item in parsed.items {
        if validate_library_rel_path(&item.rel_path).is_err() {
            return Err(CoreError::RemoteDestinationChanged);
        }
        if Path::new(&item.path) != expected_root.join(&item.rel_path) {
            return Err(CoreError::RemoteDestinationChanged);
        }
        out.push(RemoteSourceEntry {
            id_hint: item.id_hint,
            category: item.category,
            agent: item.agent,
            name: item.name,
            rel_path: item.rel_path,
            path: item.path,
            content: item.content,
            executables: executables(&item.aux_files),
            aux_files: decode_safe_aux_files(item.aux_files)?,
        });
    }
    Ok(out)
}

fn parse_sync_target_snapshot_response(
    value: serde_json::Value,
    home: &str,
    agent: AgentKind,
    category: ConfigCategory,
    slug: &str,
) -> Result<RemoteSyncTargetSnapshot, CoreError> {
    let allowed = allowed_sync_target_paths(home, agent, category, slug)?;
    let parsed: RawSyncTargetSnapshotResponse =
        serde_json::from_value(value).map_err(|_| err("Invalid remote sync target response."))?;
    if !allowed
        .iter()
        .any(|p| p.as_path() == Path::new(&parsed.path))
    {
        return Err(CoreError::RemoteDestinationChanged);
    }
    if parsed.exists {
        let content = parsed
            .content
            .ok_or_else(|| err("Invalid remote sync target response."))?;
        let sha = parsed
            .sha256
            .ok_or_else(|| err("Invalid remote sync target response."))?;
        if hash(content.as_bytes()) != sha {
            return Err(err("Remote content hash did not match."));
        }
        let executables = executables(&parsed.aux_files);
        let aux_files = decode_safe_aux_files(parsed.aux_files)?;
        Ok(RemoteSyncTargetSnapshot {
            executables,
            exists: true,
            path: parsed.path,
            content: Some(content),
            sha256: Some(sha),
            fingerprint: parsed.fingerprint,
            aux_files,
        })
    } else {
        Ok(RemoteSyncTargetSnapshot {
            exists: false,
            path: parsed.path,
            content: None,
            sha256: None,
            fingerprint: None,
            aux_files: Vec::new(),
            executables: Vec::new(),
        })
    }
}

pub fn list_remote_library_source(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    remote_path: &str,
) -> Result<Vec<RemoteSourceEntry>, CoreError> {
    validate_remote_root_path(remote_path)?;
    let mut session = Session::start(transport, draft)?;
    let value = session.request(
        &serde_json::json!({ "op": "library_source_list", "root_path": remote_path }),
        false,
    )?;
    parse_library_source_list_response(value, &session.hello.home, remote_path)
}

pub fn read_remote_sync_target(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    agent: AgentKind,
    category: ConfigCategory,
    slug: &str,
) -> Result<RemoteSyncTargetSnapshot, CoreError> {
    validate_sync_target_args(category, slug)?;
    let mut session = Session::start(transport, draft)?;
    let value = session.request(
        &serde_json::json!({
            "op": "read_sync_target",
            "agent": agent_str(agent),
            "category": category_str(category),
            "slug": slug,
        }),
        false,
    )?;
    parse_sync_target_snapshot_response(value, &session.hello.home, agent, category, slug)
}

#[allow(clippy::too_many_arguments)]
pub fn write_remote_sync_target(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    agent: AgentKind,
    category: ConfigCategory,
    slug: &str,
    expected_sha256: Option<&str>,
    content: &str,
    aux_files: Option<&[ImportSkillFile]>,
    executables: &[String],
) -> Result<String, CoreError> {
    validate_sync_target_args(category, slug)?;
    if content.len() > MAX_REMOTE_PAYLOAD_BYTES {
        return Err(CoreError::IoError {
            message: "Remote content exceeds size limit.".into(),
        });
    }
    if expected_sha256.is_some_and(str::is_empty) {
        return Err(err("Expected sha256 cannot be empty."));
    }
    let aux_payload =
        encode_aux_payload(aux_files, executables, category == ConfigCategory::Skills)?;
    let mut session = Session::start(transport, draft)?;
    let allowed = allowed_sync_target_paths(&session.hello.home, agent, category, slug)?;
    let value = session.request(
        &serde_json::json!({
            "op": "write_sync_target",
            "agent": agent_str(agent),
            "category": category_str(category),
            "slug": slug,
            "expected_sha256": expected_sha256,
            "content": content,
            "aux_files": aux_payload,
        }),
        true,
    )?;
    let parsed: RawSyncTargetWriteResponse =
        serde_json::from_value(value).map_err(|_| CoreError::RemoteUnconfirmed)?;
    if !allowed
        .iter()
        .any(|p| p.as_path() == Path::new(&parsed.path))
    {
        return Err(CoreError::RemoteDestinationChanged);
    }
    if parsed.sha256 != hash(content.as_bytes()) {
        return Err(CoreError::RemoteUnconfirmed);
    }
    Ok(parsed.sha256)
}

#[cfg(test)]
mod tests;
