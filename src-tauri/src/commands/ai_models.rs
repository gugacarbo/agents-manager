use std::io::Read as _;

#[tauri::command]
#[specta::specta]
pub async fn fetch_ai_models() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let api_key = read_ai_key()?.ok_or("Artificial Analysis is not configured.")?;
        if api_key.trim().is_empty() {
            return Err("An Artificial Analysis API key is required.".to_owned());
        }
        let mut key_header = reqwest::header::HeaderValue::from_str(api_key.trim())
            .map_err(|_| "Invalid API key.".to_owned())?;
        key_header.set_sensitive(true);
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            // Same as the account providers: the key never goes through an ambient proxy.
            .no_proxy()
            .build()
            .map_err(|_| "Could not initialize the HTTP client.".to_owned())?;
        let deadline = std::time::Instant::now() + FETCH_DEADLINE;
        let mut models = Vec::new();
        for page in 1..=MAX_PAGES {
            if std::time::Instant::now() >= deadline {
                return Err("Artificial Analysis took too long to respond.".to_owned());
            }
            let response = client
                .get("https://artificialanalysis.ai/api/v2/language/models/free")
                .header("x-api-key", key_header.clone())
                .query(&[("page", page)])
                .send()
                .map_err(|_| "Could not connect to Artificial Analysis.".to_owned())?;
            if !response.status().is_success() {
                return Err(format!(
                    "Artificial Analysis returned HTTP {}.",
                    response.status()
                ));
            }
            let bytes = read_limited(response)?;
            let body: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|_| "Invalid API response.".to_owned())?;
            let data = body["data"].as_array().ok_or("Invalid model catalog.")?;
            models.extend(data.iter().cloned());
            if body["pagination"]["has_more"].as_bool() != Some(true) {
                break;
            }
        }
        serde_json::to_string(&models).map_err(|_| "Could not serialize model catalog.".to_owned())
    })
    .await
    .map_err(|_| "Model request failed.".to_owned())?
}

const MAX_PAGES: u32 = 100;
const MAX_PAGE_BYTES: u64 = 4 * 1024 * 1024;
const FETCH_DEADLINE: std::time::Duration = std::time::Duration::from_secs(120);

fn read_limited(reader: impl std::io::Read) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_PAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Invalid API response.".to_owned())?;
    if bytes.len() as u64 > MAX_PAGE_BYTES {
        return Err("Artificial Analysis returned a response that was too large.".to_owned());
    }
    Ok(bytes)
}

const APPLICATION: &str = "agents-manager-artificial-analysis";
const ACCOUNT: &str = "api-key";

fn read_ai_key() -> Result<Option<String>, String> {
    #[cfg(unix)]
    {
        crate::secret_store::lookup_optional(APPLICATION, ACCOUNT)
    }
    #[cfg(not(unix))]
    {
        Err("System keyring is unavailable.".to_owned())
    }
}

#[tauri::command]
#[specta::specta]
pub async fn ai_key_configured() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(|| read_ai_key().map(|key| key.is_some()))
        .await
        .map_err(|_| "Could not read system keyring.".to_owned())?
}

// Leave room for the newline emitted by the system keyring tools.
const MAX_API_KEY_BYTES: usize = 16 * 1024 - 2;

fn validate_api_key(key: &str) -> Result<(), String> {
    let trimmed = key.trim();
    if trimmed.is_empty()
        || key.len() > MAX_API_KEY_BYTES
        || key.chars().any(char::is_control)
        || !trimmed.bytes().all(|byte| byte.is_ascii_graphic())
    {
        return Err("Invalid API key.".to_owned());
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn save_ai_key(api_key: String) -> Result<(), String> {
    validate_api_key(&api_key)?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(unix)]
        {
            crate::secret_store::store(
                APPLICATION,
                ACCOUNT,
                "Artificial Analysis API key",
                api_key.trim(),
            )
        }
        #[cfg(not(unix))]
        {
            let _ = api_key;
            Err("System keyring is unavailable.".to_owned())
        }
    })
    .await
    .map_err(|_| "Could not save system keyring.".to_owned())?
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{MAX_API_KEY_BYTES, read_limited, validate_api_key};

    #[test]
    fn pages_larger_than_the_limit_are_rejected() {
        let page = vec![b'{'; 1024];
        assert_eq!(read_limited(page.as_slice()).unwrap().len(), 1024);
        assert!(read_limited(std::io::repeat(b' ')).is_err());
    }

    #[test]
    fn rejects_invalid_keys_before_storage() {
        for key in ["", "  ", "abc\n", "a\0b", "a b", "á"] {
            assert!(validate_api_key(key).is_err());
        }
        assert!(validate_api_key(&"a".repeat(MAX_API_KEY_BYTES + 1)).is_err());
        assert!(validate_api_key(&"a".repeat(MAX_API_KEY_BYTES)).is_ok());
        assert!(validate_api_key("  valid-key_123  ").is_ok());
    }
}
