//! Calls to the fixed OpenRouter hosts.

use super::*;

pub(super) trait OpenRouterApi: Send + Sync {
    fn fetch_key(&self, credential: &str) -> Result<KeySnapshot, String>;
    fn exchange_code(&self, code: &str, verifier: &str) -> Result<String, String>;
}

pub(super) struct HttpOpenRouterApi {
    pub(super) client: reqwest::blocking::Client,
}

impl HttpOpenRouterApi {
    pub(super) fn new() -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(25))
            .connect_timeout(Duration::from_secs(5))
            .no_proxy()
            .build()
            .map_err(|_| "Could not prepare the OpenRouter connection.".to_owned())?;
        Ok(Self { client })
    }

    pub(super) fn read_json(
        &self,
        request: reqwest::blocking::RequestBuilder,
    ) -> Result<(reqwest::StatusCode, Value), String> {
        let response = request.send().map_err(|_| {
            "Could not reach OpenRouter. Check the connection and try again.".to_owned()
        })?;
        let status = response.status();
        let mut bytes = Vec::new();
        response
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "OpenRouter returned an unreadable response.".to_owned())?;
        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            return Err("OpenRouter returned a response that was too large.".into());
        }
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Ok((status, value))
    }
}

impl OpenRouterApi for HttpOpenRouterApi {
    // Key validation only: this endpoint never runs inference.
    fn fetch_key(&self, credential: &str) -> Result<KeySnapshot, String> {
        let credential = normalize_credential(credential)?;
        let (status, value) = self.read_json(
            self.client
                .get(format!("{API_ORIGIN}{KEY_PATH}"))
                .bearer_auth(credential),
        )?;
        parse_key_response(status, &value)
    }

    fn exchange_code(&self, code: &str, verifier: &str) -> Result<String, String> {
        let (status, value) = self.read_json(
            self.client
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
