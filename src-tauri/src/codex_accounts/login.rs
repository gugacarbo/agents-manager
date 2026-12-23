//! Completion of a Codex sign-in attempt.

use std::{sync::MutexGuard, time::SystemTime};

use super::*;

impl CodexAccountsState {
    pub fn complete_login(
        &self,
        attempt_id: &str,
        confirm_identity: bool,
    ) -> Result<CodexLoginCompletion, String> {
        // Take the attempt out of the map and release the global lock before
        // any RPC: holding it across network/process work froze refreshes,
        // cancel and other attempts for up to two minutes. It stays marked as
        // completing so a cancel still reaches it.
        let attempt = {
            let mut inner = self.lock_inner()?;
            let Some(attempt) = inner.attempts.remove(attempt_id) else {
                return Ok(CodexLoginCompletion::Failed {
                    message: "This sign-in attempt has expired. Start again to retry.".to_owned(),
                });
            };
            if let Some(account_id) = attempt.reconnect_id.clone() {
                inner
                    .completing_reconnects
                    .insert(attempt_id.to_owned(), account_id);
            }
            inner.completing.insert(attempt_id.to_owned(), false);
            attempt
        };
        let finished = self.finish_login(attempt_id, attempt, confirm_identity);
        let mut inner = self.lock_inner()?;
        let cancelled = inner.completing.remove(attempt_id) == Some(true);
        inner.completing_reconnects.remove(attempt_id);
        let (completion, pending) = finished?;
        if let Some(attempt) = pending {
            if cancelled {
                drop(inner);
                drop(attempt);
            } else {
                inner.attempts.insert(attempt_id.to_owned(), attempt);
            }
        }
        Ok(completion)
    }

    pub(super) fn lock_inner(&self) -> Result<MutexGuard<'_, StateInner>, String> {
        self.inner
            .lock()
            .map_err(|_| "Codex account service is unavailable.".to_owned())
    }

    /// Waits for an in-flight quota read of the account. Reads starting after
    /// the reconnect was saved already use the new profile.
    fn wait_for_refresh(&self, account_id: &str) -> Result<(), String> {
        let mut inner = self.lock_inner()?;
        while inner.refreshing.contains(account_id) {
            inner = self
                .refresh_done
                .wait(inner)
                .map_err(|_| "Codex account service is unavailable.".to_owned())?;
        }
        Ok(())
    }

    fn is_cancelled(&self, attempt_id: &str) -> Result<bool, String> {
        Ok(self.lock_inner()?.completing.get(attempt_id) == Some(&true))
    }

    /// Returns the attempt again when the sign-in is not finished yet.
    fn finish_login(
        &self,
        attempt_id: &str,
        mut attempt: LoginState,
        confirm_identity: bool,
    ) -> Result<(CodexLoginCompletion, Option<LoginState>), String> {
        if SystemTime::now() > attempt.deadline {
            return Ok(done(CodexLoginCompletion::Failed {
                message: "Sign-in expired. Start again to retry.".to_owned(),
            }));
        }
        if attempt.candidate.is_none() {
            match attempt
                .client
                .wait_notification("account/login/completed", &attempt.login_id)
            {
                Ok(false) => {
                    return Ok((CodexLoginCompletion::Pending, Some(attempt)));
                }
                Err(message) => {
                    return Ok(done(CodexLoginCompletion::Failed { message }));
                }
                Ok(true) => {}
            }
            match read_identity(&mut attempt.client) {
                Ok(identity) => attempt.candidate = Some(identity),
                Err(message) => {
                    return Ok(done(CodexLoginCompletion::Failed { message }));
                }
            }
        }
        let Some(candidate) = attempt.candidate.clone() else {
            return Ok((CodexLoginCompletion::Pending, Some(attempt)));
        };
        let root = self.root()?;
        // Read the quota before locking: it can take up to a minute, and the
        // registry must be loaded afresh when the result is applied.
        let existing = match attempt.reconnect_id.as_ref() {
            Some(existing_id) => {
                let Some(existing) = self
                    .registry(&root)
                    .read()?
                    .accounts
                    .into_iter()
                    .find(|account| &account.id == existing_id)
                else {
                    return Ok(done(missing_account()));
                };
                match compare_identity(&existing.identity, &candidate) {
                    IdentityMatch::Mismatch => return Ok(done(other_account())),
                    IdentityMatch::Unknown if !confirm_identity => {
                        return Ok((
                            CodexLoginCompletion::ConfirmationRequired { candidate },
                            Some(attempt),
                        ));
                    }
                    IdentityMatch::Unknown | IdentityMatch::Match => Some(existing),
                }
            }
            None => None,
        };
        let quota_result = quota_snapshot(&mut attempt.client);
        let profile_id = attempt.profile_id.clone();
        let mut replaced_profile = None;
        let completion = self.update_registry(&root, |registry| {
            if self.is_cancelled(attempt_id)? {
                return Ok(CodexLoginCompletion::Failed {
                    message: "Sign-in was canceled. Start again to retry.".to_owned(),
                });
            }
            Ok(match existing {
                Some(existing) => {
                    let Some(entry) = registry
                        .accounts
                        .iter_mut()
                        .find(|account| account.id == existing.id)
                    else {
                        return Ok(missing_account());
                    };
                    if let Ok((_, refreshed)) = &quota_result
                        && compare_identity(&entry.identity, refreshed) == IdentityMatch::Mismatch
                    {
                        return Ok(other_account());
                    }
                    replaced_profile = Some(entry.profile_id.clone());
                    apply_reconnect(entry, candidate, profile_id, quota_result);
                    CodexLoginCompletion::Completed {
                        account: account_view(entry),
                    }
                }
                None => add_to(registry, candidate, profile_id, quota_result),
            })
        })?;
        if matches!(completion, CodexLoginCompletion::Completed { .. }) {
            attempt.profile_committed = true;
            if let Some(previous) = replaced_profile.filter(|old| *old != attempt.profile_id) {
                // A quota read may still be running on the old profile. The
                // reconnect is already saved, so a failed wait only leaves the
                // old profile for the orphan sweep.
                let idle = attempt
                    .reconnect_id
                    .as_deref()
                    .is_none_or(|account_id| self.wait_for_refresh(account_id).is_ok());
                if idle {
                    // Outside any lock: retire spawns a process and deletes files.
                    retire_profile(&root, &previous, &self.executable);
                }
            }
        }
        Ok(done(completion))
    }
}

