//! Sign-in address checks and opening the verification page.

pub(super) fn validate_verification_url(url: &str) -> Result<(), String> {
    let parsed =
        url::Url::parse(url).map_err(|_| "Meta returned an invalid sign-in address.".to_owned())?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("auth.meta.com")
        || parsed.port_or_known_default() != Some(443)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Meta returned an invalid sign-in address.".into());
    }
    Ok(())
}

pub(super) fn open_browser(url: &str) -> Result<(), String> {
    validate_verification_url(url)?;
    crate::open_url::open_external_url(url)
}
