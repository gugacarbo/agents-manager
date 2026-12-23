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

/// Runs `act` only while the account still exists and has not been signed in
/// again since `generation` was read, keeping sign-ins and removals of this
/// account out meanwhile. Returns `None` when superseded, without running it.
fn if_current<R>(
    env: &MetaEnv<'_>,
    state: &MetaAccountsState,
    account_id: &str,
    generation: u64,
    act: impl FnOnce(&Registry) -> Result<R, String>,
) -> Result<Option<R>, String> {
    let lock = locks::credentials(account_id);
    let _credentials = locks::hold(&lock);
    let registry = env.read()?;
    let exists = registry.accounts.iter().any(|item| item.id == account_id);
    if !exists || state.sign_in_generation(account_id) != generation {
        return Ok(None);
    }
    act(&registry).map(Some)
}

/// Changes the stored entry of an account, under the registry lock.
fn update_stored(
    env: &MetaEnv<'_>,
    account_id: &str,
    change: impl FnOnce(&mut StoredAccount),
) -> Result<(), String> {
    env.update(|registry| {
        if let Some(stored) = registry
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)
        {
            change(stored);
        }
        Ok(())
    })
}

/// Tokens returned by a renewal. The server may already have rotated the old
/// refresh token, so these are the only copy until the keyring accepts them.
#[derive(Clone)]
struct RenewedTokens {
    access_token: String,
    refresh_token: Option<String>,
    expires_at: Option<String>,
}

/// Renewed tokens that could not be saved, per account, with the sign-in they
/// belong to. Memory only: they are lost if the app closes first.
fn unsaved_tokens() -> &'static Mutex<HashMap<String, (u64, RenewedTokens)>> {
    static UNSAVED: std::sync::OnceLock<Mutex<HashMap<String, (u64, RenewedTokens)>>> =
        std::sync::OnceLock::new();
    UNSAVED.get_or_init(Default::default)
}

/// Saves renewed tokens, keeping them for the next refresh when that fails.
/// Returns `false` when the refresh was superseded.
fn save_tokens(
    env: &MetaEnv<'_>,
    state: &MetaAccountsState,
    account_id: &str,
    generation: u64,
    tokens: &RenewedTokens,
) -> Result<bool, String> {
    let saved = if_current(env, state, account_id, generation, |_| {
        // The refresh token is saved first; the expiry only moves once both are.
        if let Some(refresh_token) = tokens.refresh_token.as_deref() {
            env.secrets.store(
                &refresh_secret_key(account_id),
                "Meta refresh token",
                refresh_token,
            )?;
        }
        env.secrets
            .store(account_id, "Meta API key", &tokens.access_token)?;
        update_stored(env, account_id, |stored| {
            stored.oauth_expires_at = tokens.expires_at.clone();
        })
    });
    saved.map(|done| done.is_some()).map_err(|error| {
        if let Ok(mut unsaved) = unsaved_tokens().lock() {
            unsaved.insert(account_id.to_owned(), (generation, tokens.clone()));
        }
        format!("The renewed Meta sign-in could not be saved. {error}")
    })
}

/// Retries a save that failed earlier, unless a newer sign-in replaced it.
fn save_pending_tokens(
    env: &MetaEnv<'_>,
    state: &MetaAccountsState,
    account_id: &str,
    generation: u64,
) -> Result<(), String> {
    let pending = unsaved_tokens()
        .lock()
        .ok()
        .and_then(|mut unsaved| unsaved.remove(account_id));
    let Some((_, tokens)) = pending.filter(|(sign_in, _)| *sign_in == generation) else {
        return Ok(());
    };
    save_tokens(env, state, account_id, generation, &tokens)?;
    // The failure replayed by the call interval no longer applies.
    if let Ok(mut inner) = state.inner.lock() {
        inner.last_key_call.remove(account_id);
        inner.last_key_error.remove(account_id);
    }
    Ok(())
}

/// The refresh token to renew an expired session with, if one is stored.
/// Read while no sign-in can be committing: the token of a newer sign-in
/// would be spent and the result discarded. `None` when superseded.
fn renewal_token(
    env: &MetaEnv<'_>,
    state: &MetaAccountsState,
    account_id: &str,
    generation: u64,
) -> Result<Option<Option<String>>, String> {
    let lock = locks::credentials(account_id);
    let _credentials = locks::hold(&lock);
    let registry = env.read()?;
    if state.sign_in_generation(account_id) != generation {
        return Ok(None);
    }
    let expired = registry
        .accounts
        .iter()
        .any(|item| item.id == account_id && oauth_token_expired(item));
    Ok(Some(
        expired
            .then(|| {
                env.secrets
                    .lookup_optional(&refresh_secret_key(account_id))
                    .ok()
                    .flatten()
            })
            .flatten(),
    ))
}

