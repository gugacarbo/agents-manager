#![allow(dead_code)] // each test binary uses part of this.

use aes::Aes128;
use agents_manager_claude_accounts::desktop::{
    ClaudeDesktopDir, DesktopLaunch, DesktopProcessController, ProcessError,
};
use agents_manager_claude_accounts::source::{
    AccountProfile, QuotaApiClient, QuotaWindows, SourceError,
};
use agents_manager_claude_accounts::ssh_import::SshRunner;
use agents_manager_claude_accounts::switcher::ClaudeDesktopSwitcher;
use base64::{Engine, engine::general_purpose::STANDARD};
use cbc::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

pub const TOKEN_A: &str = "tok-acc-a";

pub fn write_file(path: &Path, data: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

pub fn config_of(account: &str) -> String {
    let payload = serde_json::json!({
        format!("acct:{account}|client:org:aud:user:profile"): {
            "token": format!("tok-{account}"),
            "expiresAt": 4_000_000_000_000_i64
        }
    });
    let mut key = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(b"peanuts", b"saltysalt", 1, &mut key);
    let cipher = cbc::Encryptor::<Aes128>::new(&key.into(), &[b' '; 16].into())
        .encrypt_padded_vec_mut::<Pkcs7>(&serde_json::to_vec(&payload).unwrap());
    let cache = STANDARD.encode([b"v10".as_slice(), cipher.as_slice()].concat());
    format!(r#"{{"lastKnownAccountUuid":"{account}","oauth:tokenCacheV2":"{cache}"}}"#)
}

#[derive(Default)]
pub struct FakeProcess {
    pub running: AtomicBool,
    quit_calls: AtomicUsize,
    pub start_calls: AtomicUsize,
    pub fail_start: AtomicBool,
}

impl FakeProcess {
    pub fn quits(&self) -> usize {
        self.quit_calls.load(Ordering::SeqCst)
    }
}

impl DesktopProcessController for FakeProcess {
    fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
    fn restart_launch(&self) -> DesktopLaunch {
        DesktopLaunch::default()
    }
    fn quit(&self) -> Result<(), ProcessError> {
        self.quit_calls.fetch_add(1, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
        Ok(())
    }
    fn start(&self, _exe: Option<&Path>, _args: &[String]) -> Result<(), ProcessError> {
        self.start_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_start.load(Ordering::SeqCst) {
            return Err(ProcessError::LaunchFailed);
        }
        self.running.store(true, Ordering::SeqCst);
        Ok(())
    }
}

pub type Hook = Box<dyn Fn() + Send + Sync>;

#[derive(Default)]
pub struct FakeApi {
    pub profiles: Mutex<HashMap<String, Result<AccountProfile, SourceError>>>,
    pub usage_calls: AtomicUsize,
    /// Runs inside `fetch_usage`, to act while a refresh is on the network.
    pub during_usage: Mutex<Option<Hook>>,
}

impl QuotaApiClient for FakeApi {
    fn fetch_profile(&self, token: &str) -> Result<AccountProfile, SourceError> {
        self.profiles
            .lock()
            .unwrap()
            .get(token)
            .cloned()
            .unwrap_or(Err(SourceError::Unauthenticated))
    }
    fn fetch_usage(&self, _token: &str) -> Result<QuotaWindows, SourceError> {
        self.usage_calls.fetch_add(1, Ordering::SeqCst);
        let hook = self.during_usage.lock().unwrap().take();
        if let Some(hook) = hook {
            hook();
        }
        Ok(QuotaWindows {
            five_hour: None,
            seven_day: None,
        })
    }
}

pub struct NoSsh;

impl SshRunner for NoSsh {
    fn run_python(&self, _: &str, _: &str, _: Duration) -> io::Result<Vec<u8>> {
        Err(io::Error::new(io::ErrorKind::TimedOut, "unreachable"))
    }
}

/// Desktop signed in to `acc-a`; `registered` accounts are saved in the store.
pub struct Env {
    pub _tmp: tempfile::TempDir,
    pub store: PathBuf,
    pub desktop: ClaudeDesktopDir,
    pub process: Arc<FakeProcess>,
    pub api: Arc<FakeApi>,
    pub switcher: Arc<ClaudeDesktopSwitcher>,
}

impl Env {
    pub fn new(registered: &[&str]) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join("store");
        let desktop = ClaudeDesktopDir::new(tmp.path().join("Claude"));
        write_file(&desktop.config_path(), config_of("acc-a").as_bytes());
        write_file(&desktop.cookie_files()[0], b"cookies-acc-a");

        let mut accounts = Vec::new();
        for id in registered {
            let profile = store.join("accounts").join(id);
            write_file(&profile.join("config.json"), config_of(id).as_bytes());
            write_file(&profile.join("Cookies"), format!("cookies-{id}").as_bytes());
            accounts.push(serde_json::json!({"uuid": id, "orgUuid": format!("org-{id}")}));
        }
        write_file(
            &store.join("state.json"),
            &serde_json::to_vec(&serde_json::json!({ "accounts": accounts })).unwrap(),
        );

        let process = Arc::new(FakeProcess::default());
        let api = Arc::new(FakeApi::default());
        let switcher = Arc::new(ClaudeDesktopSwitcher::new(
            store.clone(),
            desktop.clone(),
            process.clone(),
            api.clone(),
            Arc::new(NoSsh),
        ));
        Self {
            _tmp: tmp,
            store,
            desktop,
            process,
            api,
            switcher,
        }
    }

    /// A second switcher over the same folders, reading `clock` instead of the system time.
    pub fn switcher_with_clock(
        &self,
        clock: Arc<dyn Fn() -> SystemTime + Send + Sync>,
    ) -> ClaudeDesktopSwitcher {
        ClaudeDesktopSwitcher::new(
            self.store.clone(),
            self.desktop.clone(),
            self.process.clone(),
            self.api.clone(),
            Arc::new(NoSsh),
        )
        .with_clock(clock)
    }

    pub fn active(&self) -> Option<String> {
        self.desktop.active_account().unwrap()
    }

    pub fn cookies(&self) -> String {
        fs::read_to_string(&self.desktop.cookie_files()[0]).unwrap()
    }
}
