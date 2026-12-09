use chrono::DateTime;
use serde::Deserialize;
use std::collections::HashMap;
use std::fmt;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountProfile {
    pub uuid: String,
    pub org_uuid: String,
    pub display_name: String,
    pub email: String,
    pub plan: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuotaWindow {
    pub utilization: Option<f64>,
    pub resets_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuotaWindows {
    pub five_hour: Option<QuotaWindow>,
    pub seven_day: Option<QuotaWindow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceError {
    Unauthenticated,
    KeyringUnavailable,
    RateLimited { retry_after_secs: Option<u64> },
    Unavailable,
    Incompatible,
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unauthenticated => write!(f, "sign-in expired or missing"),
            Self::KeyringUnavailable => write!(f, "desktop keyring unavailable"),
            Self::RateLimited { .. } => write!(f, "rate limited"),
            Self::Unavailable => write!(f, "source unavailable"),
            Self::Incompatible => write!(f, "incompatible token or API response"),
        }
    }
}

impl std::error::Error for SourceError {}

/// Abstraction over Anthropic OAuth profile and usage endpoints for testing.
pub trait QuotaApiClient: Send + Sync {
    fn fetch_profile(&self, token: &str) -> Result<AccountProfile, SourceError>;
    fn fetch_usage(&self, token: &str) -> Result<QuotaWindows, SourceError>;
}

#[derive(Deserialize)]
struct TokenEntry {
    token: String,
    #[serde(rename = "expiresAt")]
    expires_at: i64,
}

/// Selects the freshest unexpired `user:profile` OAuth token for `account` from decrypted cache JSON.
pub fn select_token(data: &[u8], account: &str, now_ms: i64) -> Result<String, SourceError> {
    let entries: HashMap<String, TokenEntry> =
        serde_json::from_slice(data).map_err(|_| SourceError::Incompatible)?;
    let prefix = format!("acct:{account}|");
    entries
        .into_iter()
        .filter(|(k, v)| {
            k.starts_with(&prefix)
                && k.split(':').any(|part| part == "user")
                && k.contains("user:profile")
                && v.expires_at > now_ms
                && !v.token.is_empty()
        })
        .max_by_key(|(_, v)| v.expires_at)
        .map(|(_, v)| v.token)
        .ok_or(SourceError::Unauthenticated)
}

#[derive(Deserialize)]
struct RawProfile {
    account: RawProfileAccount,
    #[serde(default)]
    organization: Option<RawProfileOrganization>,
}

#[derive(Deserialize)]
struct RawProfileAccount {
    uuid: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    has_claude_max: bool,
    #[serde(default)]
    has_claude_pro: bool,
}

#[derive(Deserialize, Default)]
struct RawProfileOrganization {
    #[serde(default)]
    uuid: Option<String>,
    #[serde(default)]
    organization_type: Option<String>,
}

fn format_plan(org_type: Option<&str>, has_max: bool, has_pro: bool) -> String {
    if let Some(raw) = org_type {
        let stripped = raw.strip_prefix("claude_").unwrap_or(raw);
        if matches!(stripped, "max" | "pro" | "team" | "enterprise") {
            let mut chars = stripped.chars();
            if let Some(first) = chars.next() {
                return format!("{}{}", first.to_ascii_uppercase(), chars.as_str());
            }
        }
    }
    if has_max {
        return "Max".to_owned();
    }
    if has_pro {
        return "Pro".to_owned();
    }
    String::new()
}

pub fn parse_profile(bytes: &[u8]) -> Result<AccountProfile, SourceError> {
    let raw: RawProfile = serde_json::from_slice(bytes).map_err(|_| SourceError::Incompatible)?;
    if raw.account.uuid.trim().is_empty() {
        return Err(SourceError::Incompatible);
    }
    let org = raw.organization.unwrap_or_default();
    let plan = format_plan(
        org.organization_type.as_deref(),
        raw.account.has_claude_max,
        raw.account.has_claude_pro,
    );
    Ok(AccountProfile {
        uuid: raw.account.uuid,
        org_uuid: org.uuid.unwrap_or_default(),
        display_name: raw.account.display_name.unwrap_or_default(),
        email: raw.account.email.unwrap_or_default(),
        plan,
    })
}

#[derive(Deserialize)]
struct RawUsage {
    five_hour: Option<RawWindow>,
    seven_day: Option<RawWindow>,
}

#[derive(Deserialize)]
struct RawWindow {
    utilization: Option<f64>,
    resets_at: Option<String>,
}

pub fn parse_usage(bytes: &[u8]) -> Result<QuotaWindows, SourceError> {
    let usage: RawUsage = serde_json::from_slice(bytes).map_err(|_| SourceError::Incompatible)?;
    let convert = |w: RawWindow| -> Result<QuotaWindow, SourceError> {
        let resets_at = match w.resets_at.filter(|s| !s.is_empty()) {
            Some(time) => {
                DateTime::parse_from_rfc3339(&time).map_err(|_| SourceError::Incompatible)?;
                Some(time)
            }
            None => None,
        };
        Ok(QuotaWindow {
            utilization: w.utilization,
            resets_at,
        })
    };
    Ok(QuotaWindows {
        five_hour: usage.five_hour.map(convert).transpose()?,
        seven_day: usage.seven_day.map(convert).transpose()?,
    })
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::desktop::token_cache_of;
    use aes::Aes128;
    use agents_manager_core::host_command::HostCommandExt;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use cbc::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    const MAX_RESPONSE_BYTES: u64 = 1024 * 1024;

    fn decrypt_with_password(ciphertext: &[u8], password: &[u8]) -> Result<Vec<u8>, SourceError> {
        let mut key = [0u8; 16];
        pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, b"saltysalt", 1, &mut key);
        cbc::Decryptor::<Aes128>::new(&key.into(), &[b' '; 16].into())
            .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
            .map_err(|_| SourceError::Incompatible)
    }

    fn lookup_keyring_password() -> Result<Vec<u8>, SourceError> {
        // secret-tool queries the user's Secret Service; never pass or log secrets.
        let output = Command::new("timeout")
            .host_env()
            .args(["10s", "secret-tool", "lookup", "application", "Claude"])
            .stderr(Stdio::null())
            .output()
            .map_err(|_| SourceError::KeyringUnavailable)?;
        if !output.status.success() || output.stdout.len() > 4096 {
            return Err(SourceError::KeyringUnavailable);
        }
        let mut password = output.stdout;
        if password.last() == Some(&b'\n') {
            password.pop();
        }
        if password.is_empty() {
            return Err(SourceError::KeyringUnavailable);
        }
        Ok(password)
    }

    /// Decrypts Electron/Chromium `os_crypt` `v10`/`v11` base64 token cache values.
    pub fn decrypt_cache(cache: &str) -> Result<Vec<u8>, SourceError> {
        let bytes = STANDARD
            .decode(cache)
            .map_err(|_| SourceError::Incompatible)?;
        let (version, ciphertext) = bytes.split_at_checked(3).ok_or(SourceError::Incompatible)?;
        match version {
            b"v10" => decrypt_with_password(ciphertext, b"peanuts"),
            b"v11" => {
                let password = lookup_keyring_password()?;
                decrypt_with_password(ciphertext, &password)
                    .or_else(|_| decrypt_with_password(ciphertext, b""))
            }
            _ => Err(SourceError::Incompatible),
        }
    }

    /// Reads, decrypts, and selects an unexpired `user:profile` OAuth token from `config_path`.
    /// Does not require Claude Desktop to be closed.
    pub fn access_token_from_config(
        config_path: &Path,
        account: &str,
        now_ms: i64,
    ) -> Result<String, SourceError> {
        let cache = match token_cache_of(config_path) {
            Ok(cache) => cache,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(SourceError::Unauthenticated);
            }
            Err(_) => return Err(SourceError::Incompatible),
        };
        let plain = decrypt_cache(&cache)?;
        select_token(&plain, account, now_ms)
    }

    /// Blocking HTTPS client for Anthropic OAuth profile and usage endpoints.
    /// Does not enforce `ensure_closed()` so quotas can be read while Desktop runs.
    pub struct HttpQuotaApiClient {
        client: reqwest::blocking::Client,
    }

    impl HttpQuotaApiClient {
        pub fn new() -> Result<Self, SourceError> {
            let client = reqwest::blocking::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(15))
                .connect_timeout(Duration::from_secs(5))
                .no_proxy()
                .build()
                .map_err(|_| SourceError::Unavailable)?;
            Ok(Self { client })
        }

        fn get(&self, token: &str, path: &str) -> Result<Vec<u8>, SourceError> {
            let response = self
                .client
                .get(format!("https://api.anthropic.com{path}"))
                .bearer_auth(token)
                .header("anthropic-beta", "oauth-2025-04-20")
                .header("user-agent", "agents-manager")
                .send()
                .map_err(|_| SourceError::Unavailable)?;
            match response.status().as_u16() {
                200 => {}
                401 | 403 => return Err(SourceError::Unauthenticated),
                429 => {
                    let retry_after_secs = response
                        .headers()
                        .get(reqwest::header::RETRY_AFTER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.trim().parse::<u64>().ok());
                    return Err(SourceError::RateLimited { retry_after_secs });
                }
                _ => return Err(SourceError::Unavailable),
            }
            let mut bytes = Vec::new();
            response
                .take(MAX_RESPONSE_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| SourceError::Unavailable)?;
            if bytes.len() as u64 > MAX_RESPONSE_BYTES {
                return Err(SourceError::Incompatible);
            }
            Ok(bytes)
        }
    }

    impl QuotaApiClient for HttpQuotaApiClient {
        fn fetch_profile(&self, token: &str) -> Result<AccountProfile, SourceError> {
            let bytes = self.get(token, "/api/oauth/profile")?;
            parse_profile(&bytes)
        }

        fn fetch_usage(&self, token: &str) -> Result<QuotaWindows, SourceError> {
            let bytes = self.get(token, "/api/oauth/usage")?;
            parse_usage(&bytes)
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::{HttpQuotaApiClient, access_token_from_config, decrypt_cache};

#[cfg(not(target_os = "linux"))]
pub fn access_token_from_config(
    _config_path: &Path,
    _account: &str,
    _now_ms: i64,
) -> Result<String, SourceError> {
    Err(SourceError::Unavailable)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use aes::Aes128;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use cbc::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};

    #[test]
    fn selects_only_unexpired_active_account_profile_token() {
        let cache = br#"{"acct:active|client:org:scope:user:profile":{"token":"fabricated","expiresAt":2000},"acct:other|client:org:scope:user:profile":{"token":"wrong","expiresAt":3000}}"#;
        assert_eq!(
            select_token(cache, "active", 1000).as_deref(),
            Ok("fabricated")
        );
        assert_eq!(
            select_token(cache, "active", 2000),
            Err(SourceError::Unauthenticated)
        );
        assert_eq!(
            select_token(cache, "missing", 1000),
            Err(SourceError::Unauthenticated)
        );
    }

    #[test]
    fn decrypts_v10_cache_and_rejects_unknown_prefix() {
        let mut key = [0u8; 16];
        pbkdf2::pbkdf2_hmac::<sha1::Sha1>(b"peanuts", b"saltysalt", 1, &mut key);
        let ciphertext = cbc::Encryptor::<Aes128>::new(&key.into(), &[b' '; 16].into())
            .encrypt_padded_vec_mut::<Pkcs7>(br#"{"fixture":true}"#);
        let encoded = STANDARD.encode([b"v10".as_slice(), ciphertext.as_slice()].concat());
        assert_eq!(
            decrypt_cache(&encoded).as_deref(),
            Ok(br#"{"fixture":true}"#.as_slice())
        );
        assert_eq!(
            decrypt_cache(&STANDARD.encode(b"v99invalid")),
            Err(SourceError::Incompatible)
        );
    }

    #[test]
    fn parses_profile_plan_and_partial_usage() {
        let profile = parse_profile(
            br#"{"account":{"uuid":"u1","display_name":"Alice","email":"a@example.com"},"organization":{"uuid":"o1","organization_type":"claude_max"}}"#,
        );
        assert_eq!(
            profile,
            Ok(AccountProfile {
                uuid: "u1".into(),
                org_uuid: "o1".into(),
                display_name: "Alice".into(),
                email: "a@example.com".into(),
                plan: "Max".into(),
            })
        );
        let usage = parse_usage(
            br#"{"five_hour":{"utilization":0},"seven_day":{"resets_at":"2026-11-30T22:00:00Z"}}"#,
        );
        assert!(matches!(
            usage,
            Ok(QuotaWindows {
                five_hour: Some(QuotaWindow {
                    utilization: Some(0.0),
                    resets_at: None
                }),
                seven_day: Some(QuotaWindow {
                    utilization: None,
                    resets_at: Some(_)
                })
            })
        ));
        assert_eq!(
            parse_usage(br#"{"seven_day":{"resets_at":"invalid-date"}}"#),
            Err(SourceError::Incompatible)
        );
    }
}
