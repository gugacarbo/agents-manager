//! Quota refresh for one Meta account.

use std::time::Instant;

use super::*;

pub(super) fn refresh_account_inner(
    state: &MetaAccountsState,
    account_id: &str,
    force: bool,
) -> Result<MetaAccount, String> {
    let api = HttpMetaApi::new()?;
    refresh_with(&MetaEnv::production(&api)?, state, account_id, force)
}

pub(super) fn refresh_with(
    env: &MetaEnv<'_>,
    state: &MetaAccountsState,
    account_id: &str,
    force: bool,
) -> Result<MetaAccount, String> {
    let freshness_key = format!("meta:{account_id}");
    if !force && !crate::quota_freshness::claim_automatic(&freshness_key) {
        return env.find(account_id);
    }
    let account = get_account(&env.read()?, account_id)?;
    let previous = previous_session(account_id);
    let fail = |message: String| -> Result<MetaAccount, String> {
        let stale = previous.usage.is_some();
        let _ = save_session(
            account_id,
            SessionAccount {
                usage: previous.usage.clone(),
                stale,
                error: Some(message.clone()),
            },
        );
        let mut account = account.clone();
        if is_login_required_error(&message) {
            account.status = MetaAccountStatus::LoginRequired;
            env.persist_status(account_id, MetaAccountStatus::LoginRequired);
        }
        Ok(MetaAccount {
            id: account.id,
            name: account.name,
            credential_source: account.credential_source,
            status: account.status,
            email: account.email,
            usage: previous.usage.clone(),
            stale,
            error: Some(message),
        })
    };

    let credential = match env.credential_for(&account) {
        Ok(credential) => credential,
        Err(message) => return fail(message),
    };
    match account.credential_source {
        MetaCredentialSource::OAuth => {
            {
                let mut inner = match state.inner.lock() {
                    Ok(inner) => inner,
                    Err(_) => return fail("Meta account data is unavailable.".into()),
                };
                if let Some(last) = inner.last_key_call.get(account_id)
                    && last.elapsed() < MIN_KEY_CALL_INTERVAL
                {
                    // A cache hit after a successful call is not an error:
                    // return the current snapshot. Only a recorded failure
                    // is replayed as one.
                    let last_error = inner.last_key_error.get(account_id).cloned();
                    let last_success_fresh = inner
                        .last_key_success
                        .get(account_id)
                        .is_some_and(|at| at.elapsed() < MIN_KEY_CALL_INTERVAL);
                    drop(inner);
                    if last_success_fresh && last_error.is_none() {
                        return env.find(account_id);
                    }
                    return fail(
                        last_error
                            .unwrap_or_else(|| "Meta usage was refreshed recently.".to_owned()),
                    );
                }
                inner
                    .last_key_call
                    .insert(account_id.to_owned(), Instant::now());
            }
            // Expired access token with a stored refresh token: renew it
            // first; on any failure fall back to the stored access token
            // so the mint surfaces the real error (e.g. loginRequired).
            let credential = if oauth_token_expired(&account)
                && let Some(refresh_token) = env
                    .secrets
                    .lookup_optional(&refresh_secret_key(account_id))
                    .ok()
                    .flatten()
            {
                match env.api.refresh_access_token(&refresh_token) {
                    Ok(DevicePoll::Approved {
                        access_token,
                        refresh_token: new_refresh,
                        expires_in,
                    }) => {
                        // The server may have rotated the refresh token, so it
                        // is saved first; the expiry only moves once both are.
                        let saved = new_refresh
                            .as_deref()
                            .map_or(Ok(()), |new_refresh| {
                                env.secrets.store(
                                    &refresh_secret_key(account_id),
                                    "Meta refresh token",
                                    new_refresh,
                                )
                            })
                            .and_then(|()| {
                                env.secrets.store(account_id, "Meta API key", &access_token)
                            })
                            .and_then(|()| {
                                env.update(|registry| {
                                    if let Some(stored) = registry
                                        .accounts
                                        .iter_mut()
                                        .find(|item| item.id == account_id)
                                    {
                                        stored.oauth_expires_at = oauth_expiry(expires_in);
                                    }
                                    Ok(())
                                })
                            });
                        if let Err(error) = saved {
                            let message =
                                format!("The renewed Meta sign-in could not be saved. {error}");
                            if let Ok(mut inner) = state.inner.lock() {
                                inner.last_key_success.remove(account_id);
                                inner
                                    .last_key_error
                                    .insert(account_id.to_owned(), message.clone());
                            }
                            return fail(message);
                        }
                        access_token
                    }
                    _ => credential.clone(),
                }
            } else {
                credential.clone()
            };
            match env.api.mint_key(&credential).map(|(_key, usage)| usage) {
                Ok(usage) => {
                    if let Ok(mut inner) = state.inner.lock() {
                        inner.last_key_error.remove(account_id);
                        inner
                            .last_key_success
                            .insert(account_id.to_owned(), Instant::now());
                    }
                    let email = usage.email.clone();
                    let _ = save_session(
                        account_id,
                        SessionAccount {
                            usage: Some(usage),
                            stale: false,
                            ..SessionAccount::default()
                        },
                    );
                    crate::quota_freshness::record_success(&freshness_key);
                    env.update(|registry| {
                        if let Some(stored) = registry
                            .accounts
                            .iter_mut()
                            .find(|item| item.id == account_id)
                        {
                            stored.email = email;
                            stored.status = MetaAccountStatus::Ready;
                        }
                        Ok(())
                    })?;
                    env.find(account_id)
                }
                Err(message) => {
                    {
                        let mut inner = match state.inner.lock() {
                            Ok(inner) => inner,
                            Err(_) => return fail(message),
                        };
                        inner.last_key_success.remove(account_id);
                        inner
                            .last_key_error
                            .insert(account_id.to_owned(), message.clone());
                    }
                    fail(message)
                }
            }
        }
        MetaCredentialSource::Environment | MetaCredentialSource::SecretService => {
            match env.api.validate_api_key(&credential) {
                Ok(()) => {
                    if let Ok(mut inner) = state.inner.lock() {
                        inner.last_key_error.remove(account_id);
                        inner
                            .last_key_success
                            .insert(account_id.to_owned(), Instant::now());
                    }
                    env.persist_status(account_id, MetaAccountStatus::Ready);
                    let usage = previous
                        .usage
                        .clone()
                        .filter(|usage| usage.billing_kind == "payAsYouGo")
                        .unwrap_or_else(payg_usage);
                    let _ = save_session(
                        account_id,
                        SessionAccount {
                            usage: Some(usage),
                            stale: false,
                            ..SessionAccount::default()
                        },
                    );
                    crate::quota_freshness::record_success(&freshness_key);
                    env.find(account_id)
                }
                Err(message) => fail(message),
            }
        }
    }
}
