use super::{
    data_dir, registry_lock,
    ssh::{SSH_REVISION, ssh_registry, ssh_snapshot_unchanged},
};
use crate::remote_state::{OpenGuard, RemoteSession, RemoteState, next_token};
use agents_manager_core::{
    domain::{
        AgentKind, RemoteConfigDocument, RemoteConfigEntry, RemoteConfigId, RemoteSaveResult,
        SecretSpan, SshEnvironment, SshEnvironmentDraft,
    },
    error::CoreError,
};
use agents_manager_remote::ssh::SshTransport;
use serde::Serialize;
use specta::Type;
use std::sync::atomic::Ordering;

#[derive(Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RemoteOpenResult {
    handle: String,
    entry: RemoteConfigEntry,
    host: String,
    user: String,
    port: u16,
    path: String,
    content: String,
    sha256: String,
    secret_spans: Vec<SecretSpan>,
}

#[derive(Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RemoteReviewResult {
    review_id: String,
    host: String,
    user: String,
    port: u16,
    path: String,
    original_content: String,
    proposed_content: String,
    original_secret_spans: Vec<SecretSpan>,
    proposed_secret_spans: Vec<SecretSpan>,
}

fn state_error() -> CoreError {
    CoreError::IoError {
        message: "Remote editor state unavailable.".into(),
    }
}

fn environment(id: &str) -> Result<(SshEnvironment, u64), CoreError> {
    let _guard = registry_lock()?;
    let env = agents_manager_remote::ssh::list_environments(&ssh_registry()?)?
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| CoreError::NotFound { target: id.into() })?;
    Ok((env, SSH_REVISION.load(Ordering::Relaxed)))
}

fn draft(env: &SshEnvironment) -> SshEnvironmentDraft {
    SshEnvironmentDraft {
        name: env.name.clone(),
        connection: env.connection.clone(),
    }
}
fn current(env: &SshEnvironment, revision: u64) -> Result<(), CoreError> {
    if SSH_REVISION.load(Ordering::Relaxed) != revision
        || !ssh_snapshot_unchanged(&ssh_registry()?, env)?
    {
        return Err(CoreError::RemoteDestinationChanged);
    }
    Ok(())
}
fn same_destination(a: &RemoteConfigDocument, b: &RemoteConfigDocument) -> bool {
    a.host_key == b.host_key
        && a.host == b.host
        && a.user == b.user
        && a.port == b.port
        && a.path == b.path
        && a.entry.id == b.entry.id
}
fn open_result(handle: String, session: &RemoteSession) -> RemoteOpenResult {
    let doc = &session.document;
    RemoteOpenResult {
        handle,
        entry: doc.entry.clone(),
        host: doc.host.clone(),
        user: doc.user.clone(),
        port: doc.port,
        path: doc.path.clone(),
        content: doc.content.clone(),
        sha256: doc.sha256.clone(),
        secret_spans: doc.secret_spans.clone(),
    }
}

fn publish(
    state: &RemoteState,
    session: RemoteSession,
    guard: &OpenGuard,
) -> Result<RemoteOpenResult, CoreError> {
    let handle = next_token();
    let result = open_result(handle.clone(), &session);
    state.insert_session_checked(handle, session, guard)?;
    Ok(result)
}

#[tauri::command]
#[specta::specta]
pub async fn list_remote_config_files(
    environment_id: String,
    agent: AgentKind,
) -> Result<Vec<RemoteConfigEntry>, CoreError> {
    let (env, revision) = environment(&environment_id)?;
    let input = draft(&env);
    let entries = tauri::async_runtime::spawn_blocking(move || {
        agents_manager_remote::remote_config::list_files(&SshTransport::default(), &input)
    })
    .await
    .map_err(|_| state_error())?;
    let _guard = registry_lock()?;
    current(&env, revision)?;
    let entries = entries?;
    Ok(entries
        .into_iter()
        .filter(|entry| entry.agent == agent)
        .collect())
}

