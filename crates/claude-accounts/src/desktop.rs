use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::ser::PrettyFormatter;
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Config keys in `config.json` that belong to the signed-in account.
/// Everything else in `config.json` is shared across accounts.
pub const AUTH_KEYS: [&str; 3] = [
    "oauth:tokenCache",
    "oauth:tokenCacheV2",
    "lastKnownAccountUuid",
];

/// Chromium keeps cookie changes in memory for up to 30s before batch-writing them.
pub const COOKIE_COMMIT_EVERY: Duration = Duration::from_secs(30);
/// Slack for slow disk flush.
pub const COOKIE_SLACK: Duration = Duration::from_secs(5);

const MAX_CONFIG_BYTES: u64 = 16 * 1024 * 1024;

/// Data directory for the Claude Desktop app (e.g. `~/.config/Claude`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaudeDesktopDir {
    dir: PathBuf,
}

impl ClaudeDesktopDir {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn from_config_home(config_home: &Path) -> Self {
        Self {
            dir: config_home.join("Claude"),
        }
    }

    /// Resolves `$XDG_CONFIG_HOME/Claude` (when absolute) or `$HOME/.config/Claude`.
    pub fn default_linux() -> Option<Self> {
        let config_home = match std::env::var_os("XDG_CONFIG_HOME") {
            Some(dir) if Path::new(&dir).is_absolute() => PathBuf::from(dir),
            _ => {
                let home = std::env::var_os("HOME")?;
                if !Path::new(&home).is_absolute() {
                    return None;
                }
                PathBuf::from(home).join(".config")
            }
        };
        Some(Self::from_config_home(&config_home))
    }

    /// Resolves `home/Library/Application Support/Claude` when `home` is absolute.
    pub fn from_macos_home(home: &Path) -> Option<Self> {
        if !home.is_absolute() {
            return None;
        }
        Some(Self::new(
            home.join("Library")
                .join("Application Support")
                .join("Claude"),
        ))
    }

    /// Resolves `$HOME/Library/Application Support/Claude` when `$HOME` is absolute.
    pub fn default_macos() -> Option<Self> {
        let home = std::env::var_os("HOME")?;
        Self::from_macos_home(Path::new(&home))
    }

    /// Resolves the default Claude Desktop data directory for the current OS.
    pub fn default_for_os() -> Option<Self> {
        #[cfg(target_os = "linux")]
        {
            Self::default_linux()
        }
        #[cfg(target_os = "macos")]
        {
            Self::default_macos()
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            None
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    pub fn local_state_path(&self) -> PathBuf {
        self.dir.join("Local State")
    }

    pub fn sessions_dir(&self) -> PathBuf {
        self.dir.join("claude-code-sessions")
    }

    pub fn spaces_dir(&self) -> PathBuf {
        self.dir.join("local-agent-mode-sessions")
    }

    /// Returns `[Cookies, Cookies-journal]` in `Network/` if present, else in the root dir.
    pub fn cookie_files(&self) -> [PathBuf; 2] {
        let network = self.dir.join("Network");
        let base = if fs::metadata(&network).is_ok() {
            network
        } else {
            self.dir.clone()
        };
        [base.join("Cookies"), base.join("Cookies-journal")]
    }

    /// Returns the signed-in account UUID, or `None` when signed out.
    pub fn active_account(&self) -> io::Result<Option<String>> {
        let cfg = JsonObject::read_from(&self.config_path())?;
        if !cfg.contains_key("oauth:tokenCacheV2") {
            return Ok(None);
        }
        let id = cfg
            .get_str("lastKnownAccountUuid")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        Ok(id)
    }
}

/// Reads the encrypted `oauth:tokenCacheV2` string from a `config.json` file.
pub fn token_cache_of(config_path: &Path) -> io::Result<String> {
    let cfg = JsonObject::read_from(config_path)?;
    cfg.get_str("oauth:tokenCacheV2")
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no saved sign-in"))
}

/// Reports whether cookie changes up to `since` have been flushed to disk.
pub fn cookies_saved(desktop: &ClaudeDesktopDir, since: SystemTime, now: SystemTime) -> bool {
    if now.duration_since(since).unwrap_or_default() >= COOKIE_COMMIT_EVERY + COOKIE_SLACK {
        return true;
    }
    let [cookies_path, _] = desktop.cookie_files();
    fs::metadata(cookies_path)
        .and_then(|meta| meta.modified())
        .is_ok_and(|mtime| mtime > since)
}

/// Launch details captured from a running Claude Desktop main process.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesktopLaunch {
    pub exe: Option<PathBuf>,
    pub args: Vec<String>,
}

/// Errors returned by `DesktopProcessController`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcessError {
    NotFound,
    QuitTimeout,
    LaunchFailed,
    /// The process list could not be read, so nothing proves Desktop is closed.
    ScanFailed,
}

