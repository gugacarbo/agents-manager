//! Calls to the fixed Platon host, including the rate-limit probe.

use super::usage_parse::{parse_number, parse_usage_snapshot};
use super::*;
use crate::provider_http::{ProviderHttp, Response};

pub(super) fn header_number(headers: &reqwest::header::HeaderMap, name: &str) -> Option<f64> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .filter(|number: &f64| number.is_finite())
}

pub(super) fn parse_rate_limit_headers(
    headers: &reqwest::header::HeaderMap,
) -> PlatonRateLimitValues {
    PlatonRateLimitValues {
        requests_limit: header_number(headers, "x-ratelimit-api_key-limit-requests"),
        requests_remaining: header_number(headers, "x-ratelimit-api_key-remaining-requests"),
        tokens_limit: header_number(headers, "x-ratelimit-api_key-limit-tokens"),
        tokens_remaining: header_number(headers, "x-ratelimit-api_key-remaining-tokens"),
        max_parallel_requests_limit: header_number(
            headers,
            "x-ratelimit-api_key-limit-max_parallel_requests",
        ),
        max_parallel_requests_remaining: header_number(
            headers,
            "x-ratelimit-api_key-remaining-max_parallel_requests",
        ),
    }
}

pub(super) trait PlatonApi: Send + Sync {
    fn fetch_usage(&self, credential: &str) -> Result<PlatonUsageSnapshot, String>;
}

pub(super) trait RateLimitProbe {
    fn authenticated_models_available(&self, credential: &str) -> bool;
    fn public_free_model_available(&self) -> bool;
    fn infer_once(&self, credential: &str) -> (bool, PlatonRateLimitValues);
}

pub(super) struct HttpPlatonApi {
    http: ProviderHttp,
}

impl HttpPlatonApi {
    pub(super) fn new() -> Result<Self, String> {
        let http = ProviderHttp::new(
            "Platon",
            "the Platon service",
            Duration::from_secs(15),
            Some(concat!("AgentsManager/", env!("CARGO_PKG_VERSION"))),
        )?;
        Ok(Self { http })
    }

    pub(super) fn get(&self, path: &str, credential: Option<&str>) -> Result<Response, String> {
        let mut request = self.http.client.get(format!("{API_ORIGIN}{path}"));
        if let Some(credential) = credential {
            request = request.bearer_auth(credential);
        }
        self.http.send(request)
    }

    pub(super) fn authenticated_models_available(&self, credential: &str) -> bool {
        self.get("/v1/models", Some(credential))
            .ok()
            .filter(|response| response.status.is_success())
            .and_then(|response| serde_json::from_slice::<Value>(&response.body).ok())
            .is_some_and(|value| has_auto_free_model(&value))
    }

    pub(super) fn public_free_model_available(&self) -> bool {
        self.get("/api/public/models", None)
            .ok()
            .filter(|response| response.status.is_success())
            .and_then(|response| serde_json::from_slice::<Value>(&response.body).ok())
            .is_some_and(|value| public_auto_free_model_confirmed(&value))
    }
}

impl PlatonApi for HttpPlatonApi {
    fn fetch_usage(&self, credential: &str) -> Result<PlatonUsageSnapshot, String> {
        let Response { status, body, .. } = self.get("/usage/api/usage", Some(credential))?;
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err("Platon rejected this key. Check the key and try again.".to_owned());
        }
        if !status.is_success() {
            return Err("Platon could not return usage for this key. Try again later.".to_owned());
        }
        let value = serde_json::from_slice(&body)
            .map_err(|_| "Platon returned an incompatible usage response.".to_owned())?;
        let mut usage = parse_usage_snapshot(value)?;
        usage.key_alias = sanitize_label(usage.key_alias, credential);
        Ok(usage)
    }
}

impl RateLimitProbe for HttpPlatonApi {
    fn authenticated_models_available(&self, credential: &str) -> bool {
        HttpPlatonApi::authenticated_models_available(self, credential)
    }

    fn public_free_model_available(&self) -> bool {
        HttpPlatonApi::public_free_model_available(self)
    }

    fn infer_once(&self, credential: &str) -> (bool, PlatonRateLimitValues) {
        let response = self
            .http
            .client
            .post(format!("{API_ORIGIN}/v1/chat/completions"))
            .bearer_auth(credential)
            .json(&json!({
                "model":"auto-free",
                "messages":[{"role":"user","content":"Reply OK"}],
                "max_tokens":1,
                "stream":false
            }))
            .send();
        match response {
            Ok(response) => (
                response.status().is_success(),
                parse_rate_limit_headers(response.headers()),
            ),
            Err(_) => (false, PlatonRateLimitValues::default()),
        }
    }
}

pub(super) fn sample_rate_limits_with(
    probe: &impl RateLimitProbe,
    credential: &str,
) -> PlatonRateLimitSnapshot {
    let models_available = probe.authenticated_models_available(credential);
    let public_free_models_available = probe.public_free_model_available();
    let mut snapshot = PlatonRateLimitSnapshot {
        sampled_at: now_rfc3339(),
        models_available,
        public_free_models_available,
        inference_attempted: false,
        inference_succeeded: false,
        limits: PlatonRateLimitValues::default(),
    };
    if models_available && public_free_models_available {
        snapshot.inference_attempted = true;
        (snapshot.inference_succeeded, snapshot.limits) = probe.infer_once(credential);
        snapshot.sampled_at = now_rfc3339();
    }
    snapshot
}

pub(super) fn has_auto_free_model(value: &Value) -> bool {
    find_model_entries(value).any(|entry| model_name(entry) == Some("auto-free"))
}

pub(super) fn public_auto_free_model_confirmed(value: &Value) -> bool {
    if value.get("stale").and_then(Value::as_bool) != Some(false) {
        return false;
    }
    find_model_entries(value).any(|entry| {
        if model_name(entry) != Some("auto-free")
            || entry.get("status").and_then(Value::as_str) != Some("available")
        {
            return false;
        }
        let Some(pricing) = entry.get("pricing").and_then(Value::as_object) else {
            return false;
        };
        if pricing.get("free").and_then(Value::as_bool) != Some(true)
            || !["input", "output", "cache_read"]
                .iter()
                .all(|key| parse_number(pricing.get(*key)) == Some(0.0))
            || pricing.get("divergent").and_then(Value::as_bool) == Some(true)
        {
            return false;
        }
        pricing.iter().all(|(name, value)| {
            ["free", "unit", "divergent"].contains(&name.as_str())
                || value.as_f64().is_none_or(|amount| amount == 0.0)
        })
    })
}

pub(super) fn model_name(entry: &Value) -> Option<&str> {
    entry
        .get("id")
        .or_else(|| entry.get("model"))
        .or_else(|| entry.get("name"))
        .and_then(Value::as_str)
}

pub(super) fn find_model_entries(value: &Value) -> impl Iterator<Item = &Value> {
    value
        .get("data")
        .or_else(|| value.get("models"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
}