#[tauri::command]
#[specta::specta]
pub async fn open_remote_config(
    state: tauri::State<'_, RemoteState>,
    environment_id: String,
    file_id: RemoteConfigId,
) -> Result<RemoteOpenResult, CoreError> {
    let (env, revision) = environment(&environment_id)?;
    let input = draft(&env);
    // Baseline before the read: if a save finishes during it, the document
    // may be pre-rename content and must not publish as a fresh session.
    let guard = state.begin_open()?;
    let document = tauri::async_runtime::spawn_blocking(move || {
        agents_manager_remote::remote_config::read_config(&SshTransport::default(), &input, file_id)
    })
    .await
    .map_err(|_| state_error())?;
    let _guard = registry_lock()?;
    current(&env, revision)?;
    let document = document?;
    publish(
        &state,
        RemoteSession {
            environment: env,
            revision,
            document,
            requires_verification: false,
        },
        &guard,
    )
}

#[tauri::command]
#[specta::specta]
pub fn review_remote_config(
    state: tauri::State<'_, RemoteState>,
    handle: String,
    content: String,
) -> Result<RemoteReviewResult, CoreError> {
    let _guard = registry_lock()?;
    let session = state.get_session(&handle)?;
    if session.requires_verification {
        return Err(CoreError::RemoteDestinationChanged);
    }
    current(&session.environment, session.revision)?;
    agents_manager_remote::remote_config::validate_draft(&session.document, &content)?;
    let id = state.issue_review(&handle, content.clone())?;
    let doc = session.document;
    Ok(RemoteReviewResult {
        review_id: id,
        host: doc.host,
        user: doc.user,
        port: doc.port,
        path: doc.path,
        original_content: doc.content,
        proposed_secret_spans: agents_manager_core::config::detect_secrets(&content),
        proposed_content: content,
        original_secret_spans: doc.secret_spans,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn save_remote_config(
    state: tauri::State<'_, RemoteState>,
    review_id: String,
    confirmed: bool,
) -> Result<RemoteSaveResult, CoreError> {
    if !confirmed {
        return Err(CoreError::PermissionDenied {
            message: "Explicit confirmation is required.".into(),
        });
    }
    let (handle, session, content) = state.begin_save(&review_id)?;
    // Capture the JoinResult *without* `?`: a panic/cancellation inside the
    // blocking task surfaces as `Err(JoinError)` from `.await`, and the mark
    // must still be released before that error is propagated.
    let joined = tauri::async_runtime::spawn_blocking(move || {
        let _guard = registry_lock()?;
        current(&session.environment, session.revision)?;
        agents_manager_remote::remote_config::save_config(
            &SshTransport::default(),
            &draft(&session.environment),
            &session.document,
            &content,
            &data_dir()?.join("backups"),
        )
    })
    .await;
    // Release the SaveInFlight mark (and bump the destination generation) on
    // every path — success, inner error (current/backups/save) and
    // JoinError (panic/cancel) — before propagating any error.
    settle_save(&state, &handle, joined)?
}

/// Always releases the `SaveInFlight` mark for `handle` first, then maps a
/// `JoinError` (blocking task panicked or was cancelled) to `state_error()`.
/// The inner result is returned untouched for the caller to flatten.
fn settle_save<T, E>(
    state: &RemoteState,
    handle: &str,
    joined: Result<T, E>,
) -> Result<T, CoreError> {
    let _ = state.finish_save(handle);
    joined.map_err(|_| state_error())
}

#[tauri::command]
#[specta::specta]
pub async fn verify_remote_config(
    state: tauri::State<'_, RemoteState>,
    handle: String,
) -> Result<RemoteOpenResult, CoreError> {
    // Refuse to even start while a save for this destination is in flight, and
    // capture the save generation so a save finishing during the read below
    // cannot let this (possibly pre-rename) document publish as unflagged.
    let guard = state.begin_verify(&handle)?;
    let old = state.get_session(&handle)?;
    let read_session = old.clone();
    let document = tauri::async_runtime::spawn_blocking(move || {
        let _guard = registry_lock()?;
        current(&read_session.environment, read_session.revision)?;
        agents_manager_remote::remote_config::read_config(
            &SshTransport::default(),
            &draft(&read_session.environment),
            read_session.document.entry.id,
        )
    })
    .await
    .map_err(|_| state_error())?;
    let _guard = registry_lock()?;
    current(&old.environment, old.revision)?;
    let document = document?;
    if !same_destination(&old.document, &document) {
        return Err(CoreError::RemoteDestinationChanged);
    }
    let session = RemoteSession {
        environment: old.environment,
        revision: old.revision,
        document,
        requires_verification: false,
    };
    let new_handle = next_token();
    let result = open_result(new_handle.clone(), &session);
    state.publish_verified(&guard, new_handle, session)?;
    Ok(result)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use agents_manager_core::domain::{ConfigFormat, RemoteConfigId, SshConnection};

    fn sample_state() -> (crate::remote_state::RemoteState, String) {
        let state = crate::remote_state::RemoteState::default();
        let session = RemoteSession {
            environment: SshEnvironment {
                id: "env-0".into(),
                name: "Env 0".into(),
                connection: SshConnection::Alias {
                    alias: "host-0".into(),
                },
            },
            revision: 0,
            document: RemoteConfigDocument {
                entry: RemoteConfigEntry {
                    id: RemoteConfigId::CodexConfig,
                    agent: AgentKind::Codex,
                    label: "config".into(),
                    format: ConfigFormat::Toml,
                },
                host: "host-0".into(),
                user: "user".into(),
                port: 22,
                path: "/home/user/.codex/config.toml".into(),
                content: "content".into(),
                sha256: "sha".into(),
                secret_spans: vec![],
                host_key: "key".into(),
                device: 1,
                inode: 1,
                mode: 0o600,
                uid: 1,
                gid: 1,
                metadata_hash: "meta".into(),
            },
            requires_verification: false,
        };
        state.insert_session("s-0".into(), session.clone()).unwrap();
        let review = state.issue_review("s-0", "draft".into()).unwrap();
        let (handle, _, _) = state.begin_save(&review).unwrap();
        // While the save is in flight, a fresh insert is refused.
        assert!(state.insert_session("s-open".into(), session).is_err());
        (state, handle)
    }

    #[test]
    fn settle_save_releases_mark_on_blocking_panic() {
        let (state, handle) = sample_state();
        let joined = tauri::async_runtime::block_on(async {
            tauri::async_runtime::spawn_blocking(|| {
                panic!("simulated blocking-task panic");
            })
            .await
        });
        assert!(joined.is_err());
        // The JoinError must not leak SaveInFlight: the error surfaces as
        // state_error only after `finish_save` ran.
        assert!(matches!(
            settle_save(&state, &handle, joined),
            Err(CoreError::IoError { .. })
        ));
        assert!(state.begin_verify("s-0").is_ok());
    }

    #[test]
    fn settle_save_releases_mark_on_inner_error_and_success() {
        let (state, handle) = sample_state();
        let inner: Result<(), CoreError> = Err(CoreError::RemoteDestinationChanged);
        let joined: Result<Result<(), CoreError>, ()> = Ok(inner);
        assert!(matches!(
            settle_save(&state, &handle, joined),
            Ok(Err(CoreError::RemoteDestinationChanged))
        ));
        assert!(state.begin_verify("s-0").is_ok());

        let (state, handle) = sample_state();
        let joined: Result<(), ()> = Ok(());
        assert!(settle_save(&state, &handle, joined).is_ok());
        assert!(state.begin_verify("s-0").is_ok());
    }
    #[test]
    fn verification_requires_same_authenticated_destination() {
        let entry = RemoteConfigEntry {
            id: RemoteConfigId::CodexConfig,
            agent: AgentKind::Codex,
            label: "config".into(),
            format: ConfigFormat::Toml,
        };
        let old = RemoteConfigDocument {
            entry,
            host: "host".into(),
            user: "user".into(),
            port: 22,
            path: "/home/user/.codex/config.toml".into(),
            content: "old".into(),
            sha256: "a".into(),
            secret_spans: vec![],
            host_key: "key".into(),
            device: 1,
            inode: 1,
            mode: 0o600,
            uid: 1,
            gid: 1,
            metadata_hash: "m".into(),
        };
        let mut new = old.clone();
        new.content = "changed".into();
        assert!(same_destination(&old, &new));
        new.host_key = "other".into();
        assert!(!same_destination(&old, &new));
        new.host_key = old.host_key.clone();
        new.path = "/other".into();
        assert!(!same_destination(&old, &new));
    }
}
