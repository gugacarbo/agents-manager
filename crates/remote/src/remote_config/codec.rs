//! Base64, content hashing and wire names.

use agents_manager_core::{
    domain::{AgentKind, ConfigCategory},
    error::CoreError,
};
use sha2::{Digest, Sha256};

use super::err;

pub(super) fn hash(s: &[u8]) -> String {
    format!("{:x}", Sha256::digest(s))
}

pub(super) fn decode_base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub(super) fn decode_base64(input: &str) -> Result<Vec<u8>, CoreError> {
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

pub(super) fn agent_str(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::ClaudeCode => "claude-code",
        AgentKind::Codex => "codex",
        AgentKind::Antigravity => "antigravity",
    }
}

pub(super) fn category_str(category: ConfigCategory) -> &'static str {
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
