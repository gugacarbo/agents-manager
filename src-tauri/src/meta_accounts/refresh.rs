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

/// Runs `write` under the registry lock only while the account still exists
/// and has not been signed in again since `generation` was read. Returns
/// `false` when the refresh was superseded, in which case nothing was written.
fn write_if_current(
    env: &MetaEnv<'_>,
    state: &MetaAccountsState,
    account_id: &str,
    generation: u64,
    write: impl FnOnce(&mut Registry) -> Result<(), String>,
) -> Result<bool, String> {
    env.update(|registry| {
        let exists = registry.accounts.iter().any(|item| item.id == account_id);
        if !exists || state.sign_in_generation(account_id) != generation {
            return Ok(false);
        }
        write(registry)?;
        Ok(true)
    })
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
    // Read before the credential: a sign-in committed after this point makes
    // every write below of this refresh stale, so it is discarded.
    let generation = state.sign_in_generation(account_id);
    let account = get_account(&env.read()?, account_id)?;
    let previous = previous_session(account_id);
    let fail = |message: String| -> Result<MetaAccount, String> {
        crate::quota_freshness::settle(&freshness_key, false);
        let stale = previous.usage.is_some();
        let login_required = is_login_required_error(&message);
        let current = write_if_current(env, state, account_id, generation, |registry| {
            let _ = save_session(
                account_id,
                SessionAccount {
                    usage: previous.usage.clone(),
                    stale,
                    error: Some(message.clone()),
                },
            );
            if login_required
                && let Some(stored) = registry
                    .accounts
                    .iter_mut()
                    .find(|item| item.id == account_id)
            {
                stored.status = MetaAccountStatus::LoginRequired;
            }
            Ok(())
        })
        .unwrap_or(true);
        if !current {
            return env.find(account_id);
        }
        let mut account = account.clone();
        if login_required {
            account.status = MetaAccountStatus::LoginRequired;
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
            quota_icon: quota_icon::view_plan(previous.usage.as_ref()),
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
                        let expires_at = oauth_expiry(expires_in);
                        // The server may have rotated the refresh token, so it
                        // is saved first; the expiry only moves once both are.
                        let saved =
                            write_if_current(env, state, account_id, generation, |registry| {
                                if let Some(new_refresh) = new_refresh.as_deref() {
                                    env.secrets.store(
                                        &refresh_secret_key(account_id),
                                        "Meta refresh token",
                                        new_refresh,
                                    )?;
                                }
                                env.secrets
                                    .store(account_id, "Meta API key", &access_token)?;
                                if let Some(stored) = registry
                                    .accounts
                                    .iter_mut()
                                    .find(|item| item.id == account_id)
                                {
                                    stored.oauth_expires_at = expires_at;
                                }
                                Ok(())
                            });
                        match saved {
                            Ok(true) => access_token,
                            Ok(false) => return env.find(account_id),
                            Err(error) => {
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
                        }
                    }
                    _ => credential.clone(),
                }
            } else {
                credential.clone()
            };
            match env.api.mint_key(&credential).map(|(_key, usage)| usage) {
                Ok(usage) => {
                    let email = usage.email.clone();
                    let current =
                        write_if_current(env, state, account_id, generation, |registry| {
                            if let Ok(mut inner) = state.inner.lock() {
                                inner.last_key_error.remove(account_id);
                                inner
                                    .last_key_success
                                    .insert(account_id.to_owned(), Instant::now());
                            }
                            let _ = save_session(
                                account_id,
                                SessionAccount {
                                    usage: Some(usage),
                                    stale: false,
                                    ..SessionAccount::default()
                                },
                            );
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
                    if !current {
                        return env.find(account_id);
                    }
                    crate::quota_freshness::record_success(&freshness_key);
                    env.find(account_id)
                }
                Err(message) => {
                    let current = write_if_current(env, state, account_id, generation, |_| {
                        if let Ok(mut inner) = state.inner.lock() {
                            inner.last_key_success.remove(account_id);
                            inner
                                .last_key_error
                                .insert(account_id.to_owned(), message.clone());
                        }
                        Ok(())
                    })
                    .unwrap_or(true);
                    if !current {
                        return env.find(account_id);
                    }
                    fail(message)
                }
            }
        }
        MetaCredentialSource::Environment | MetaCredentialSource::SecretService => {
            match env.api.validate_api_key(&credential) {
                Ok(()) => {
                    let usage = previous
                        .usage
                        .clone()
                        .filter(|usage| usage.billing_kind == "payAsYouGo")
                        .unwrap_or_else(payg_usage);
                    let current =
                        write_if_current(env, state, account_id, generation, |registry| {
                            if let Ok(mut inner) = state.inner.lock() {
                                inner.last_key_error.remove(account_id);
                                inner
                                    .last_key_success
                                    .insert(account_id.to_owned(), Instant::now());
                            }
                            if let Some(stored) = registry
                                .accounts
                                .iter_mut()
                                .find(|item| item.id == account_id)
                            {
                                stored.status = MetaAccountStatus::Ready;
                            }
                            let _ = save_session(
                                account_id,
                                SessionAccount {
                                    usage: Some(usage),
                                    stale: false,
                                    ..SessionAccount::default()
                                },
                            );
                            Ok(())
                        })
                        .unwrap_or(true);
                    if !current {
                        return env.find(account_id);
                    }
                    crate::quota_freshness::record_success(&freshness_key);
                    env.find(account_id)
                }
                Err(message) => fail(message),
            }
        }
    }
}
