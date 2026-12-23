//! Calls to the fixed Meta hosts.

use super::*;

pub(super) trait MetaApi: Send + Sync {
    fn validate_api_key(&self, credential: &str) -> Result<(), String>;
    fn start_device_flow(&self) -> Result<(String, String, String, u64, u64), String>;
    fn poll_device_token(&self, device_code: &str) -> Result<DevicePoll, String>;
    fn refresh_access_token(&self, refresh_token: &str) -> Result<DevicePoll, String>;
    fn mint_key(&self, access_token: &str) -> Result<(String, MetaUsageSnapshot), String>;
}

pub(super) enum DevicePoll {
    Pending {
        slow_down: bool,
    },
    Approved {
        access_token: String,
        refresh_token: Option<String>,
        expires_in: Option<u64>,
    },
    Failed {
        message: String,
    },
}

pub(super) fn parse_device_poll(
    status: reqwest::StatusCode,
    value: &Value,
) -> Result<DevicePoll, String> {
    // Transient server/throttle responses are not terminal sign-in failures.
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        return Ok(DevicePoll::Pending { slow_down: true });
    }
    let error = parse_text(value.get("error"));
    match error.as_deref() {
        None => {
            let access_token = parse_text(value.get("access_token"))
                .ok_or_else(|| "Meta returned an incompatible sign-in response.".to_owned())?;
            Ok(DevicePoll::Approved {
                access_token,
                refresh_token: parse_text(value.get("refresh_token")),
                expires_in: parse_number(value.get("expires_in"))
                    .filter(|secs| *secs > 0.0)
                    .map(|secs| secs as u64),
            })
        }
        Some("authorization_pending") => Ok(DevicePoll::Pending { slow_down: false }),
        Some("slow_down") => Ok(DevicePoll::Pending { slow_down: true }),
        Some("access_denied") => Ok(DevicePoll::Failed {
            message: "Sign-in was denied. Start again to retry.".into(),
        }),
        Some("expired_token") => Ok(DevicePoll::Failed {
            message: "Sign-in expired. Start again to retry.".into(),
        }),
        Some("invalid_grant") => Ok(DevicePoll::Failed {
            message: "Meta rejected this sign-in. Start sign-in again.".into(),
        }),
        Some(_) => Ok(DevicePoll::Failed {
            message: "Sign-in could not be completed. Start again to retry.".into(),
        }),
    }
}

pub(super) struct HttpMetaApi {
    pub(super) client: reqwest::blocking::Client,
}

impl HttpMetaApi {
    pub(super) fn new() -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(25))
            .connect_timeout(Duration::from_secs(5))
            .no_proxy()
            .user_agent("muse-code/1.0.2")
            .build()
            .map_err(|_| "Could not prepare the Meta connection.".to_owned())?;
        Ok(Self { client })
    }

    pub(super) fn get_json(
        &self,
        url: &str,
        credential: &str,
    ) -> Result<(reqwest::StatusCode, Value), String> {
        let response = self
            .client
            .get(url)
            .bearer_auth(credential)
            .header("x-api-version", API_VERSION)
            .send()
            .map_err(|_| "Could not reach Meta. Check the connection and try again.".to_owned())?;
        let status = response.status();
        let mut bytes = Vec::new();
        response
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Meta returned an unreadable response.".to_owned())?;
        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            return Err("Meta returned a response that was too large.".into());
        }
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Ok((status, value))
    }

    pub(super) fn post_form(
        &self,
        url: &str,
        form: &[(&str, &str)],
    ) -> Result<(reqwest::StatusCode, Value), String> {
        let response = self
            .client
            .post(url)
            .header("x-api-version", API_VERSION)
            .form(form)
            .send()
            .map_err(|_| "Could not reach Meta. Check the connection and try again.".to_owned())?;
        let status = response.status();
        let mut bytes = Vec::new();
        response
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Meta returned an unreadable response.".to_owned())?;
        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            return Err("Meta returned a response that was too large.".into());
        }
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Ok((status, value))
    }

    pub(super) fn post_json(
        &self,
        url: &str,
        bearer: &str,
        body: &Value,
    ) -> Result<(reqwest::StatusCode, Value), String> {
        let response = self
            .client
            .post(url)
            .bearer_auth(bearer)
            .header("x-api-version", API_VERSION)
            .json(body)
            .send()
            .map_err(|_| "Could not reach Meta. Check the connection and try again.".to_owned())?;
        let status = response.status();
        let mut bytes = Vec::new();
        response
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Meta returned an unreadable response.".to_owned())?;
        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            return Err("Meta returned a response that was too large.".into());
        }
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Ok((status, value))
    }
}