fn done(completion: CodexLoginCompletion) -> (CodexLoginCompletion, Option<LoginState>) {
    (completion, None)
}

fn missing_account() -> CodexLoginCompletion {
    CodexLoginCompletion::Failed {
        message: "The selected Codex account no longer exists.".to_owned(),
    }
}

fn other_account() -> CodexLoginCompletion {
    CodexLoginCompletion::Failed {
        message: "This login belongs to a different account or workspace. The saved session was preserved.".to_owned(),
    }
}

type QuotaResult = Result<(CodexQuotaSnapshot, CodexIdentity), ProviderFailure>;

fn apply_reconnect(
    entry: &mut StoredAccount,
    candidate: CodexIdentity,
    profile_id: String,
    quota_result: QuotaResult,
) {
    // Merge only fields the refresh actually reported; a failed
    // quota read must not erase the saved identity.
    if candidate.email.is_some() {
        entry.identity.email = candidate.email;
    }
    if candidate.plan.is_some() {
        entry.identity.plan = candidate.plan;
    }
    if candidate.workspace_id.is_some() {
        entry.identity.workspace_id = candidate.workspace_id;
    }
    entry.profile_id = profile_id;
    match quota_result {
        Ok((quota, refreshed_identity)) => {
            if refreshed_identity.email.is_some() {
                entry.identity.email = refreshed_identity.email;
            }
            if refreshed_identity.plan.is_some() {
                entry.identity.plan = refreshed_identity.plan;
            }
            if refreshed_identity.workspace_id.is_some() {
                entry.identity.workspace_id = refreshed_identity.workspace_id;
            }
            entry.status = CodexAccountStatus::Ready;
            entry.quota = Some(quota);
            entry.stale = false;
            entry.error = None;
            entry.retry_after = None;
        }
        Err(failure) => {
            entry.status = failed_status(failure.kind);
            entry.quota = None;
            entry.stale = false;
            entry.retry_after = cooldown_until(failure.kind);
            entry.error = Some(failure.message);
        }
    }
}

fn add_to(
    registry: &mut Registry,
    candidate: CodexIdentity,
    profile_id: String,
    quota_result: QuotaResult,
) -> CodexLoginCompletion {
    let candidate_identity = match &quota_result {
        Ok((_, refreshed_identity)) => refreshed_identity.clone(),
        Err(_) => candidate.clone(),
    };
    // Adding the same ChatGPT account twice used to create a duplicate
    // registry entry with an independent profile/session.
    if registry
        .accounts
        .iter()
        .any(|saved| compare_identity(&saved.identity, &candidate_identity) == IdentityMatch::Match)
    {
        return CodexLoginCompletion::Failed {
            message: "This Codex account is already added.".to_owned(),
        };
    }
    let account_id = make_id();
    let (quota, identity, status, stale, error, retry_after) = match quota_result {
        Ok((quota, identity)) => (
            Some(quota),
            identity,
            CodexAccountStatus::Ready,
            false,
            None,
            None,
        ),
        Err(failure) => (
            None,
            candidate,
            failed_status(failure.kind),
            false,
            Some(failure.message),
            cooldown_until(failure.kind),
        ),
    };
    let account = StoredAccount {
        id: account_id,
        profile_id,
        identity,
        status,
        quota,
        stale,
        error,
        retry_after,
    };
    let result = account_view(&account);
    registry.accounts.push(account);
    CodexLoginCompletion::Completed { account: result }
}
