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

use crate::ssh::{self, SshTransport};
use agents_manager_core::{
    config::detect_secrets,
    domain::{
        AgentKind, ConfigCategory, ConfigFormat, RemoteConfigEntry, RemoteSaveResult,
        SshEnvironmentDraft, SshErrorKind,
    },
    library::ImportSkillFile,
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
    input: ChildStdin,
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
impl Session {
    fn start(transport: &SshTransport, draft: &SshEnvironmentDraft) -> Result<Self, CoreError> {
        let port = transport.resolved_port(draft)?;
        let quoted = format!("'{}'", SCRIPT.replace('\'', "'\\''"));
        let remote = format!("/usr/bin/python3 -u -c {quoted}");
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
        thread::spawn(move || {
            let mut reader = BufReader::new(std::io::Read::take(stderr, MAX_OUTPUT));
            let mut connected_port = None;
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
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
        });
        let deadline = Instant::now() + transport.operation_timeout();
        let (host_key, connected_port) =
            match key_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(key) => key,
                Err(_) => {
                    ssh::terminate(&mut child);
                    return Err(err("Unable to verify authenticated SSH host identity."));
                }
            };
        if connected_port != Some(port) {
            ssh::terminate(&mut child);
            return Err(CoreError::RemoteDestinationChanged);
        }
        let line = match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => line,
            Err(_) => {
                ssh::terminate(&mut child);
                return Err(err("Remote SSH session did not start."));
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
            input,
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
        if self
            .input
            .write_all(&bytes)
            .and_then(|_| self.input.flush())
            .is_err()
        {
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
) -> Result<(String, Vec<ImportSkillFile>), CoreError> {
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
    let aux_files = decode_aux_files(parsed.aux_files)?;
    Ok((parsed.content, aux_files))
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSyncTargetSnapshot {
    pub exists: bool,
    pub path: String,
    pub content: Option<String>,
    pub sha256: Option<String>,
    pub fingerprint: Option<String>,
    pub aux_files: Vec<ImportSkillFile>,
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
struct RawLibrarySourceWriteResponse {
    path: String,
    sha256: String,
}

#[derive(Deserialize)]
struct RawLibrarySourceDeleteResponse {
    #[allow(dead_code)]
    deleted: bool,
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

fn encode_base64(input: &[u8]) -> String {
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
        let aux_files = decode_safe_aux_files(parsed.aux_files)?;
        Ok(RemoteSyncTargetSnapshot {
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

pub fn write_remote_library_item(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    remote_path: &str,
    rel_path: &str,
    content: &str,
    aux_files: Option<&[ImportSkillFile]>,
) -> Result<String, CoreError> {
    validate_remote_root_path(remote_path)?;
    let is_skill = validate_library_rel_path(rel_path)?;
    if content.len() > MAX_REMOTE_PAYLOAD_BYTES {
        return Err(CoreError::IoError {
            message: "Remote content exceeds size limit.".into(),
        });
    }
    let aux_payload = encode_aux_payload(aux_files, is_skill)?;
    let mut session = Session::start(transport, draft)?;
    let expected_root = resolve_expected_root(&session.hello.home, remote_path)?;
    let value = session.request(
        &serde_json::json!({
            "op": "library_source_write",
            "root_path": remote_path,
            "rel_path": rel_path,
            "content": content,
            "aux_files": aux_payload,
        }),
        true,
    )?;
    let parsed: RawLibrarySourceWriteResponse =
        serde_json::from_value(value).map_err(|_| CoreError::RemoteUnconfirmed)?;
    if Path::new(&parsed.path) != expected_root.join(rel_path) {
        return Err(CoreError::RemoteDestinationChanged);
    }
    if parsed.sha256 != hash(content.as_bytes()) {
        return Err(CoreError::RemoteUnconfirmed);
    }
    Ok(parsed.sha256)
}

pub fn delete_remote_library_item(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    remote_path: &str,
    rel_path: &str,
) -> Result<(), CoreError> {
    validate_remote_root_path(remote_path)?;
    validate_library_rel_path(rel_path)?;
    let mut session = Session::start(transport, draft)?;
    let value = session.request(
        &serde_json::json!({
            "op": "library_source_delete",
            "root_path": remote_path,
            "rel_path": rel_path,
        }),
        true,
    )?;
    let _parsed: RawLibrarySourceDeleteResponse =
        serde_json::from_value(value).map_err(|_| CoreError::RemoteUnconfirmed)?;
    Ok(())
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
    let aux_payload = encode_aux_payload(aux_files, category == ConfigCategory::Skills)?;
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
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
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

aux = [{"relative_path": "scripts/run.sh", "content_base64": base64.b64encode(b"echo ok\n").decode("ascii")}]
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
sk_aux = [{"relative_path": "ref/doc.txt", "content_base64": base64.b64encode(b"doc").decode("ascii")}]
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
}