impl fmt::Display for ProcessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "could not find the Claude Desktop executable"),
            Self::QuitTimeout => write!(f, "Claude Desktop did not quit in time"),
            Self::LaunchFailed => write!(f, "failed to launch Claude Desktop"),
            Self::ScanFailed => write!(f, "could not check whether Claude Desktop is running"),
        }
    }
}

impl std::error::Error for ProcessError {}

/// Abstraction over Claude Desktop process lifecycle for testing and Linux `/proc` control.
pub trait DesktopProcessController: Send + Sync {
    fn is_running(&self) -> bool;
    fn restart_launch(&self) -> DesktopLaunch;
    fn quit(&self) -> Result<(), ProcessError>;
    fn start(&self, exe: Option<&Path>, args: &[String]) -> Result<(), ProcessError>;
}

/// Key-order-preserving JSON value so `config.json` only diffs keys we touch.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(serde_json::Number),
    String(String),
    Array(Vec<JsonValue>),
    Object(JsonObject),
}

impl JsonValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

impl Serialize for JsonValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(b) => serializer.serialize_bool(*b),
            Self::Number(n) => n.serialize(serializer),
            Self::String(s) => serializer.serialize_str(s),
            Self::Array(arr) => arr.serialize(serializer),
            Self::Object(obj) => obj.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for JsonValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        OrderedJsonValue::deserialize(deserializer).map(|v| v.0)
    }
}

struct OrderedJsonValue(JsonValue);

impl<'de> Deserialize<'de> for OrderedJsonValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ValueVisitor;
        impl<'de> Visitor<'de> for ValueVisitor {
            type Value = OrderedJsonValue;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(OrderedJsonValue(JsonValue::Bool(v)))
            }

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(OrderedJsonValue(JsonValue::Number(v.into())))
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(OrderedJsonValue(JsonValue::Number(v.into())))
            }

            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
                serde_json::Number::from_f64(v)
                    .map(|n| OrderedJsonValue(JsonValue::Number(n)))
                    .ok_or_else(|| serde::de::Error::custom("non-finite float"))
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(OrderedJsonValue(JsonValue::String(v.to_owned())))
            }

            fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(OrderedJsonValue(JsonValue::String(v)))
            }

            fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(OrderedJsonValue(JsonValue::Null))
            }

            fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(OrderedJsonValue(JsonValue::Null))
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(item) = seq.next_element::<OrderedJsonValue>()? {
                    items.push(item.0);
                }
                Ok(OrderedJsonValue(JsonValue::Array(items)))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                let obj = deserialize_object_map(map)?;
                Ok(OrderedJsonValue(JsonValue::Object(obj)))
            }
        }
        deserializer.deserialize_any(ValueVisitor)
    }
}

fn deserialize_object_map<'de, A: MapAccess<'de>>(mut map: A) -> Result<JsonObject, A::Error> {
    let mut obj = JsonObject::new();
    while let Some(key) = map.next_key::<String>()? {
        let val = map.next_value::<OrderedJsonValue>()?.0;
        obj.set(key, val);
    }
    Ok(obj)
}

/// JSON object preserving insertion/file key order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JsonObject {
    keys: Vec<String>,
    vals: HashMap<String, JsonValue>,
}

impl JsonObject {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn read_from(path: &Path) -> io::Result<Self> {
        let mut bytes = Vec::new();
        fs::File::open(path)?
            .take(MAX_CONFIG_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_CONFIG_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "config file exceeds size limit",
            ));
        }
        serde_json::from_slice(&bytes)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.vals.get(key)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.vals.get(key).and_then(JsonValue::as_str)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.vals.contains_key(key)
    }

    pub fn keys(&self) -> &[String] {
        &self.keys
    }

    pub fn set(&mut self, key: impl Into<String>, value: JsonValue) {
        let key = key.into();
        if !self.vals.contains_key(&key) {
            self.keys.push(key.clone());
        }
        self.vals.insert(key, value);
    }

    pub fn remove(&mut self, key: &str) -> Option<JsonValue> {
        let removed = self.vals.remove(key)?;
        if let Some(pos) = self.keys.iter().position(|k| k == key) {
            self.keys.remove(pos);
        }
        Some(removed)
    }

    /// Serializes with tab indentation and no trailing newline, matching Electron/Go format.
    pub fn to_tab_indented_bytes(&self) -> serde_json::Result<Vec<u8>> {
        let mut buf = Vec::new();
        let formatter = PrettyFormatter::with_indent(b"\t");
        let mut ser = serde_json::Serializer::with_formatter(&mut buf, formatter);
        self.serialize(&mut ser)?;
        Ok(buf)
    }

    pub fn write_to(&self, path: &Path) -> io::Result<()> {
        let bytes = self
            .to_tab_indented_bytes()
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        write_file_atomic(path, &bytes)
    }
}

