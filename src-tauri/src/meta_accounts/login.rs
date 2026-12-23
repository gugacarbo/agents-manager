//! Commit of an approved Meta device-code sign-in.

use super::*;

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
        // (remove-under-inner-lock, while holding the registry lock)
        // then fails, so a cancelled sign-in never creates an account.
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
        let oauth_expires_at = oauth_expiry(expires_in);
        let id = uuid::Uuid::new_v4().to_string();
        let secret = access_token.clone();
        // The registry lock is held until the write so the claim and the commit
        // cannot be separated by another registry change.
        let mut created = false;
        let mut signed_in_again = None;
        let committed = env.update(|registry| {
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
            // Signing in again with the same Meta account reuses its
            // registration (refreshing secret/expiry/status) instead of
            // creating a duplicate.
            let existing_position = registry.accounts.iter().position(|saved| {
                saved.credential_source == MetaCredentialSource::OAuth
                    && email.is_some()
                    && saved.email.as_deref().is_some_and(|saved_email| {
                        saved_email.eq_ignore_ascii_case(email.as_deref().unwrap_or(""))
                    })
            });
            if let Some(position) = existing_position {
                let existing_id = registry.accounts[position].id.clone();
                env.secrets.store(&existing_id, "Meta API key", &secret)?;
                if let Some(refresh) = refresh_token.as_deref() {
                    env.secrets.store(
                        &refresh_secret_key(&existing_id),
                        "Meta refresh token",
                        refresh,
                    )?;
                }
                self.bump_sign_in_generation(&existing_id);
                let existing = &mut registry.accounts[position];
                signed_in_again = Some(existing_id.clone());
                existing.status = MetaAccountStatus::Ready;
                existing.oauth_expires_at = oauth_expires_at.clone();
                let account = existing.clone();
                save_session(
                    &existing_id,
                    SessionAccount {
                        usage: Some(usage),
                        stale: false,
                        ..SessionAccount::default()
                    },
                )?;
                let session = session_cache()
                    .lock()
                    .map_err(|_| "Meta account data is unavailable.".to_owned())?;
                return Ok(MetaLoginCompletion::Completed {
                    account: Box::new(view_account(account, session.get(&existing_id))),
                });
            }
            let name = email
                .clone()
                .filter(|value| sanitize_label(Some(value.clone()), &access_token).is_some())
                .unwrap_or_else(|| "Meta".to_owned());
            let account = StoredAccount {
                id: id.clone(),
                name,
                credential_source: MetaCredentialSource::OAuth,
                environment_name: None,
                email: email.clone(),
                status: MetaAccountStatus::Ready,
                oauth_expires_at: oauth_expires_at.clone(),
            };
            // Set first: a failure from here on must delete what was stored.
            created = true;
            env.secrets.store(&id, "Meta API key", &secret)?;
            if let Some(refresh) = refresh_token.as_deref() {
                env.secrets
                    .store(&refresh_secret_key(&id), "Meta refresh token", refresh)?;
            }
            registry.accounts.push(account.clone());
            save_session(
                &id,
                SessionAccount {
                    usage: Some(usage),
                    stale: false,
                    ..SessionAccount::default()
                },
            )?;
            let session = session_cache()
                .lock()
                .map_err(|_| "Meta account data is unavailable.".to_owned())?;
            Ok(MetaLoginCompletion::Completed {
                account: Box::new(view_account(account, session.get(&id))),
            })
        });
        if committed.is_err() && created {
            let _ = env.secrets.remove(&id);
            let _ = env.secrets.remove(&refresh_secret_key(&id));
        }
        // A rejection cached for the previous session must not be replayed
        // over the new one.
        if let Some(account_id) = signed_in_again
            && committed.is_ok()
        {
            self.forget_key_calls(&account_id);
        }
        committed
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