pub(super) fn refresh_with(
    env: &MetaEnv<'_>,
    state: &MetaAccountsState,
    account_id: &str,
    force: bool,
) -> Result<MetaAccount, String> {
    crate::quota_freshness::refresh(
        &format!("meta:{account_id}"),
        force,
        || env.find(account_id),
        || fetch_quota(env, state, account_id),
        |account| account.error.is_none(),
    )
}

fn fetch_quota(
    env: &MetaEnv<'_>,
    state: &MetaAccountsState,
    account_id: &str,
) -> Result<MetaAccount, String> {
    // One refresh of an account at a time, so tokens being saved are never
    // renewed again or overwritten by older ones.
    let lock = locks::refresh(account_id);
    let _refreshing = locks::hold(&lock);
    // Read before the credential: a sign-in committed after this point makes
    // every write below of this refresh stale, so it is discarded.
    let generation = state.sign_in_generation(account_id);
    let pending_saved = save_pending_tokens(env, state, account_id, generation);
    let account = get_account(&env.read()?, account_id)?;
    let previous = previous_session(account_id);
    let fail = |failure: ProviderFailure| -> Result<MetaAccount, String> {
        let stale = previous.usage.is_some();
        let login_required = failure.kind == FailureKind::AuthRejected;
        let message = failure.message;
        let current = if_current(env, state, account_id, generation, |_| {
            let saved = if login_required {
                update_stored(env, account_id, |stored| {
                    stored.status = MetaAccountStatus::LoginRequired;
                })
            } else {
                Ok(())
            };
            if saved.is_ok() {
                let _ = save_session(
                    account_id,
                    SessionAccount {
                        usage: previous.usage.clone(),
                        stale,
                        error: Some(message.clone()),
                    },
                );
            }
            saved
        })
        .map_or(true, |done| done.is_some());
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

    if let Err(message) = pending_saved {
        return fail(message.into());
    }
    let credential = match env.credential_for(&account) {
        Ok(credential) => credential,
        Err(message) => return fail(message.into()),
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
                        last_error.unwrap_or_else(|| "Meta usage was refreshed recently.".into()),
                    );
                }
                inner
                    .last_key_call
                    .insert(account_id.to_owned(), Instant::now());
            }
            // Expired access token with a stored refresh token: renew it
            // first; on any failure fall back to the stored access token
            // so the mint surfaces the real error (e.g. loginRequired).
            let refresh_token = if oauth_token_expired(&account) {
                match renewal_token(env, state, account_id, generation) {
                    Ok(Some(token)) => token,
                    Ok(None) => return env.find(account_id),
                    Err(message) => return fail(message.into()),
                }
            } else {
                None
            };
            let credential = if let Some(refresh_token) = refresh_token {
                match env.api.refresh_access_token(&refresh_token) {
                    Ok(DevicePoll::Approved {
                        access_token,
                        refresh_token: new_refresh,
                        expires_in,
                    }) => {
                        let tokens = RenewedTokens {
                            access_token,
                            refresh_token: new_refresh,
                            expires_at: oauth_expiry(expires_in),
                        };
                        match save_tokens(env, state, account_id, generation, &tokens) {
                            Ok(true) => tokens.access_token,
                            Ok(false) => return env.find(account_id),
                            Err(message) => {
                                if let Ok(mut inner) = state.inner.lock() {
                                    inner.last_key_success.remove(account_id);
                                    inner
                                        .last_key_error
                                        .insert(account_id.to_owned(), message.clone().into());
                                }
                                return fail(message.into());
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
                    let current = if_current(env, state, account_id, generation, |_| {
                        update_stored(env, account_id, |stored| {
                            stored.email = email;
                            stored.status = MetaAccountStatus::Ready;
                        })?;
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
                        Ok(())
                    })?
                    .is_some();
                    if !current {
                        return env.find(account_id);
                    }
                    env.find(account_id)
                }
                Err(message) => {
                    let current = if_current(env, state, account_id, generation, |_| {
                        if let Ok(mut inner) = state.inner.lock() {
                            inner.last_key_success.remove(account_id);
                            inner
                                .last_key_error
                                .insert(account_id.to_owned(), message.clone());
                        }
                        Ok(())
                    })
                    .map_or(true, |done| done.is_some());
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
                    let current = if_current(env, state, account_id, generation, |_| {
                        update_stored(env, account_id, |stored| {
                            stored.status = MetaAccountStatus::Ready;
                        })?;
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
                        Ok(())
                    })
                    .map_or(true, |done| done.is_some());
                    if !current {
                        return env.find(account_id);
                    }
                    env.find(account_id)
                }
                Err(message) => fail(message),
            }
        }
    }
}