impl Serialize for JsonObject {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.keys.len()))?;
        for key in &self.keys {
            if let Some(val) = self.vals.get(key) {
                map.serialize_entry(key, val)?;
            }
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for JsonObject {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor;
        impl<'de> Visitor<'de> for ObjectVisitor {
            type Value = JsonObject;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                deserialize_object_map(map)
            }
        }
        deserializer.deserialize_map(ObjectVisitor)
    }
}

/// Creates `dir` and missing ancestors with `0o700` permissions on Unix.
/// `DirBuilder::mode` only applies to directories it creates, so a
/// pre-existing `dir` is hardened explicitly with `set_permissions(0o700)`.
pub fn create_private_dir_all(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Makes a rename durable. Best effort: not every filesystem allows it.
fn sync_dir(dir: &Path) {
    if let Ok(handle) = fs::File::open(dir) {
        let _ = handle.sync_all();
    }
}

/// The file to replace so that a symlink at `path` survives, and whether it is one.
fn resolve_link(path: &Path) -> (PathBuf, bool) {
    let linked = fs::symlink_metadata(path).is_ok_and(|meta| meta.is_symlink());
    match fs::canonicalize(path) {
        Ok(target) => (target, linked),
        Err(_) => (path.to_path_buf(), false),
    }
}

/// Atomically writes `data` to `path` with `0o600` file permissions and `0o700` parent dirs.
pub fn write_file_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let (path, linked) = resolve_link(path);
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    // The folder a link points into is the user's: keep its permissions.
    if !linked {
        create_private_dir_all(parent)?;
    }
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o600))?;
    }
    tmp.write_all(data)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(&path).map_err(|err| err.error)?;
    sync_dir(parent);
    Ok(())
}

/// Copies `src` to `dst` atomically (`0o600` file, `0o700` dirs) preserving `mtime`.
/// When `src` does not exist, removes `dst` if present.
pub fn copy_file(src: &Path, dst: &Path) -> io::Result<()> {
    let mut input = match fs::File::open(src) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => match fs::remove_file(dst) {
            Ok(()) => return Ok(()),
            Err(rm_err) if rm_err.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(rm_err) => return Err(rm_err),
        },
        Err(err) => return Err(err),
    };
    let mtime = input.metadata().and_then(|m| m.modified()).ok();
    let (dst, linked) = resolve_link(dst);
    let parent = dst
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "dst has no parent"))?;
    if !linked {
        create_private_dir_all(parent)?;
    }
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o600))?;
    }
    io::copy(&mut input, tmp.as_file_mut())?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    if let Some(mtime) = mtime {
        let _ = tmp.as_file().set_modified(mtime);
    }
    tmp.persist(&dst).map_err(|err| err.error)?;
    sync_dir(parent);
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::{ClaudeDesktopDir, create_private_dir_all};
    use std::path::Path;

    #[cfg(unix)]
    #[test]
    fn create_private_dir_all_hardens_a_pre_existing_directory() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let store = dir.path().join("store");
        std::fs::create_dir(&store).expect("pre-create store");
        std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o755))
            .expect("loosen store to 0755");
        create_private_dir_all(&store).expect("create_private_dir_all");
        let mode = std::fs::metadata(&store)
            .expect("store metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn from_macos_home_resolves_application_support_claude_for_absolute_home() {
        let resolved = ClaudeDesktopDir::from_macos_home(Path::new("/Users/alice"));
        assert_eq!(
            resolved.as_ref().map(ClaudeDesktopDir::dir),
            Some(Path::new("/Users/alice/Library/Application Support/Claude"))
        );
    }

    #[test]
    fn from_macos_home_rejects_relative_or_empty_home() {
        assert_eq!(
            ClaudeDesktopDir::from_macos_home(Path::new("Users/alice")),
            None
        );
        assert_eq!(ClaudeDesktopDir::from_macos_home(Path::new("")), None);
    }

    #[test]
    fn default_for_os_matches_host_platform_behavior() {
        let dir = ClaudeDesktopDir::default_for_os();
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if std::env::var_os("HOME").is_some_and(|h| Path::new(&h).is_absolute()) {
            let desktop = dir.expect("default_for_os should resolve when HOME is absolute");
            assert_eq!(
                desktop.dir().file_name().and_then(|n| n.to_str()),
                Some("Claude")
            );
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        assert_eq!(dir, None);
    }
}
