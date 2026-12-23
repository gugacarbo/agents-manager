#![allow(dead_code)] // each test binary uses part of this.

use aes::Aes128;
use agents_manager_claude_accounts::desktop::{
    DesktopLaunch, DesktopProcessController, ProcessError,
};
use agents_manager_claude_accounts::source::{
    AccountProfile, QuotaApiClient, QuotaWindows, SourceError,
};
use agents_manager_claude_accounts::ssh_import::SshRunner;
use base64::{Engine, engine::general_purpose::STANDARD};
use cbc::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
use std::collections::HashMap;
use std::fs::{self};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

pub fn write_file(path: &Path, data: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, data).unwrap();
}

pub fn encrypt_v10_token_cache(account: &str, token: &str, expires_at_ms: i64) -> String {
    let payload = serde_json::json!({
        format!("acct:{account}|client:org:aud:user:profile"): {
            "token": token,
            "expiresAt": expires_at_ms
        }
    });
    let plain = serde_json::to_vec(&payload).unwrap();
    let mut key = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(b"peanuts", b"saltysalt", 1, &mut key);
    let ciphertext = cbc::Encryptor::<Aes128>::new(&key.into(), &[b' '; 16].into())
        .encrypt_padded_vec_mut::<Pkcs7>(&plain);
    STANDARD.encode([b"v10".as_slice(), ciphertext.as_slice()].concat())
}

pub fn make_desktop_config(account: &str, token_cache: &str, zoom: f64) -> String {
    format!(
        "{{\n\t\"locale\": \"en-US\",\n\t\"oauth:tokenCache\": \"legacy\",\n\t\"nested\": {{\n\t\t\"z\": 1,\n\t\t\"a\": [\n\t\t\t1,\n\t\t\t2\n\t\t]\n\t}},\n\t\"lastKnownAccountUuid\": \"{account}\",\n\t\"oauth:tokenCacheV2\": \"{token_cache}\",\n\t\"zoom\": {zoom}\n}}"
    )
}

#[derive(Default)]
pub struct MockProcess {
    pub running: AtomicBool,
    pub launch: Mutex<DesktopLaunch>,
    pub quit_calls: AtomicUsize,
    pub start_calls: Mutex<Vec<(Option<PathBuf>, Vec<String>)>>,
    pub fail_quit: AtomicBool,
    pub fail_start: AtomicBool,
    pub sabotage_state_on_quit: AtomicBool,
    pub state_path: Mutex<Option<PathBuf>>,
}

impl MockProcess {
    pub fn new(running: bool) -> Self {
        Self {
            running: AtomicBool::new(running),
            launch: Mutex::new(DesktopLaunch {
                exe: Some(PathBuf::from("/usr/bin/claude-desktop")),
                args: vec!["--ozone-platform=wayland".into()],
            }),
            ..Self::default()
        }
    }
}

impl DesktopProcessController for MockProcess {
    fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    fn restart_launch(&self) -> DesktopLaunch {
        self.launch.lock().unwrap().clone()
    }

    fn quit(&self) -> Result<(), ProcessError> {
        self.quit_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_quit.load(Ordering::SeqCst) {
            return Err(ProcessError::QuitTimeout);
        }
        self.running.store(false, Ordering::SeqCst);
        if self.sabotage_state_on_quit.swap(false, Ordering::SeqCst)
            && let Some(path) = self.state_path.lock().unwrap().clone()
        {
            // Replace state.json with a directory so every later persist
            // fails, simulating a storage failure after the mutation.
            let _ = fs::remove_file(&path);
            let _ = fs::create_dir_all(&path);
        }
        Ok(())
    }

    fn start(&self, exe: Option<&Path>, args: &[String]) -> Result<(), ProcessError> {
        self.start_calls
            .lock()
            .unwrap()
            .push((exe.map(ToOwned::to_owned), args.to_vec()));
        if self.fail_start.load(Ordering::SeqCst) {
            return Err(ProcessError::LaunchFailed);
        }
        self.running.store(true, Ordering::SeqCst);
        Ok(())
    }
}

#[derive(Default)]
pub struct MockApi {
    pub profiles: Mutex<HashMap<String, Result<AccountProfile, SourceError>>>,
    pub usages: Mutex<HashMap<String, Result<QuotaWindows, SourceError>>>,
    pub usage_calls: Mutex<Vec<String>>,
}

impl QuotaApiClient for MockApi {
    fn fetch_profile(&self, token: &str) -> Result<AccountProfile, SourceError> {
        self.profiles
            .lock()
            .unwrap()
            .get(token)
            .cloned()
            .unwrap_or(Err(SourceError::Unauthenticated))
    }

    fn fetch_usage(&self, token: &str) -> Result<QuotaWindows, SourceError> {
        self.usage_calls.lock().unwrap().push(token.to_owned());
        self.usages
            .lock()
            .unwrap()
            .get(token)
            .cloned()
            .unwrap_or(Err(SourceError::Unauthenticated))
    }
}

#[derive(Default)]
pub struct MockSsh {
    pub responses: Mutex<HashMap<String, io::Result<Vec<u8>>>>,
    pub calls: Mutex<Vec<String>>,
    pub stdins: Mutex<HashMap<String, String>>,
}

impl SshRunner for MockSsh {
    fn run_python(&self, host: &str, stdin: &str, _timeout: Duration) -> io::Result<Vec<u8>> {
        self.calls.lock().unwrap().push(host.to_owned());
        self.stdins
            .lock()
            .unwrap()
            .insert(host.to_owned(), stdin.to_owned());
        match self.responses.lock().unwrap().get(host) {
            Some(Ok(bytes)) => Ok(bytes.clone()),
            Some(Err(err)) => Err(io::Error::new(err.kind(), err.to_string())),
            None => Err(io::Error::new(io::ErrorKind::TimedOut, "unreachable")),
        }
    }
}
