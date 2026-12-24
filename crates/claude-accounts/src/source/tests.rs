use super::*;
use aes::Aes128;
use base64::{Engine, engine::general_purpose::STANDARD};
use cbc::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};

fn encrypt_os_crypt(prefix: &[u8; 3], password: &[u8], rounds: u32, plain: &[u8]) -> String {
    let mut key = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, b"saltysalt", rounds, &mut key);
    let ciphertext = cbc::Encryptor::<Aes128>::new(&key.into(), &[b' '; 16].into())
        .encrypt_padded_vec_mut::<Pkcs7>(plain);
    STANDARD.encode([prefix.as_slice(), ciphertext.as_slice()].concat())
}

#[test]
fn selects_only_unexpired_active_account_profile_token() {
    let cache = br#"{"acct:active|client:org:scope:user:profile":{"token":"fabricated","expiresAt":2000},"acct:other|client:org:scope:user:profile":{"token":"wrong","expiresAt":3000}}"#;
    assert_eq!(
        select_token(cache, "active", 1000).as_deref(),
        Ok("fabricated")
    );
    assert_eq!(
        select_token(cache, "active", 2000),
        Err(SourceError::TokenExpired)
    );
    assert_eq!(
        select_token(cache, "missing", 1000),
        Err(SourceError::Unauthenticated)
    );
}

#[test]
fn entries_cleared_by_desktop_do_not_hide_the_remaining_tokens() {
    // Desktop stores `null` for an entry whose renewal was refused.
    let cache = br#"{"acct:active|client:org:scope:user:inference user:profile":null,"acct:other|client:org:scope:user:profile":null,"acct:active|client:org:scope:user:profile":{"token":"fabricated","expiresAt":2000}}"#;
    assert_eq!(
        select_token(cache, "active", 1000).as_deref(),
        Ok("fabricated")
    );
    assert_eq!(
        select_token(cache, "other", 1000),
        Err(SourceError::TokenExpired)
    );
    assert_eq!(
        select_token(cache, "missing", 1000),
        Err(SourceError::Unauthenticated)
    );
}

#[test]
fn unreadable_entries_only_matter_when_no_token_is_usable() {
    let cache = br#"{"acct:active|client:org:scope:user:profile":{"token":"fabricated","expiresAt":2000},"acct:active|client:org:scope:user:profile user:x":{"token":1},"acct:other|client:org:scope:user:profile":{"token":1}}"#;
    assert_eq!(
        select_token(cache, "active", 1000).as_deref(),
        Ok("fabricated")
    );
    assert_eq!(
        select_token(cache, "other", 1000),
        Err(SourceError::Incompatible)
    );
}

#[test]
fn decrypts_v10_cache_and_rejects_unknown_prefix() {
    let encoded = encrypt_os_crypt(b"v10", b"peanuts", 1, br#"{"fixture":true}"#);
    let decoded_bytes = STANDARD.decode(&encoded).unwrap();
    assert_eq!(
        unix::decrypt_with_password_rounds(&decoded_bytes[3..], b"peanuts", 1).as_deref(),
        Ok(br#"{"fixture":true}"#.as_slice())
    );
    #[cfg(target_os = "linux")]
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
fn decrypts_macos_v10_cache_with_1003_iterations_and_rejects_invalid() {
    let encoded = encrypt_os_crypt(b"v10", b"safe-storage-secret", 1003, br#"{"macos":true}"#);
    assert_eq!(
        unix::decrypt_cache_macos_with_password(&encoded, b"safe-storage-secret").as_deref(),
        Ok(br#"{"macos":true}"#.as_slice())
    );
    assert_eq!(
        unix::decrypt_cache_macos_with_password(&encoded, b"wrong-secret"),
        Err(SourceError::Incompatible)
    );
    let v11 = encrypt_os_crypt(b"v11", b"safe-storage-secret", 1003, br#"{"macos":true}"#);
    assert_eq!(
        unix::decrypt_cache_macos_with_password(&v11, b"safe-storage-secret"),
        Err(SourceError::Incompatible)
    );
}

#[test]
fn parses_keyring_password_output_and_handles_missing_command() {
    assert_eq!(
        unix::parse_keyring_password(b"secret-pass\n".to_vec()).as_deref(),
        Ok(b"secret-pass".as_slice())
    );
    assert_eq!(
        unix::parse_keyring_password(b"\n".to_vec()),
        Err(SourceError::KeyringUnavailable)
    );
    assert_eq!(
        unix::parse_keyring_password(vec![b'a'; 4097]),
        Err(SourceError::KeyringUnavailable)
    );
    assert_eq!(
        unix::run_keyring_command("/nonexistent-keyring-binary-for-test", &[]),
        Err(SourceError::KeyringUnavailable)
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
