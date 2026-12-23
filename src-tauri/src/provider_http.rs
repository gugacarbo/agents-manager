//! Bounded HTTP for the provider APIs: no redirects or retries, fixed
//! timeouts and a capped response body.

use std::{io::Read, time::Duration};

use reqwest::StatusCode;

pub(crate) const MAX_RESPONSE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BodyError {
    Unreadable,
    TooLarge,
}

/// Reads a body of at most `limit` bytes.
pub(crate) fn read_bounded(reader: impl Read, limit: u64) -> Result<Vec<u8>, BodyError> {
    let mut bytes = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BodyError::Unreadable)?;
    if bytes.len() as u64 > limit {
        return Err(BodyError::TooLarge);
    }
    Ok(bytes)
}

/// One provider's HTTP client and the names its connection errors use.
pub(crate) struct ProviderHttp {
    pub client: reqwest::blocking::Client,
    name: &'static str,
    service: &'static str,
}

pub(crate) struct Response {
    pub status: StatusCode,
    pub body: Vec<u8>,
}

impl ProviderHttp {
    /// `service` names the destination of a failed connection and `name` the
    /// author of a bad response.
    pub(crate) fn new(
        name: &'static str,
        service: &'static str,
        timeout: Duration,
        user_agent: Option<&str>,
    ) -> Result<Self, String> {
        let mut builder = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(timeout)
            .connect_timeout(Duration::from_secs(5))
            .no_proxy();
        if let Some(user_agent) = user_agent {
            builder = builder.user_agent(user_agent);
        }
        let client = builder
            .build()
            .map_err(|_| format!("Could not prepare the {name} connection."))?;
        Ok(Self {
            client,
            name,
            service,
        })
    }

    pub(crate) fn send(
        &self,
        request: reqwest::blocking::RequestBuilder,
    ) -> Result<Response, String> {
        let response = request.send().map_err(|_| {
            format!(
                "Could not reach {}. Check the connection and try again.",
                self.service
            )
        })?;
        let status = response.status();
        let body = read_bounded(response, MAX_RESPONSE_BYTES).map_err(|error| match error {
            BodyError::Unreadable => format!("{} returned an unreadable response.", self.name),
            BodyError::TooLarge => {
                format!("{} returned a response that was too large.", self.name)
            }
        })?;
        Ok(Response { status, body })
    }

    /// The status and JSON body; a body that is not JSON reads as `Null`.
    pub(crate) fn send_json(
        &self,
        request: reqwest::blocking::RequestBuilder,
    ) -> Result<(StatusCode, serde_json::Value), String> {
        let response = self.send(request)?;
        let value = serde_json::from_slice(&response.body).unwrap_or_default();
        Ok((response.status, value))
    }
}

#[cfg(test)]
mod tests {
    use super::{BodyError, read_bounded};

    #[test]
    fn bodies_past_the_limit_are_rejected() {
        assert_eq!(read_bounded(&b"abc"[..], 3), Ok(b"abc".to_vec()));
        assert_eq!(read_bounded(&b"abcd"[..], 3), Err(BodyError::TooLarge));
        assert_eq!(
            read_bounded(std::io::repeat(b' '), 16),
            Err(BodyError::TooLarge)
        );
    }
}
