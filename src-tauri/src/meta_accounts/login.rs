//! Commit of an approved Meta device-code sign-in.

use super::*;

struct SignInTokens {
    access: String,
    refresh: Option<String>,
    expires_at: Option<String>,
}

/// Stores a new account, leaving no secret behind when it cannot be saved.
fn register(
    env: &MetaEnv<'_>,
    email: Option<String>,
    tokens: SignInTokens,
    usage: MetaUsageSnapshot,
) -> Result<MetaLoginCompletion, String> {
    let id = uuid::Uuid::new_v4().to_string();
    let refresh_key = refresh_secret_key(&id);
    let name = email
        .clone()
        .filter(|value| sanitize_label(Some(value.clone()), &tokens.access).is_some())
        .unwrap_or_else(|| "Meta".to_owned());
    let account = StoredAccount {
        id: id.clone(),
        name,
        credential_source: MetaCredentialSource::OAuth,
        environment_name: None,
        email,
        status: MetaAccountStatus::Ready,
        oauth_expires_at: tokens.expires_at.clone(),
    };
    let lock = locks::credentials(&id);
    let _credentials = locks::hold(&lock);
    let committed = (|| {
        env.secrets.store(&id, "Meta API key", &tokens.access)?;
        if let Some(refresh) = tokens.refresh.as_deref() {
            env.secrets
                .store(&refresh_key, "Meta refresh token", refresh)?;
        }
        env.update(|registry| {
            registry.accounts.push(account.clone());
            Ok(())
        })
    })();
    if let Err(error) = committed {
        let _ = env.secrets.remove(&id);
        let _ = env.secrets.remove(&refresh_key);
        return Err(error);
    }
    completed(account, usage)
}

fn restore(env: &MetaEnv<'_>, key: &str, label: &str, previous: Option<String>) {
    let _ = match previous {
        Some(secret) => env.secrets.store(key, label, &secret),
        None => env.secrets.remove(key),
    };
}

/// Caches the usage of a sign-in that is already saved.
fn completed(
    account: StoredAccount,
    usage: MetaUsageSnapshot,
) -> Result<MetaLoginCompletion, String> {
    let id = account.id.clone();
    // The sign-in is already saved: a cache failure must not report it as lost.
    let _ = save_session(
        &id,
        SessionAccount {
            usage: Some(usage),
            stale: false,
            ..SessionAccount::default()
        },
    );
    let session = session_cache().lock().ok();
    Ok(MetaLoginCompletion::Completed {
        account: Box::new(view_account(
            account,
            session.as_ref().and_then(|cache| cache.get(&id)),
        )),
    })
}

