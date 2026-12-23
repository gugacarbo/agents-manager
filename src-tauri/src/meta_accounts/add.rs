//! Registration of API-key and environment Meta accounts.

use super::*;

pub(super) fn add_with(
    env: &MetaEnv<'_>,
    name: Option<String>,
    credential_input: MetaCredentialInput,
) -> Result<MetaAccount, String> {
    // Keyring and network work run without the registry lock.
    let id = uuid::Uuid::new_v4().to_string();
    let (credential_source, environment_name, credential) = match credential_input {
        MetaCredentialInput::Environment { variable_name } => {
            let variable_name =
                variable_name.unwrap_or_else(|| DEFAULT_ENVIRONMENT_NAME.to_owned());
            validate_environment_name(&variable_name)?;
            let credential = crate::shell_env::var(&variable_name)
                .ok_or_else(|| format!("Environment variable {variable_name} is unavailable."))?;
            (
                MetaCredentialSource::Environment,
                Some(variable_name),
                credential,
            )
        }
        MetaCredentialInput::Pasted { credential } => {
            if credential.trim().is_empty() || credential.contains(['\r', '\n']) {
                return Err("Enter a valid Meta key.".into());
            }
            (
                MetaCredentialSource::SecretService,
                None,
                credential.trim().to_owned(),
            )
        }
    };
    env.api.validate_api_key(&credential)?;
    // Read after the slow validation, with other additions kept out, so the
    // same credential cannot be registered twice.
    let _adding = locks::hold(&locks::ADDITIONS);
    let registry = env.read()?;
    // Re-adding the same env var/key reuses the existing registration
    // instead of creating duplicates with independent caches.
    if let Some(existing) = registry.accounts.iter().find(|saved| {
        match (&saved.credential_source, &credential_source) {
            (MetaCredentialSource::Environment, MetaCredentialSource::Environment) => {
                saved.environment_name == environment_name
            }
            (MetaCredentialSource::SecretService, MetaCredentialSource::SecretService) => env
                .secrets
                .lookup(&saved.id)
                .is_ok_and(|secret| secret.trim() == credential.trim()),
            _ => false,
        }
    }) {
        let existing = existing.clone();
        let existing_id = existing.id.clone();
        let session = session_cache()
            .lock()
            .map_err(|_| "Meta account data is unavailable.".to_owned())?;
        return Ok(view_account(existing, session.get(&existing_id)));
    }
    let safe_name = sanitize_label(name, &credential);
    let name = safe_name
        .or_else(|| environment_name.clone())
        .unwrap_or_else(|| "Meta".to_owned());
    let account = StoredAccount {
        id: id.clone(),
        name,
        credential_source,
        environment_name,
        email: None,
        status: MetaAccountStatus::Ready,
        oauth_expires_at: None,
    };
    let lock = locks::credentials(&id);
    let _credentials = locks::hold(&lock);
    let mut secret_stored = false;
    if account.credential_source == MetaCredentialSource::SecretService {
        env.secrets.store(&id, "Meta API key", &credential)?;
        secret_stored = true;
    }
    let written = env.update(|registry| {
        registry.accounts.push(account.clone());
        Ok(())
    });
    if let Err(error) = written {
        if secret_stored {
            let _ = env.secrets.remove(&id);
        }
        return Err(error);
    }
    save_session(
        &id,
        SessionAccount {
            usage: Some(payg_usage()),
            stale: false,
            ..SessionAccount::default()
        },
    )?;
    let session = session_cache()
        .lock()
        .map_err(|_| "Meta account data is unavailable.".to_owned())?;
    Ok(view_account(account, session.get(&id)))
}
