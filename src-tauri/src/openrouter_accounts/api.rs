//! Calls to the fixed OpenRouter hosts.

use super::*;
use crate::provider_http::ProviderHttp;

pub(super) trait OpenRouterApi: Send + Sync {
    fn fetch_key(&self, credential: &str) -> Result<KeySnapshot, String>;
    fn exchange_code(&self, code: &str, verifier: &str) -> Result<String, String>;
}

pub(super) struct HttpOpenRouterApi {
    http: ProviderHttp,
}

impl HttpOpenRouterApi {
    pub(super) fn new() -> Result<Self, String> {
        let http = ProviderHttp::new("OpenRouter", "OpenRouter", Duration::from_secs(25), None)?;
        Ok(Self { http })
    }
}

impl OpenRouterApi for HttpOpenRouterApi {
    // Key validation only: this endpoint never runs inference.
    fn fetch_key(&self, credential: &str) -> Result<KeySnapshot, String> {
        let credential = normalize_credential(credential)?;
        let (status, value) = self.http.send_json(
            self.http
                .client
                .get(format!("{API_ORIGIN}{KEY_PATH}"))
                .bearer_auth(credential),
        )?;
        parse_key_response(status, &value)
    }

    fn exchange_code(&self, code: &str, verifier: &str) -> Result<String, String> {
        let (status, value) = self.http.send_json(
            self.http
                .client
                .post(format!("{API_ORIGIN}{EXCHANGE_PATH}"))
                .json(&json!({
                    "code": code,
                    "code_verifier": verifier,
                    "code_challenge_method": "S256",
                })),
        )?;
        parse_exchange_response(status, &value)
    }
}