impl MetaAccountsState {
    pub(super) fn commit_login(
        &self,
        env: &MetaEnv<'_>,
        attempt_id: &str,
        access_token: String,
        refresh_token: Option<String>,
        expires_in: Option<u64>,
    ) -> Result<MetaLoginCompletion, String> {
        // Keep the attempt registered across the mint: a cancel
        // landing during mint_key removes it, and the claim below
        // (remove-under-inner-lock) then fails, so a cancelled sign-in never creates an account.
        // Residual window: the remove below is the commit point — a
        // cancel landing after it (before store_secret/write_registry)
        // finds no attempt to drop, still answers Ok, and the account
        // is created anyway; cancel only reliably blocks pre-claim.
        let (_minted_key, usage) = match env.api.mint_key(&access_token) {
            Ok(pair) => pair,
            Err(failure) => {
                self.drop_attempt(attempt_id);
                return Ok(MetaLoginCompletion::Failed {
                    message: failure.message,
                });
            }
        };
        let email = usage.email.clone();
        // Held until the commit, so no other addition can register the same
        // account meanwhile. The registry lock is only taken to write.
        let _adding = locks::hold(&locks::ADDITIONS);
        {
            let mut inner = self
                .inner
                .lock()
                .map_err(|_| "Meta sign-in service is unavailable.".to_owned())?;
            if inner.attempts.remove(attempt_id).is_none() {
                return Ok(MetaLoginCompletion::Failed {
                    message: "Sign-in was cancelled. Start again to retry.".into(),
                });
            }
        }
        let tokens = SignInTokens {
            access: access_token,
            refresh: refresh_token,
            expires_at: oauth_expiry(expires_in),
        };
        // Signing in again with the same Meta account reuses its
        // registration (refreshing secret/expiry/status) instead of
        // creating a duplicate.
        let existing_id = env
            .read()?
            .accounts
            .iter()
            .find(|saved| {
                saved.credential_source == MetaCredentialSource::OAuth
                    && email.as_deref().is_some_and(|email| {
                        saved
                            .email
                            .as_deref()
                            .is_some_and(|saved| saved.eq_ignore_ascii_case(email))
                    })
            })
            .map(|saved| saved.id.clone());
        if let Some(id) = existing_id {
            let lock = locks::credentials(&id);
            let _credentials = locks::hold(&lock);
            // It may have been removed before the lock was held.
            if env.read()?.accounts.iter().any(|saved| saved.id == id) {
                return self.sign_in_again(env, &id, tokens, usage);
            }
        }
        register(env, email, tokens, usage)
    }

    /// Replaces the credentials of a registered account, putting the previous
    /// ones back when any step fails. The caller holds its credentials lock.
    fn sign_in_again(
        &self,
        env: &MetaEnv<'_>,
        id: &str,
        tokens: SignInTokens,
        usage: MetaUsageSnapshot,
    ) -> Result<MetaLoginCompletion, String> {
        let refresh_key = refresh_secret_key(id);
        let (previous_access, previous_refresh) = crate::secret_store::for_user(|| {
            Ok::<_, String>((
                env.secrets.lookup_optional(id)?,
                env.secrets.lookup_optional(&refresh_key)?,
            ))
        })?;
        let committed = (|| {
            match tokens.refresh.as_deref() {
                Some(refresh) => {
                    env.secrets
                        .store(&refresh_key, "Meta refresh token", refresh)?;
                }
                // The old one belongs to the replaced session.
                None => env.secrets.remove(&refresh_key)?,
            }
            env.secrets.store(id, "Meta API key", &tokens.access)?;
            env.update(|registry| {
                let existing = registry
                    .accounts
                    .iter_mut()
                    .find(|saved| saved.id == id)
                    .ok_or_else(|| "Meta account was not found.".to_owned())?;
                existing.status = MetaAccountStatus::Ready;
                existing.oauth_expires_at = tokens.expires_at.clone();
                Ok(existing.clone())
            })
        })();
        let account = match committed {
            Ok(account) => account,
            Err(error) => {
                restore(env, &refresh_key, "Meta refresh token", previous_refresh);
                restore(env, id, "Meta API key", previous_access);
                return Err(error);
            }
        };
        self.bump_sign_in_generation(id);
        // A rejection cached for the previous session must not be replayed
        // over the new one.
        self.forget_key_calls(id);
        completed(account, usage)
    }

    /// Counts sign-ins per account so a refresh that started before one
    /// does not write its older tokens over the new session.
    pub(super) fn sign_in_generation(&self, account_id: &str) -> u64 {
        self.inner
            .lock()
            .ok()
            .and_then(|inner| inner.sign_in_generations.get(account_id).copied())
            .unwrap_or(0)
    }

    fn bump_sign_in_generation(&self, account_id: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            *inner
                .sign_in_generations
                .entry(account_id.to_owned())
                .or_default() += 1;
        }
    }

    fn forget_key_calls(&self, account_id: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.last_key_call.remove(account_id);
            inner.last_key_error.remove(account_id);
            inner.last_key_success.remove(account_id);
        }
        crate::quota_freshness::invalidate(&format!("meta:{account_id}"));
    }
}