impl MetaApi for HttpMetaApi {
    fn validate_api_key(&self, credential: &str) -> Result<(), String> {
        let (status, body) = self.get_json(&format!("{API_ORIGIN}{MODELS_PATH}"), credential)?;
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err("Meta rejected this key. Check the key and try again.".into());
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err("Meta is rate limiting this key. Try again later.".into());
        }
        if status == reqwest::StatusCode::PAYMENT_REQUIRED {
            return Err("Meta billing needs attention for this key.".into());
        }
        if !status.is_success() {
            return Err("Meta could not verify this key. Try again later.".into());
        }
        if !models_response_acceptable(&body) {
            return Err("Meta returned an incompatible response for this key.".into());
        }
        Ok(())
    }

    fn start_device_flow(&self) -> Result<(String, String, String, u64, u64), String> {
        let (status, value) = self.post_form(
            &format!("{AUTH_ORIGIN}{DEVICE_AUTHORIZATION_PATH}"),
            &[("client_id", CLIENT_ID)],
        )?;
        if !status.is_success() {
            return Err("Meta could not start sign-in. Try again later.".into());
        }
        let device_code = parse_text(value.get("device_code"))
            .ok_or_else(|| "Meta returned an incompatible sign-in response.".to_owned())?;
        let user_code = parse_text(value.get("user_code"))
            .ok_or_else(|| "Meta returned an incompatible sign-in response.".to_owned())?;
        let verification_url = parse_text(value.get("verification_uri_complete"))
            .or_else(|| parse_text(value.get("verification_uri")))
            .ok_or_else(|| "Meta returned an incompatible sign-in response.".to_owned())?;
        validate_verification_url(&verification_url)?;
        let interval = parse_number(value.get("interval")).unwrap_or(5.0).max(1.0) as u64;
        let expires_in = parse_number(value.get("expires_in"))
            .unwrap_or(600.0)
            .max(60.0) as u64;
        Ok((
            device_code,
            user_code,
            verification_url,
            interval,
            expires_in,
        ))
    }

    fn poll_device_token(&self, device_code: &str) -> Result<DevicePoll, String> {
        let (status, value) = self.post_form(
            &format!("{AUTH_ORIGIN}{DEVICE_TOKEN_PATH}"),
            &[
                ("grant_type", DEVICE_CODE_GRANT),
                ("client_id", CLIENT_ID),
                ("device_code", device_code),
            ],
        )?;
        parse_device_poll(status, &value)
    }

    fn refresh_access_token(&self, refresh_token: &str) -> Result<DevicePoll, String> {
        let (status, value) = self.post_form(
            &format!("{AUTH_ORIGIN}{DEVICE_TOKEN_PATH}"),
            &[
                ("grant_type", "refresh_token"),
                ("client_id", CLIENT_ID),
                ("refresh_token", refresh_token),
            ],
        )?;
        parse_device_poll(status, &value)
    }

    fn mint_key(&self, access_token: &str) -> Result<(String, MetaUsageSnapshot), String> {
        let (status, value) = self.post_json(
            &format!("{API_ORIGIN}{KEY_PATH}"),
            access_token,
            &json!({"onboard": true, "dca_token": access_token}),
        )?;
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err("Meta rejected this sign-in. Start sign-in again.".into());
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err("Meta is rate limiting sign-in checks. Try again later.".into());
        }
        if !status.is_success() {
            return Err("Meta could not read this account. Try again later.".into());
        }
        let mint = parse_mint_response(&value)?;
        if !mint.subscription_active {
            return Err("This Meta account has no active Muse Code subscription.".into());
        }
        let api_key = parse_text(value.get("api_key"))
            .ok_or_else(|| "Meta did not return a subscription key for this account.".to_owned())?;
        let five_hour = mint.five_hour.clone();
        let weekly = mint.weekly.clone();
        Ok((api_key, usage_from_mint(&mint, five_hour, weekly)))
    }
}
