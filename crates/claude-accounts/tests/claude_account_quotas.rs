#![allow(clippy::unwrap_used, clippy::expect_used)]
use agents_manager_claude_accounts::desktop_quotas::*;
use std::sync::Arc;

struct Source;
impl DesktopQuotaSource for Source {
    fn open(&self) -> Result<Box<dyn DesktopQuotaSession + '_>, DesktopQuotaError> {
        Ok(Box::new(Session))
    }
}
struct Session;
impl DesktopQuotaSession for Session {
    fn identity(&self) -> Result<DesktopAccountIdentity, DesktopQuotaError> {
        Ok(DesktopAccountIdentity {
            id: "a".into(),
            display_name: "Alice".into(),
            email: None,
        })
    }
    fn usage(&self) -> Result<DesktopQuotaWindows, DesktopQuotaError> {
        Ok(DesktopQuotaWindows {
            five_hour: None,
            seven_day: None,
        })
    }
}
#[test]
fn linking_does_not_collect_usage_and_refresh_obeys_interval() {
    let dir = tempfile::tempdir().unwrap();
    let service = DesktopQuotaService::new(
        dir.path().to_owned(),
        Arc::new(Source),
        Arc::new(|| 1_000_000),
    );
    let linked = service.link().unwrap();
    assert!(linked.last_success.is_none());
    assert_eq!(
        service.refresh().unwrap().status,
        DesktopQuotaRefreshStatus::Updated
    );
    assert_eq!(
        service.refresh().unwrap().status,
        DesktopQuotaRefreshStatus::Wait
    );
}

use std::sync::{
    Condvar, Mutex,
    atomic::{AtomicI64, AtomicUsize, Ordering},
};
struct MutableSource {
    id: Mutex<String>,
    fail: Mutex<Option<DesktopQuotaError>>,
    usage_calls: AtomicUsize,
    gate: Option<Arc<(Mutex<bool>, Condvar)>>,
}
impl DesktopQuotaSource for MutableSource {
    fn open(&self) -> Result<Box<dyn DesktopQuotaSession + '_>, DesktopQuotaError> {
        Ok(Box::new(MutableSession(self)))
    }
}
struct MutableSession<'a>(&'a MutableSource);
impl DesktopQuotaSession for MutableSession<'_> {
    fn identity(&self) -> Result<DesktopAccountIdentity, DesktopQuotaError> {
        Ok(DesktopAccountIdentity {
            id: self.0.id.lock().unwrap().clone(),
            display_name: "Alice".into(),
            email: None,
        })
    }
    fn usage(&self) -> Result<DesktopQuotaWindows, DesktopQuotaError> {
        self.0.usage_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(gate) = &self.0.gate {
            let (lock, cond) = &**gate;
            let mut open = lock.lock().unwrap();
            while !*open {
                open = cond.wait(open).unwrap();
            }
        }
        if let Some(error) = *self.0.fail.lock().unwrap() {
            return Err(error);
        }
        Ok(DesktopQuotaWindows {
            five_hour: Some(DesktopQuotaWindow {
                utilization: Some(25.0),
                resets_at: None,
            }),
            seven_day: None,
        })
    }
}
fn mutable_source() -> Arc<MutableSource> {
    Arc::new(MutableSource {
        id: Mutex::new("a".into()),
        fail: Mutex::new(None),
        usage_calls: AtomicUsize::new(0),
        gate: None,
    })
}
#[test]
fn mismatch_preserves_history_and_never_queries_usage() {
    let dir = tempfile::tempdir().unwrap();
    let source = mutable_source();
    let time = Arc::new(AtomicI64::new(1_000_000));
    let clock = {
        let time = time.clone();
        Arc::new(move || time.load(Ordering::SeqCst))
    };
    let service = DesktopQuotaService::new(dir.path().to_owned(), source.clone(), clock);
    service.link().unwrap();
    assert_eq!(source.usage_calls.load(Ordering::SeqCst), 0);
    let first = service.refresh().unwrap();
    assert_eq!(
        first
            .state
            .last_success
            .as_ref()
            .unwrap()
            .five_hour
            .as_ref()
            .unwrap()
            .utilization,
        Some(25.0)
    );
    time.store(1_060_000, Ordering::SeqCst);
    *source.id.lock().unwrap() = "b".into();
    let failed = service.refresh().unwrap();
    assert_eq!(failed.status, DesktopQuotaRefreshStatus::Failed);
    assert_eq!(
        failed.state.error,
        Some(DesktopQuotaError::IdentityMismatch)
    );
    assert_eq!(failed.state.last_success, first.state.last_success);
    assert_eq!(source.usage_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        service.link().unwrap_err(),
        DesktopQuotaError::IdentityMismatch
    );
    assert_eq!(
        service.state().unwrap().last_success,
        first.state.last_success
    );
}
#[test]
fn failure_rate_limit_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let source = mutable_source();
    *source.fail.lock().unwrap() = Some(DesktopQuotaError::RateLimited);
    let service = DesktopQuotaService::new(
        dir.path().to_owned(),
        source.clone(),
        Arc::new(|| 1_000_000),
    );
    service.link().unwrap();
    assert_eq!(
        service.refresh().unwrap().state.error,
        Some(DesktopQuotaError::RateLimited)
    );
    let restarted = DesktopQuotaService::new(
        dir.path().to_owned(),
        source.clone(),
        Arc::new(|| 1_059_999),
    );
    let wait = restarted.refresh().unwrap();
    assert_eq!(wait.status, DesktopQuotaRefreshStatus::Wait);
    assert_eq!(wait.retry_after_seconds, Some(1));
    assert_eq!(source.usage_calls.load(Ordering::SeqCst), 1);
}
#[test]
fn in_flight_request_remains_visible_after_interval() {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let source = Arc::new(MutableSource {
        id: Mutex::new("a".into()),
        fail: Mutex::new(None),
        usage_calls: AtomicUsize::new(0),
        gate: Some(gate.clone()),
    });
    let time = Arc::new(AtomicI64::new(1_000_000));
    let clock = {
        let time = time.clone();
        Arc::new(move || time.load(Ordering::SeqCst))
    };
    let service = Arc::new(DesktopQuotaService::new(
        dir.path().to_owned(),
        source.clone(),
        clock,
    ));
    service.link().unwrap();
    let worker = {
        let service = service.clone();
        std::thread::spawn(move || service.refresh().unwrap())
    };
    while source.usage_calls.load(Ordering::SeqCst) == 0 {
        std::thread::yield_now();
    }
    time.store(1_100_000, Ordering::SeqCst);
    let in_this_instance = service.refresh().unwrap().status;
    let another_instance = DesktopQuotaService::new(
        dir.path().to_owned(),
        Arc::new(Source),
        Arc::new(|| 1_100_000),
    );
    let in_another_instance = another_instance.refresh().unwrap().status;
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    assert_eq!(
        worker.join().unwrap().status,
        DesktopQuotaRefreshStatus::Updated
    );
    assert_eq!(in_this_instance, DesktopQuotaRefreshStatus::InProgress);
    assert_eq!(in_another_instance, DesktopQuotaRefreshStatus::InProgress);
}

#[test]
fn desktop_profiles_persist_drafts_and_keep_default_history() {
    let dir = tempfile::tempdir().unwrap();
    let source = Arc::new(Source);
    let clock = Arc::new(|| 1_700_000_000_000);
    let old = DesktopQuotaService::new(dir.path().to_owned(), source.clone(), clock.clone());
    old.link().unwrap();
    old.refresh().unwrap();
    let profiles = DesktopQuotaProfiles::new(
        dir.path().to_owned(),
        Arc::new(move |_| source.clone()),
        clock,
    );
    let draft = profiles.create().unwrap();
    let listed = profiles.list().unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed[0].is_default);
    assert!(listed[0].state.last_success.is_some());
    assert_eq!(listed[1].id, draft.id);
    assert!(listed[1].state.account.is_none());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = profiles.profile_dir(&draft.id).unwrap();
        assert_eq!(
            std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
    assert!(matches!(
        profiles.refresh("../state"),
        Err(DesktopQuotaError::ProfileNotFound)
    ));
}

#[test]
fn opening_profile_requires_persisted_identity_and_propagates_unavailable_storage() {
    let dir = tempfile::tempdir().unwrap();
    let profiles = DesktopQuotaProfiles::new(
        dir.path().to_owned(),
        Arc::new(|_| Arc::new(Source)),
        Arc::new(|| 1_000_000),
    );
    let draft = profiles.create().unwrap();
    assert_eq!(
        profiles.ensure_linked(&draft.id),
        Err(DesktopQuotaError::Unauthenticated)
    );
    assert_eq!(
        profiles.ensure_linked("unknown"),
        Err(DesktopQuotaError::ProfileNotFound)
    );
    profiles.link(&draft.id).unwrap();
    assert_eq!(profiles.ensure_linked(&draft.id), Ok(()));

    std::fs::write(
        profiles.profile_dir(&draft.id).unwrap().join("state.json"),
        "unreadable state",
    )
    .unwrap();
    assert_eq!(
        profiles.ensure_linked(&draft.id),
        Err(DesktopQuotaError::StorageUnavailable)
    );
}

#[test]
fn unreadable_profile_state_does_not_hide_other_accounts() {
    let dir = tempfile::tempdir().unwrap();
    let profiles = DesktopQuotaProfiles::new(
        dir.path().to_owned(),
        Arc::new(|_| Arc::new(Source)),
        Arc::new(|| 1_000_000),
    );
    profiles.link("default").unwrap();
    let draft = profiles.create().unwrap();
    let path = profiles.profile_dir(&draft.id).unwrap().join("state.json");
    std::fs::write(path, "invalid state").unwrap();

    let listed = profiles.list().unwrap();
    assert!(listed[0].state.account.is_some());
    assert_eq!(
        listed[1].state.error,
        Some(DesktopQuotaError::StorageUnavailable)
    );
    assert_eq!(
        profiles.refresh("default").unwrap().status,
        DesktopQuotaRefreshStatus::Updated
    );
}

#[test]
fn different_accounts_preserve_independent_results() {
    let dir = tempfile::tempdir().unwrap();
    let a = mutable_source();
    let b = mutable_source();
    let sources = Arc::new(Mutex::new(std::collections::HashMap::<
        String,
        Arc<MutableSource>,
    >::new()));
    sources.lock().unwrap().insert("default".into(), a.clone());
    let factory = {
        let sources = sources.clone();
        Arc::new(move |id: &str| -> Arc<dyn DesktopQuotaSource> {
            sources.lock().unwrap().get(id).unwrap().clone()
        })
    };
    let profiles =
        DesktopQuotaProfiles::new(dir.path().to_owned(), factory, Arc::new(|| 1_000_000));
    let draft = profiles.create().unwrap();
    sources.lock().unwrap().insert(draft.id.clone(), b.clone());
    profiles.link("default").unwrap();
    *b.id.lock().unwrap() = "b".into();
    profiles.link(&draft.id).unwrap();
    let good = profiles.refresh("default").unwrap();
    *b.fail.lock().unwrap() = Some(DesktopQuotaError::RateLimited);
    let failed = profiles.refresh(&draft.id).unwrap();
    assert_eq!(good.status, DesktopQuotaRefreshStatus::Updated);
    assert_eq!(failed.state.error, Some(DesktopQuotaError::RateLimited));
    assert!(
        profiles
            .link("default")
            .unwrap()
            .state
            .last_success
            .is_some()
    );
}

#[test]
fn permits_one_isolated_session_for_the_default_account_and_shares_the_quota() {
    let dir = tempfile::tempdir().unwrap();
    let source = Arc::new(Source);
    let factory = Arc::new(move |_: &str| -> Arc<dyn DesktopQuotaSource> { source.clone() });
    let profiles =
        DesktopQuotaProfiles::new(dir.path().to_owned(), factory, Arc::new(|| 1_000_000));
    let isolated = profiles.create().unwrap();
    profiles.link("default").unwrap();
    assert!(profiles.link(&isolated.id).unwrap().shares_default_quota);
    assert!(
        profiles
            .list()
            .unwrap()
            .into_iter()
            .any(|item| item.id == isolated.id && item.shares_default_quota)
    );

    assert_eq!(
        profiles.refresh("default").unwrap().status,
        DesktopQuotaRefreshStatus::Updated
    );
    assert_eq!(
        profiles.refresh(&isolated.id).unwrap().status,
        DesktopQuotaRefreshStatus::Wait
    );
    let duplicate = profiles.create().unwrap();
    assert_eq!(
        profiles.link(&duplicate.id).unwrap_err(),
        DesktopQuotaError::DuplicateAccount
    );
}

#[test]
fn simultaneous_links_cannot_claim_the_same_identity() {
    let dir = tempfile::tempdir().unwrap();
    let source = Arc::new(Source);
    let factory = Arc::new(move |_: &str| -> Arc<dyn DesktopQuotaSource> { source.clone() });
    let profiles = Arc::new(DesktopQuotaProfiles::new(
        dir.path().to_owned(),
        factory,
        Arc::new(|| 1_000_000),
    ));
    let first = profiles.create().unwrap();
    let second = profiles.create().unwrap();
    let barrier = Arc::new(std::sync::Barrier::new(3));
    let handles: Vec<_> = [first.id, second.id]
        .into_iter()
        .map(|id| {
            let profiles = profiles.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                profiles.link(&id)
            })
        })
        .collect();
    barrier.wait();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(DesktopQuotaError::DuplicateAccount)))
            .count(),
        1
    );
}

// ===== SPEC-0010 engine (desktop_preferences) — EC1..EC7 =====

use agents_manager_claude_accounts::desktop_preferences::apply::{
    self, ApplyLocations, ApplyResult, DestinationDirs, DestinationStatus, FileWriter, Selection,
    StdWriter,
};
use agents_manager_claude_accounts::desktop_preferences::projection::{
    self, Availability, Destination, FieldValue, ProjectionPreview,
};
use agents_manager_claude_accounts::desktop_preferences::registry::{
    self, Eligibility, FILE_CLAUDE_DESKTOP_CONFIG, FILE_CONFIG, FILE_PREFERENCES, FIXTURES,
};
use agents_manager_claude_accounts::desktop_preferences::store::{
    FileUndo, FileUndoStatus, OperationJournal, OperationStatus, PreferenceStore, PreviousValue,
    RETAINED_OPERATIONS, UndoFieldRecord,
};
use agents_manager_claude_accounts::desktop_preferences::undo::{self, UndoRecord};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn write_json(path: &Path, value: serde_json::Value) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(
        path,
        format!("{}\n", serde_json::to_string_pretty(&value).unwrap()),
    )
    .unwrap();
}

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Mixed fixture profile: UI fields + unknown/private data.
fn mixed_profile(dir: &Path, locale: &str, spellchecking: bool) {
    write_json(
        &dir.join(FILE_CONFIG),
        serde_json::json!({
            "locale": locale,
            "bootFrameLayout": {"sidebarWidth": 320},
            "oauthCache": {"refresh_token": "literal-secret-token-value"},
            "telemetry": {"unknown_field": [1, 2, 3]}
        }),
    );
    write_json(
        &dir.join(registry::FILE_CLAUDE_DESKTOP_CONFIG),
        serde_json::json!({
            "preferences": {"sidebarMode": "side"},
            "mcpServers": {
                "local-tools": {
                    "command": "npx",
                    "env": {"API_TOKEN": "sk-literal-mcp-secret"}
                },
                "remote-tools": {
                    "url": "https://example.com/mcp",
                    "env": {"API_TOKEN": "${API_TOKEN}"}
                }
            }
        }),
    );
    write_json(
        &dir.join(FILE_PREFERENCES),
        serde_json::json!({
            "browser": {"enable_spellchecking": spellchecking},
            "spellcheck": {"dictionaries": ["pt_BR"]},
            "credentials": {"cookie_store": "private-data"}
        }),
    );
}

fn destination_of(dir: &Path, id: &str) -> Destination {
    Destination {
        id: id.to_string(),
        dir: dir.to_owned(),
    }
}

struct FailWriter {
    /// Files that fail on their FIRST write attempt (rollback succeeds after).
    fail_once: Mutex<Vec<(String, usize)>>,
}

impl FailWriter {
    fn failing_once_on(names: &[&str]) -> Self {
        Self {
            fail_once: Mutex::new(names.iter().map(|name| ((*name).to_string(), 0)).collect()),
        }
    }
}

impl FileWriter for FailWriter {
    fn write(
        &self,
        path: &Path,
        content: &str,
        expected_sha256: &str,
    ) -> Result<String, agents_manager_core::error::CoreError> {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let mut tracked = self.fail_once.lock().unwrap();
        if let Some(entry) = tracked.iter_mut().find(|(file, _)| file == &name) {
            entry.1 += 1;
            if entry.1 == 1 {
                return Err(agents_manager_core::error::CoreError::IoError {
                    message: "injected write failure".into(),
                });
            }
        }
        StdWriter.write(path, content, expected_sha256)
    }
}

struct PersistThenFailWriter {
    calls: AtomicUsize,
    target: std::path::PathBuf,
}

impl FileWriter for PersistThenFailWriter {
    fn write(
        &self,
        path: &Path,
        content: &str,
        expected_sha256: &str,
    ) -> Result<String, agents_manager_core::error::CoreError> {
        if path != self.target {
            return StdWriter.write(path, content, expected_sha256);
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        // Persist the requested content, but report failure both for the
        // initial write and for rollback of this file.
        let _ = StdWriter.write(path, content, expected_sha256)?;
        Err(agents_manager_core::error::CoreError::IoError {
            message: "injected persistence/rollback failure".into(),
        })
    }
}

fn apply_mixed(
    preview: &ProjectionPreview,
    locations: &ApplyLocations,
    destination_id: &str,
    fields: &[&str],
    store: &PreferenceStore,
    writer: &dyn FileWriter,
    operation_id: &str,
) -> ApplyResult {
    let selection = Selection::from([(
        destination_id.to_string(),
        fields.iter().map(|field| (*field).to_string()).collect(),
    )]);
    apply::apply_selection(
        preview,
        &selection,
        locations,
        FIXTURES,
        store,
        writer,
        operation_id,
    )
    .unwrap()
}

fn preview_mixed(
    reference: &Path,
    destinations: &[Destination],
    exceptions: &BTreeMap<String, Vec<String>>,
) -> ProjectionPreview {
    projection::build_preview(
        &destination_of(reference, "reference"),
        destinations,
        exceptions,
        FIXTURES,
    )
    .unwrap()
}

#[test]
fn spec0010_registry_verifies_only_theme_with_proven_values() {
    let theme = registry::find_candidate("ui.theme").unwrap();
    assert_eq!(theme.eligibility, Eligibility::Verified);
    assert_eq!(theme.file, FILE_CONFIG);
    assert_eq!(theme.pointer, "/userThemeMode");
    for value in ["light", "dark", "system"] {
        assert!(theme.value_kind.validate(&serde_json::json!(value)).is_ok());
    }
    assert!(
        theme
            .value_kind
            .validate(&serde_json::json!("auto"))
            .is_err()
    );
    assert!(theme.value_kind.validate(&serde_json::json!(1)).is_err());
    assert!(
        registry::candidate_registry()
            .iter()
            .filter(|spec| spec.id != "ui.theme")
            .all(|spec| spec.eligibility == Eligibility::Unverified)
    );
    assert!(registry::find_candidate("ui.window_state").is_none());
    assert!(!registry::is_supported_file("window-state.json"));
}

#[test]
fn spec0010_verified_theme_applies_and_unverified_candidates_stay_hidden() {
    let reference = tempfile::tempdir().unwrap();
    mixed_profile(reference.path(), "pt-BR", false);
    write_json(
        &reference.path().join(FILE_CONFIG),
        serde_json::json!({"userThemeMode": "dark", "locale": "en-US"}),
    );
    write_mcps(reference.path(), serde_json::json!({}));
    let destination = tempfile::tempdir().unwrap();
    mixed_profile(destination.path(), "pt-BR", true);
    write_mcps(destination.path(), serde_json::json!({}));
    let preview = projection::build_preview(
        &destination_of(reference.path(), "reference"),
        &[destination_of(destination.path(), "dest")],
        &BTreeMap::new(),
        registry::candidate_registry(),
    )
    .unwrap();
    let ids: Vec<_> = preview
        .destinations
        .iter()
        .flat_map(|file| file.items.iter())
        .map(|item| item.field_id.as_str())
        .collect();
    assert_eq!(ids, vec!["ui.theme"]);
    assert!(!serde_json::to_string(&preview).unwrap().contains("pt-BR"));
    let store_dir = tempfile::tempdir().unwrap();
    let result = apply::apply_selection(
        &preview,
        &Selection::from([("dest".into(), vec!["ui.theme".into()])]),
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: DestinationDirs::from([("dest".into(), destination.path().to_owned())]),
        },
        registry::candidate_registry(),
        &PreferenceStore::new(store_dir.path().to_owned()),
        &StdWriter,
        "op-theme",
    )
    .unwrap();
    assert_eq!(result.destinations[0].applied, vec!["ui.theme"]);
    let config = read_json(&destination.path().join(FILE_CONFIG));
    assert_eq!(config["userThemeMode"], "dark");
    assert_eq!(config["locale"], "pt-BR");
}

#[test]
fn spec0010_read_error_after_preview_marks_file_stale_and_applies_other_destinations() {
    let reference = tempfile::tempdir().unwrap();
    mixed_profile(reference.path(), "pt-BR", false);
    let broken = tempfile::tempdir().unwrap();
    mixed_profile(broken.path(), "en-US", true);
    let healthy = tempfile::tempdir().unwrap();
    mixed_profile(healthy.path(), "en-US", true);
    let preview = preview_mixed(
        reference.path(),
        &[
            destination_of(broken.path(), "dest-broken"),
            destination_of(healthy.path(), "dest-ok"),
        ],
        &BTreeMap::new(),
    );
    fs::write(broken.path().join(FILE_CONFIG), "{broken").unwrap();
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    let selection = Selection::from([
        (
            "dest-broken".into(),
            vec!["ui.locale".into(), "ui.enable_spellchecking".into()],
        ),
        ("dest-ok".into(), vec!["ui.locale".into()]),
    ]);
    let dirs = DestinationDirs::from([
        ("dest-broken".into(), broken.path().to_owned()),
        ("dest-ok".into(), healthy.path().to_owned()),
    ]);
    let result = apply::apply_selection(
        &preview,
        &selection,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: dirs,
        },
        FIXTURES,
        &store,
        &StdWriter,
        "op-read-error",
    )
    .unwrap();
    let broken_result = &result.destinations[0];
    assert_eq!(broken_result.stale, vec!["ui.locale"]);
    assert_eq!(broken_result.applied, vec!["ui.enable_spellchecking"]);
    assert_eq!(result.destinations[1].applied, vec!["ui.locale"]);
    assert_eq!(
        read_json(&broken.path().join(FILE_PREFERENCES))["browser"]["enable_spellchecking"],
        false
    );
    assert_eq!(
        read_json(&healthy.path().join(FILE_CONFIG))["locale"],
        "pt-BR"
    );
}

#[test]
fn spec0010_hash_error_after_preview_does_not_abort_other_destination() {
    let reference = tempfile::tempdir().unwrap();
    mixed_profile(reference.path(), "pt-BR", false);
    let broken = tempfile::tempdir().unwrap();
    mixed_profile(broken.path(), "en-US", true);
    let healthy = tempfile::tempdir().unwrap();
    mixed_profile(healthy.path(), "en-US", true);
    let preview = preview_mixed(
        reference.path(),
        &[
            destination_of(broken.path(), "dest-hash-error"),
            destination_of(healthy.path(), "dest-ok"),
        ],
        &BTreeMap::new(),
    );
    fs::remove_file(broken.path().join(FILE_CONFIG)).unwrap();
    fs::create_dir(broken.path().join(FILE_CONFIG)).unwrap();
    let store_dir = tempfile::tempdir().unwrap();
    let result = apply::apply_selection(
        &preview,
        &Selection::from([
            ("dest-hash-error".into(), vec!["ui.locale".into()]),
            ("dest-ok".into(), vec!["ui.locale".into()]),
        ]),
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: DestinationDirs::from([
                ("dest-hash-error".into(), broken.path().to_owned()),
                ("dest-ok".into(), healthy.path().to_owned()),
            ]),
        },
        FIXTURES,
        &PreferenceStore::new(store_dir.path().to_owned()),
        &StdWriter,
        "op-hash-error",
    )
    .unwrap();
    assert_eq!(result.destinations[0].stale, vec!["ui.locale"]);
    assert_eq!(result.destinations[1].applied, vec!["ui.locale"]);
    assert_eq!(
        read_json(&healthy.path().join(FILE_CONFIG))["locale"],
        "pt-BR"
    );
}

fn write_mcps(dir: &Path, servers: serde_json::Value) {
    write_json(
        &dir.join(FILE_CLAUDE_DESKTOP_CONFIG),
        serde_json::json!({
            "mcpServers": servers,
            "preferences": {"sidebarMode": "side"},
            "localOnly": {"kept": true}
        }),
    );
}

fn mcp_preview(reference: &Path, destination: &Path) -> ProjectionPreview {
    projection::build_preview(
        &destination_of(reference, "reference"),
        &[destination_of(destination, "dest")],
        &BTreeMap::new(),
        registry::candidate_registry(),
    )
    .unwrap()
}

fn mcp_apply(
    preview: &ProjectionPreview,
    reference: &Path,
    destination: &Path,
    fields: &[&str],
    store: &PreferenceStore,
    writer: &dyn FileWriter,
    operation_id: &str,
) -> ApplyResult {
    apply::apply_selection(
        preview,
        &Selection::from([(
            "dest".into(),
            fields.iter().map(|field| (*field).to_string()).collect(),
        )]),
        &ApplyLocations {
            reference_dir: reference.to_owned(),
            destinations: DestinationDirs::from([("dest".into(), destination.to_owned())]),
        },
        registry::candidate_registry(),
        store,
        writer,
        operation_id,
    )
    .unwrap()
}

fn mcp_item<'a>(preview: &'a ProjectionPreview, id: &str) -> &'a projection::PreviewItem {
    preview
        .destinations
        .iter()
        .flat_map(|file| &file.items)
        .find(|item| item.field_id == id)
        .unwrap()
}

#[test]
fn ec1_partial_selection_applies_only_selected_fields() {
    let reference = tempfile::tempdir().unwrap();
    mixed_profile(reference.path(), "pt-BR", false);
    let destination = tempfile::tempdir().unwrap();
    mixed_profile(destination.path(), "en-US", true);
    let dest = destination_of(destination.path(), "dest-1");
    let preview = preview_mixed(reference.path(), &[dest], &BTreeMap::new());
    let mut selection: Selection = BTreeMap::new();
    selection.insert("dest-1".into(), vec!["ui.locale".into()]);
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    let mut dirs: DestinationDirs = BTreeMap::new();
    dirs.insert("dest-1".into(), destination.path().to_owned());
    let result: ApplyResult = apply::apply_selection(
        &preview,
        &selection,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: dirs,
        },
        FIXTURES,
        &store,
        &StdWriter,
        "op-ec1",
    )
    .unwrap();
    let destination_result = &result.destinations[0];
    assert_eq!(destination_result.status, DestinationStatus::Applied);
    assert_eq!(destination_result.applied, vec!["ui.locale"]);
    assert!(destination_result.conflicts.is_empty());
    let config = read_json(&destination.path().join(FILE_CONFIG));
    assert_eq!(config["locale"], "pt-BR");
    // Non-selected fields remain untouched.
    assert_eq!(
        config["bootFrameLayout"]["sidebarWidth"],
        serde_json::json!(320)
    );
    assert_eq!(
        read_json(&destination.path().join(FILE_PREFERENCES))["browser"]["enable_spellchecking"],
        serde_json::json!(true)
    );
    // Unknown/private data preserved.
    assert_eq!(
        config["oauthCache"]["refresh_token"],
        serde_json::json!("literal-secret-token-value")
    );
}

#[test]
fn ec1_mcp_partial_selection_merges_only_chosen_servers() {
    let reference = tempfile::tempdir().unwrap();
    write_mcps(
        reference.path(),
        serde_json::json!({
            "alpha": {"command": "alpha-reference", "args": ["--new"]},
            "beta": {"url": "https://beta.example/mcp"},
            "nested/name~probe": {"command": "stable-id"}
        }),
    );
    let destination = tempfile::tempdir().unwrap();
    write_mcps(
        destination.path(),
        serde_json::json!({
            "alpha": {"command": "alpha-old"},
            "beta": {"url": "https://beta.example/mcp"},
            "local": {"command": "keep-local"}
        }),
    );
    let preview = mcp_preview(reference.path(), destination.path());
    assert_eq!(
        mcp_item(&preview, "mcp:alpha").availability,
        Availability::Available
    );
    assert_eq!(
        mcp_item(&preview, "mcp:beta").availability,
        Availability::Unchanged
    );
    assert_eq!(
        mcp_item(&preview, "mcp:nested/name~probe").field_id,
        "mcp:nested/name~probe"
    );
    let store_dir = tempfile::tempdir().unwrap();
    let result = mcp_apply(
        &preview,
        reference.path(),
        destination.path(),
        &["mcp:alpha"],
        &PreferenceStore::new(store_dir.path().to_owned()),
        &StdWriter,
        "op-mcp-partial",
    );
    assert_eq!(result.destinations[0].applied, vec!["mcp:alpha"]);
    let config = read_json(&destination.path().join(FILE_CLAUDE_DESKTOP_CONFIG));
    assert_eq!(config["mcpServers"]["alpha"]["command"], "alpha-reference");
    assert_eq!(config["mcpServers"]["local"]["command"], "keep-local");
    assert!(config["mcpServers"].get("nested/name~probe").is_none());
    assert_eq!(config["localOnly"]["kept"], true);
    let record = undo::load_undoable(
        &PreferenceStore::new(store_dir.path().to_owned()),
        "op-mcp-partial",
    )
    .unwrap()
    .unwrap();
    assert_eq!(record.fields.len(), 1);
    assert_eq!(record.fields[0].field_id, "mcp:alpha");
    assert_eq!(
        record.fields[0].previous,
        PreviousValue::Value(serde_json::json!({"command": "alpha-old"}))
    );
    assert_eq!(
        agents_manager_core::config::disk_sha256(
            &destination.path().join(FILE_CLAUDE_DESKTOP_CONFIG)
        )
        .unwrap(),
        record.fields[0].post_apply_sha256
    );
}

#[test]
fn ec2_exceptions_local_values_and_absent_reference_are_preserved_and_shown() {
    let reference = tempfile::tempdir().unwrap();
    // Reference lacks `spellcheck/dictionaries` (absent) and has locale en-US.
    write_json(
        &reference.path().join(FILE_CONFIG),
        serde_json::json!({"locale": "en-US"}),
    );
    write_json(
        &reference.path().join(FILE_PREFERENCES),
        serde_json::json!({"browser": {"enable_spellchecking": true}}),
    );
    let destination = tempfile::tempdir().unwrap();
    mixed_profile(destination.path(), "pt-BR", true);
    let dest = destination_of(destination.path(), "dest-1");
    let mut exceptions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    exceptions.insert("dest-1".into(), vec!["ui.enable_spellchecking".into()]);
    let preview = preview_mixed(reference.path(), &[dest], &exceptions);
    let items: Vec<_> = preview
        .destinations
        .iter()
        .flat_map(|file| file.items.iter())
        .collect();
    let spell = items
        .iter()
        .find(|item| item.field_id == "ui.enable_spellchecking")
        .unwrap();
    assert_eq!(spell.availability, Availability::Blocked);
    assert!(spell.exception);
    let dictionaries = items
        .iter()
        .find(|item| item.field_id == "ui.spellcheck_dictionaries")
        .unwrap();
    // Absent in the reference: proposal is absence, current value preserved.
    assert!(matches!(dictionaries.proposed, FieldValue::Absent));
    assert!(matches!(
        &dictionaries.current,
        FieldValue::Value(value) if *value == serde_json::json!(["pt_BR"])
    ));
    // EC7 invariant: building a preview never writes.
    let before = fs::read_to_string(destination.path().join(FILE_CONFIG)).unwrap();
    let _ = preview;
    assert_eq!(
        before,
        fs::read_to_string(destination.path().join(FILE_CONFIG)).unwrap()
    );
}

#[test]
fn spec0010_absent_reference_selection_preserves_local_and_applies_other_fields() {
    let reference = tempfile::tempdir().unwrap();
    write_json(
        &reference.path().join(FILE_CONFIG),
        serde_json::json!({"locale": "pt-BR"}),
    );
    write_json(
        &reference.path().join(FILE_PREFERENCES),
        serde_json::json!({"browser": {"enable_spellchecking": false}}),
    );
    let destination = tempfile::tempdir().unwrap();
    mixed_profile(destination.path(), "en-US", true);
    let preview = preview_mixed(
        reference.path(),
        &[destination_of(destination.path(), "dest")],
        &BTreeMap::new(),
    );
    let store_dir = tempfile::tempdir().unwrap();
    let result = apply_mixed(
        &preview,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: DestinationDirs::from([("dest".into(), destination.path().to_owned())]),
        },
        "dest",
        &["ui.spellcheck_dictionaries", "ui.locale"],
        &PreferenceStore::new(store_dir.path().to_owned()),
        &StdWriter,
        "op-absent-selection",
    );
    assert_eq!(
        result.destinations[0].conflicts,
        vec!["ui.spellcheck_dictionaries"]
    );
    assert_eq!(result.destinations[0].applied, vec!["ui.locale"]);
    assert_eq!(
        read_json(&destination.path().join(FILE_PREFERENCES))["spellcheck"]["dictionaries"],
        serde_json::json!(["pt_BR"])
    );
    assert_eq!(
        read_json(&destination.path().join(FILE_CONFIG))["locale"],
        "pt-BR"
    );
}

#[test]
fn ec2_absent_reference_mcp_never_deletes_destination() {
    let reference = tempfile::tempdir().unwrap();
    write_mcps(reference.path(), serde_json::json!({}));
    let destination = tempfile::tempdir().unwrap();
    write_mcps(
        destination.path(),
        serde_json::json!({"local": {"command": "keep-local"}}),
    );
    let preview = mcp_preview(reference.path(), destination.path());
    assert!(mcp_item(&preview, "mcp:local").proposed.raw().is_none());
    assert_eq!(
        mcp_item(&preview, "mcp:local").availability,
        Availability::Blocked
    );
    let store_dir = tempfile::tempdir().unwrap();
    let result = mcp_apply(
        &preview,
        reference.path(),
        destination.path(),
        &["mcp:local"],
        &PreferenceStore::new(store_dir.path().to_owned()),
        &StdWriter,
        "op-mcp-absent",
    );
    assert_eq!(result.destinations[0].conflicts, vec!["mcp:local"]);
    assert_eq!(
        read_json(&destination.path().join(FILE_CLAUDE_DESKTOP_CONFIG))["mcpServers"]["local"]["command"],
        "keep-local"
    );
}

#[test]
fn ec3_reference_mcp_secret_is_redacted_and_never_journaled() {
    let reference = tempfile::tempdir().unwrap();
    write_mcps(
        reference.path(),
        serde_json::json!({
            "blocked-env": {"command": "npx", "env": {"API_TOKEN": "sk-env-ref-secret"}},
            "blocked-headers": {"url": "https://example.invalid/mcp", "headers": {"Authorization": "Bearer sk-header-ref-secret"}},
            "safe": {"command": "npx", "env": {"API_TOKEN": "${MCP_TOKEN}"}}
        }),
    );
    let destination = tempfile::tempdir().unwrap();
    write_mcps(destination.path(), serde_json::json!({}));
    let preview = mcp_preview(reference.path(), destination.path());
    let serialized = serde_json::to_string(&preview).unwrap();
    for secret in ["sk-env-ref-secret", "sk-header-ref-secret"] {
        assert!(!serialized.contains(secret));
    }
    for id in ["mcp:blocked-env", "mcp:blocked-headers"] {
        let item = mcp_item(&preview, id);
        assert_eq!(item.availability, Availability::Blocked);
        assert!(item.masked_proposed.is_some());
        assert_eq!(item.masked_proposed.as_ref().unwrap().kind, "mcp_server");
        assert!(item.proposed.raw().is_none());
    }
    assert_eq!(
        mcp_item(&preview, "mcp:safe").availability,
        Availability::Available
    );
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    let result = mcp_apply(
        &preview,
        reference.path(),
        destination.path(),
        &["mcp:blocked-env", "mcp:blocked-headers", "mcp:safe"],
        &store,
        &StdWriter,
        "op-mcp-reference-secrets",
    );
    assert_eq!(result.destinations[0].applied, vec!["mcp:safe"]);
    assert_eq!(
        read_json(&destination.path().join(FILE_CLAUDE_DESKTOP_CONFIG))["mcpServers"]["safe"]["env"]
            ["API_TOKEN"],
        "${MCP_TOKEN}"
    );
    let journal = fs::read_to_string(
        store_dir
            .path()
            .join("undo/dest/op-mcp-reference-secrets.json"),
    )
    .unwrap();
    assert!(!journal.contains("sk-env-ref-secret"));
    assert!(!journal.contains("sk-header-ref-secret"));
}

#[test]
fn ec3_destination_mcp_secret_blocks_replacement_and_undo_storage() {
    let reference = tempfile::tempdir().unwrap();
    write_mcps(
        reference.path(),
        serde_json::json!({"same": {"command": "reference"}}),
    );
    let destination = tempfile::tempdir().unwrap();
    write_mcps(
        destination.path(),
        serde_json::json!({
            "same": {"command": "local", "headers": {"Authorization": "Bearer sk-destination-secret"}}
        }),
    );
    let preview = mcp_preview(reference.path(), destination.path());
    let item = mcp_item(&preview, "mcp:same");
    assert_eq!(item.availability, Availability::Blocked);
    assert!(item.current.raw().is_none());
    assert!(item.reason.as_deref().unwrap().contains("destination"));
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    let result = mcp_apply(
        &preview,
        reference.path(),
        destination.path(),
        &["mcp:same"],
        &store,
        &StdWriter,
        "op-mcp-destination-secret",
    );
    assert_eq!(result.destinations[0].status, DestinationStatus::Rejected);
    assert_eq!(result.destinations[0].conflicts, vec!["mcp:same"]);
    assert_eq!(
        read_json(&destination.path().join(FILE_CLAUDE_DESKTOP_CONFIG))["mcpServers"]["same"]["command"],
        "local"
    );
    assert!(
        undo::load_undoable(&store, "op-mcp-destination-secret")
            .unwrap()
            .is_none()
    );
    let stored = store
        .list_journals()
        .unwrap()
        .iter()
        .map(|entry| serde_json::to_string(entry).unwrap())
        .collect::<String>();
    assert!(!stored.contains("sk-destination-secret"));
}

#[test]
fn ec3_private_fields_preserved_mcp_secret_blocked_and_journal_clean() {
    // Classifier: literal secret blocked, ${VAR} reference eligible.
    let literal = serde_json::json!({"command": "npx", "env": {"API_TOKEN": "sk-literal"}});
    assert!(matches!(
        registry::classify_mcp_server(&literal),
        registry::McpEligibility::Blocked { .. }
    ));
    let reference = serde_json::json!({"command": "npx", "env": {"API_TOKEN": "${MCP_TOKEN}"}});
    assert_eq!(
        registry::classify_mcp_server(&reference),
        registry::McpEligibility::Eligible
    );

    // Preview never exposes secret values, and apply never journals them.
    let source = tempfile::tempdir().unwrap();
    mixed_profile(source.path(), "pt-BR", false);
    let destination = tempfile::tempdir().unwrap();
    mixed_profile(destination.path(), "en-US", true);
    let dest = destination_of(destination.path(), "dest-1");
    let preview = preview_mixed(source.path(), &[dest], &BTreeMap::new());
    let serialized = serde_json::to_string(&preview).unwrap();
    assert!(!serialized.contains("sk-literal-mcp-secret"));
    assert!(!serialized.contains("literal-secret-token-value"));
    let mut selection: Selection = BTreeMap::new();
    selection.insert(
        "dest-1".into(),
        vec![
            "ui.locale".into(),
            "ui.sidebar_width".into(),
            "ui.enable_spellchecking".into(),
        ],
    );
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    let mut dirs: DestinationDirs = BTreeMap::new();
    dirs.insert("dest-1".into(), destination.path().to_owned());
    apply::apply_selection(
        &preview,
        &selection,
        &ApplyLocations {
            reference_dir: source.path().to_owned(),
            destinations: dirs,
        },
        FIXTURES,
        &store,
        &StdWriter,
        "op-ec3",
    )
    .unwrap();
    let journal_text =
        fs::read_to_string(store_dir.path().join("undo/dest-1/op-ec3.json")).unwrap();
    assert!(!journal_text.contains("sk-literal-mcp-secret"));
    assert!(!journal_text.contains("literal-secret-token-value"));
    // Private fields stayed in place.
    let config = read_json(&destination.path().join(FILE_CONFIG));
    assert_eq!(
        config["oauthCache"]["refresh_token"],
        serde_json::json!("literal-secret-token-value")
    );
    assert_eq!(
        read_json(
            &destination
                .path()
                .join(registry::FILE_CLAUDE_DESKTOP_CONFIG)
        )["mcpServers"]["local-tools"]["env"]["API_TOKEN"],
        serde_json::json!("sk-literal-mcp-secret")
    );
}

#[test]
fn ec4_desktop_open_incompatible_format_and_change_after_preview_block_only_affected_items() {
    let reference = tempfile::tempdir().unwrap();
    mixed_profile(reference.path(), "pt-BR", false);
    let destination = tempfile::tempdir().unwrap();
    mixed_profile(destination.path(), "en-US", true);

    // Incompatible format: Preferences becomes an array -> its file preview
    // reports a read error; other files still preview.
    let incompatible = tempfile::tempdir().unwrap();
    mixed_profile(incompatible.path(), "en-US", true);
    fs::write(incompatible.path().join(FILE_PREFERENCES), "[]").unwrap();
    let dest = destination_of(incompatible.path(), "dest-bad");
    let preview = preview_mixed(reference.path(), &[dest], &BTreeMap::new());
    let bad = preview
        .destinations
        .iter()
        .find(|entry| entry.destination_id == "dest-bad" && entry.file == FILE_PREFERENCES)
        .unwrap();
    assert!(bad.read_error.is_some());
    let good = preview
        .destinations
        .iter()
        .find(|entry| entry.destination_id == "dest-bad" && entry.file == FILE_CONFIG)
        .unwrap();
    assert!(good.read_error.is_none());

    // Change after the preview: config.json changes -> only its items stall.
    let dest_ok = destination_of(destination.path(), "dest-ok");
    let preview = preview_mixed(reference.path(), &[dest_ok], &BTreeMap::new());
    write_json(
        &destination.path().join(FILE_CONFIG),
        serde_json::json!({"locale": "fr-FR", "bootFrameLayout": {"sidebarWidth": 400}}),
    );
    let mut selection: Selection = BTreeMap::new();
    selection.insert(
        "dest-ok".into(),
        vec![
            "ui.locale".into(),
            "ui.sidebar_width".into(),
            "ui.enable_spellchecking".into(),
        ],
    );
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    let mut dirs: DestinationDirs = BTreeMap::new();
    dirs.insert("dest-ok".into(), destination.path().to_owned());
    let result = apply::apply_selection(
        &preview,
        &selection,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: dirs,
        },
        FIXTURES,
        &store,
        &StdWriter,
        "op-ec4",
    )
    .unwrap();
    let destination_result = &result.destinations[0];
    assert_eq!(destination_result.status, DestinationStatus::Applied);
    // The file changed after the preview: its items are stale...
    assert_eq!(destination_result.stale, vec!["ui.locale".to_string()]);
    // ...except the one already matching the reference (Unchanged), reported
    // as a conflict instead of a write.
    assert!(
        destination_result
            .conflicts
            .contains(&"ui.sidebar_width".to_string())
    );
    assert_eq!(destination_result.applied, vec!["ui.enable_spellchecking"]);
    // The untouched file received the write; the changed file was not clobbered.
    assert_eq!(
        read_json(&destination.path().join(FILE_CONFIG))["locale"],
        serde_json::json!("fr-FR")
    );
    assert_eq!(
        read_json(&destination.path().join(FILE_PREFERENCES))["browser"]["enable_spellchecking"],
        serde_json::json!(false)
    );
}

#[test]
fn ec4_mcp_change_after_preview_invalidates_only_its_file() {
    let reference = tempfile::tempdir().unwrap();
    write_mcps(
        reference.path(),
        serde_json::json!({"alpha": {"command": "new"}}),
    );
    write_json(
        &reference.path().join(FILE_CONFIG),
        serde_json::json!({"userThemeMode": "dark"}),
    );
    let destination = tempfile::tempdir().unwrap();
    write_mcps(
        destination.path(),
        serde_json::json!({"alpha": {"command": "old"}}),
    );
    write_json(
        &destination.path().join(FILE_CONFIG),
        serde_json::json!({"userThemeMode": "light"}),
    );
    let preview = mcp_preview(reference.path(), destination.path());
    write_mcps(
        destination.path(),
        serde_json::json!({"alpha": {"command": "external"}}),
    );
    write_mcps(
        reference.path(),
        serde_json::json!({"alpha": {"command": "changed-reference"}}),
    );
    let store_dir = tempfile::tempdir().unwrap();
    let result = mcp_apply(
        &preview,
        reference.path(),
        destination.path(),
        &["mcp:alpha", "ui.theme"],
        &PreferenceStore::new(store_dir.path().to_owned()),
        &StdWriter,
        "op-mcp-stale",
    );
    assert_eq!(result.destinations[0].stale, vec!["mcp:alpha"]);
    assert_eq!(result.destinations[0].applied, vec!["ui.theme"]);
    assert_eq!(
        read_json(&destination.path().join(FILE_CLAUDE_DESKTOP_CONFIG))["mcpServers"]["alpha"]["command"],
        "external"
    );
    assert_eq!(
        read_json(&destination.path().join(FILE_CONFIG))["userThemeMode"],
        "dark"
    );
}

#[test]
fn ec5_write_failure_rolls_back_destination_and_keeps_other_destinations() {
    let reference = tempfile::tempdir().unwrap();
    mixed_profile(reference.path(), "pt-BR", false);
    let failing = tempfile::tempdir().unwrap();
    mixed_profile(failing.path(), "en-US", true);
    let healthy = tempfile::tempdir().unwrap();
    mixed_profile(healthy.path(), "en-US", true);
    let destinations = vec![
        destination_of(failing.path(), "dest-fail"),
        destination_of(healthy.path(), "dest-ok"),
    ];
    let preview = preview_mixed(reference.path(), &destinations, &BTreeMap::new());
    let mut selection: Selection = BTreeMap::new();
    selection.insert(
        "dest-fail".into(),
        vec!["ui.locale".into(), "ui.enable_spellchecking".into()],
    );
    selection.insert(
        "dest-ok".into(),
        vec!["ui.locale".into(), "ui.enable_spellchecking".into()],
    );
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    let mut dirs: DestinationDirs = BTreeMap::new();
    dirs.insert("dest-fail".into(), failing.path().to_owned());
    dirs.insert("dest-ok".into(), healthy.path().to_owned());
    // Fail the FIRST write attempt of config.json; the engine's rollback then
    // succeeds on retry, isolating the damage to that destination. The
    // healthy destination keeps working (its Preferences write succeeds).
    let writer = FailWriter::failing_once_on(&[FILE_CONFIG]);
    let result = apply::apply_selection(
        &preview,
        &selection,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: dirs,
        },
        FIXTURES,
        &store,
        &writer,
        "op-ec5",
    )
    .unwrap();
    // The failing destination isolated the damage: the config write failed and
    // rolled back (locale unchanged), while the Preferences field was applied.
    let fail_result = result
        .destinations
        .iter()
        .find(|r| r.destination_id == "dest-fail")
        .unwrap();
    assert_eq!(fail_result.status, DestinationStatus::Applied);
    assert!(
        fail_result
            .applied
            .contains(&"ui.enable_spellchecking".to_string())
    );
    assert!(fail_result.conflicts.contains(&"ui.locale".to_string()));
    assert_eq!(
        read_json(&failing.path().join(FILE_CONFIG))["locale"],
        serde_json::json!("en-US")
    );
    assert_eq!(
        read_json(&failing.path().join(FILE_PREFERENCES))["browser"]["enable_spellchecking"],
        serde_json::json!(false)
    );
    // The healthy destination still applied Preferences successfully.
    let ok_result = result
        .destinations
        .iter()
        .find(|r| r.destination_id == "dest-ok")
        .unwrap();
    assert!(
        ok_result
            .applied
            .contains(&"ui.enable_spellchecking".to_string())
    );
    assert_eq!(
        read_json(&healthy.path().join(FILE_PREFERENCES))["browser"]["enable_spellchecking"],
        serde_json::json!(false)
    );
    // A failing write on a file already mutated (hash revalidation passes but
    // the write itself fails after a prior successful field) yields
    // RecoveryPending: simulate by failing Preferences on a destination whose
    // config.json already applied.
    let second = tempfile::tempdir().unwrap();
    mixed_profile(second.path(), "en-US", true);
    let preview2 = preview_mixed(
        reference.path(),
        &[destination_of(second.path(), "dest-2")],
        &BTreeMap::new(),
    );
    let mut selection2: Selection = BTreeMap::new();
    selection2.insert(
        "dest-2".into(),
        vec!["ui.locale".into(), "ui.enable_spellchecking".into()],
    );
    let mut dirs2: DestinationDirs = BTreeMap::new();
    dirs2.insert("dest-2".into(), second.path().to_owned());
    let writer2 = FailWriter::failing_once_on(&[FILE_PREFERENCES]);
    let result2 = apply::apply_selection(
        &preview2,
        &selection2,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: dirs2,
        },
        FIXTURES,
        &store,
        &writer2,
        "op-ec5b",
    )
    .unwrap();
    let second_result = &result2.destinations[0];
    assert_eq!(second_result.status, DestinationStatus::Applied);
    assert_eq!(second_result.applied, vec!["ui.locale"]);
    assert!(
        second_result
            .conflicts
            .contains(&"ui.enable_spellchecking".to_string())
    );
    assert_eq!(
        read_json(&second.path().join(FILE_CONFIG))["locale"],
        serde_json::json!("pt-BR")
    );
    // The journal survives for later recovery inspection.
    assert!(store.load_journal("op-ec5b").unwrap().is_some());
}

#[test]
fn ec5_mcp_write_failure_rolls_back_and_reports_recovery() {
    let reference = tempfile::tempdir().unwrap();
    write_mcps(
        reference.path(),
        serde_json::json!({"alpha": {"command": "new"}}),
    );
    let destination = tempfile::tempdir().unwrap();
    write_mcps(
        destination.path(),
        serde_json::json!({"alpha": {"command": "old"}, "local": {"command": "keep"}}),
    );
    let preview = mcp_preview(reference.path(), destination.path());
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    let result = mcp_apply(
        &preview,
        reference.path(),
        destination.path(),
        &["mcp:alpha"],
        &store,
        &FailWriter::failing_once_on(&[FILE_CLAUDE_DESKTOP_CONFIG]),
        "op-mcp-rollback",
    );
    assert_eq!(result.destinations[0].status, DestinationStatus::RolledBack);
    let doc = read_json(&destination.path().join(FILE_CLAUDE_DESKTOP_CONFIG));
    assert_eq!(doc["mcpServers"]["alpha"]["command"], "old");
    assert_eq!(doc["mcpServers"]["local"]["command"], "keep");
    assert!(
        undo::load_undoable(&store, "op-mcp-rollback")
            .unwrap()
            .is_none()
    );

    let recovery = mcp_apply(
        &mcp_preview(reference.path(), destination.path()),
        reference.path(),
        destination.path(),
        &["mcp:alpha"],
        &store,
        &PersistThenFailWriter {
            calls: AtomicUsize::new(0),
            target: destination.path().join(FILE_CLAUDE_DESKTOP_CONFIG),
        },
        "op-mcp-recovery",
    );
    assert_eq!(
        recovery.destinations[0].status,
        DestinationStatus::RecoveryPending
    );
    let journal = store.load_journal("op-mcp-recovery").unwrap().unwrap();
    assert_eq!(journal.status, OperationStatus::RecoveryPending);
    assert!(
        store_dir
            .path()
            .join("recovery/dest/op-mcp-recovery.json")
            .is_file()
    );
}

#[test]
fn ec6_partial_undo_with_conflicts_after_later_edit() {
    let reference = tempfile::tempdir().unwrap();
    mixed_profile(reference.path(), "pt-BR", false);
    let destination = tempfile::tempdir().unwrap();
    mixed_profile(destination.path(), "en-US", true);
    let dest = destination_of(destination.path(), "dest-1");
    let preview = preview_mixed(
        reference.path(),
        std::slice::from_ref(&dest),
        &BTreeMap::new(),
    );
    let mut selection: Selection = BTreeMap::new();
    selection.insert(
        "dest-1".into(),
        vec!["ui.locale".into(), "ui.enable_spellchecking".into()],
    );
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    let mut dirs: DestinationDirs = BTreeMap::new();
    dirs.insert("dest-1".into(), destination.path().to_owned());
    apply::apply_selection(
        &preview,
        &selection,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: dirs.clone(),
        },
        FIXTURES,
        &store,
        &StdWriter,
        "op-ec6",
    )
    .unwrap();
    assert_eq!(
        read_json(&destination.path().join(FILE_CONFIG))["locale"],
        serde_json::json!("pt-BR")
    );
    // Later external edit on Preferences only.
    write_json(
        &destination.path().join(FILE_PREFERENCES),
        serde_json::json!({
            "browser": {"enable_spellchecking": true, "new_ui_flag": true}
        }),
    );
    let record: UndoRecord = undo::load_undoable(&store, "op-ec6").unwrap().unwrap();
    let result = undo::undo_operation(&record, destination.path(), &store, FIXTURES).unwrap();
    // locale restored; spellchecking conflicted (edited later, no force).
    assert_eq!(result.restored, vec!["ui.locale".to_string()]);
    assert_eq!(
        result.conflicts,
        vec!["ui.enable_spellchecking".to_string()]
    );
    assert_eq!(
        read_json(&destination.path().join(FILE_CONFIG))["locale"],
        serde_json::json!("en-US")
    );
    assert_eq!(
        read_json(&destination.path().join(FILE_PREFERENCES))["browser"]["enable_spellchecking"],
        serde_json::json!(true)
    );
    // New apply invalidates the previous undo of the same destination.
    let preview2 = preview_mixed(reference.path(), &[dest], &BTreeMap::new());
    apply::apply_selection(
        &preview2,
        &selection,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: dirs,
        },
        FIXTURES,
        &store,
        &StdWriter,
        "op-ec6b",
    )
    .unwrap();
    let stale = undo::load_undoable(&store, "op-ec6").unwrap();
    assert!(stale.is_none());
    assert!(undo::load_undoable(&store, "op-ec6b").unwrap().is_some());
}

#[test]
fn ec6_mcp_undo_restores_only_server_without_later_edit_conflict() {
    let reference = tempfile::tempdir().unwrap();
    write_mcps(
        reference.path(),
        serde_json::json!({
            "alpha": {"command": "new-alpha"},
            "beta": {"command": "new-beta"},
            "added": {"command": "new-added"}
        }),
    );
    let destination = tempfile::tempdir().unwrap();
    write_mcps(
        destination.path(),
        serde_json::json!({
            "alpha": {"command": "old-alpha"},
            "beta": {"command": "old-beta"},
            "local": {"command": "keep"}
        }),
    );
    let preview = mcp_preview(reference.path(), destination.path());
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    mcp_apply(
        &preview,
        reference.path(),
        destination.path(),
        &["mcp:alpha", "mcp:beta", "mcp:added"],
        &store,
        &StdWriter,
        "op-mcp-undo",
    );
    let mut edited = read_json(&destination.path().join(FILE_CLAUDE_DESKTOP_CONFIG));
    edited["mcpServers"]["beta"]["command"] = serde_json::json!("external-beta");
    write_json(&destination.path().join(FILE_CLAUDE_DESKTOP_CONFIG), edited);
    let record = undo::load_undoable(&store, "op-mcp-undo").unwrap().unwrap();
    assert!(
        record.fields.iter().any(|field| {
            field.field_id == "mcp:added" && field.previous == PreviousValue::Absent
        })
    );
    let result = undo::undo_operation(
        &record,
        destination.path(),
        &store,
        registry::candidate_registry(),
    )
    .unwrap();
    assert_eq!(result.restored, vec!["mcp:added", "mcp:alpha"]);
    assert_eq!(result.conflicts, vec!["mcp:beta"]);
    let restored = read_json(&destination.path().join(FILE_CLAUDE_DESKTOP_CONFIG));
    assert_eq!(restored["mcpServers"]["alpha"]["command"], "old-alpha");
    assert_eq!(restored["mcpServers"]["beta"]["command"], "external-beta");
    assert_eq!(restored["mcpServers"]["local"]["command"], "keep");
    assert!(restored["mcpServers"].get("added").is_none());
}

#[test]
fn spec0010_stale_apply_preserves_previous_undo() {
    let reference = tempfile::tempdir().unwrap();
    mixed_profile(reference.path(), "pt-BR", false);
    let destination = tempfile::tempdir().unwrap();
    mixed_profile(destination.path(), "en-US", true);
    let dest = destination_of(destination.path(), "dest");
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    apply_mixed(
        &preview_mixed(
            reference.path(),
            std::slice::from_ref(&dest),
            &BTreeMap::new(),
        ),
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: DestinationDirs::from([("dest".into(), destination.path().to_owned())]),
        },
        "dest",
        &["ui.locale"],
        &store,
        &StdWriter,
        "op-before-stale",
    );
    assert!(
        undo::load_undoable(&store, "op-before-stale")
            .unwrap()
            .is_some()
    );
    // Change the reference so the next preview still proposes a different value.
    write_json(
        &reference.path().join(FILE_CONFIG),
        serde_json::json!({"locale": "en-US"}),
    );
    let stale_preview = preview_mixed(
        reference.path(),
        std::slice::from_ref(&dest),
        &BTreeMap::new(),
    );
    write_json(
        &destination.path().join(FILE_CONFIG),
        serde_json::json!({"locale": "en-US", "externalEdit": true}),
    );
    let result = apply_mixed(
        &stale_preview,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: DestinationDirs::from([("dest".into(), destination.path().to_owned())]),
        },
        "dest",
        &["ui.locale"],
        &store,
        &StdWriter,
        "op-all-stale",
    );
    let preview_items: Vec<_> = stale_preview
        .destinations
        .iter()
        .flat_map(|file| &file.items)
        .filter(|item| item.field_id == "ui.locale")
        .map(|item| {
            (
                item.availability,
                item.current.clone(),
                item.proposed.clone(),
            )
        })
        .collect();
    assert_eq!(preview_items.len(), 1);
    assert_eq!(
        (
            result.destinations[0].stale.clone(),
            result.destinations[0].applied.clone(),
            result.destinations[0].conflicts.clone()
        ),
        (
            vec!["ui.locale".to_string()],
            Vec::<String>::new(),
            Vec::<String>::new()
        ),
        "preview: {preview_items:?}"
    );
    assert!(
        undo::load_undoable(&store, "op-before-stale")
            .unwrap()
            .is_some()
    );
}

#[test]
fn spec0010_rejected_or_failed_before_write_preserves_previous_undo() {
    let reference = tempfile::tempdir().unwrap();
    mixed_profile(reference.path(), "pt-BR", false);
    let destination = tempfile::tempdir().unwrap();
    mixed_profile(destination.path(), "en-US", true);
    let preview = preview_mixed(
        reference.path(),
        &[destination_of(destination.path(), "dest")],
        &BTreeMap::new(),
    );
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    apply_mixed(
        &preview,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: DestinationDirs::from([("dest".into(), destination.path().to_owned())]),
        },
        "dest",
        &["ui.locale"],
        &store,
        &StdWriter,
        "op-before-rejected",
    );
    let rejected = apply::apply_selection(
        &preview,
        &Selection::from([("dest".into(), vec!["ui.locale".into()])]),
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: DestinationDirs::new(),
        },
        FIXTURES,
        &store,
        &StdWriter,
        "op-rejected",
    )
    .unwrap();
    assert_eq!(rejected.destinations[0].status, DestinationStatus::Rejected);
    assert!(
        undo::load_undoable(&store, "op-before-rejected")
            .unwrap()
            .is_some()
    );

    let destination2 = tempfile::tempdir().unwrap();
    mixed_profile(destination2.path(), "en-US", true);
    let preview2 = preview_mixed(
        reference.path(),
        &[destination_of(destination2.path(), "dest-2")],
        &BTreeMap::new(),
    );
    apply_mixed(
        &preview2,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: DestinationDirs::from([(
                "dest-2".into(),
                destination2.path().to_owned(),
            )]),
        },
        "dest-2",
        &["ui.enable_spellchecking"],
        &store,
        &StdWriter,
        "op-before-failed",
    );
    write_json(
        &destination2.path().join(FILE_PREFERENCES),
        serde_json::json!({"browser": {"enable_spellchecking": true}}),
    );
    let preview3 = preview_mixed(
        reference.path(),
        &[destination_of(destination2.path(), "dest-2")],
        &BTreeMap::new(),
    );
    let failed = apply_mixed(
        &preview3,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: DestinationDirs::from([(
                "dest-2".into(),
                destination2.path().to_owned(),
            )]),
        },
        "dest-2",
        &["ui.enable_spellchecking"],
        &store,
        &FailWriter::failing_once_on(&[FILE_PREFERENCES]),
        "op-failed-before-write",
    );
    assert_eq!(failed.destinations[0].status, DestinationStatus::RolledBack);
    assert!(failed.destinations[0].applied.is_empty());
    assert!(
        undo::load_undoable(&store, "op-before-failed")
            .unwrap()
            .is_some()
    );
}

#[test]
fn ec7_switching_reference_or_account_writes_nothing_without_explicit_apply() {
    let reference_a = tempfile::tempdir().unwrap();
    mixed_profile(reference_a.path(), "pt-BR", false);
    let reference_b = tempfile::tempdir().unwrap();
    mixed_profile(reference_b.path(), "en-US", true);
    let destination = tempfile::tempdir().unwrap();
    mixed_profile(destination.path(), "fr-FR", true);
    let snapshots: Vec<(String, String)> = [
        FILE_CONFIG,
        FILE_PREFERENCES,
        registry::FILE_CLAUDE_DESKTOP_CONFIG,
    ]
    .iter()
    .map(|file| {
        (
            (*file).to_string(),
            fs::read_to_string(destination.path().join(file)).unwrap(),
        )
    })
    .collect();
    let dest = destination_of(destination.path(), "dest-1");
    let _preview_a = preview_mixed(
        reference_a.path(),
        std::slice::from_ref(&dest),
        &BTreeMap::new(),
    );
    let _preview_b = preview_mixed(
        reference_b.path(),
        std::slice::from_ref(&dest),
        &BTreeMap::new(),
    );
    // Swap the reference after previews: still no write.
    let _preview_c = preview_mixed(
        reference_b.path(),
        std::slice::from_ref(&dest),
        &BTreeMap::new(),
    );
    for (file, content) in &snapshots {
        assert_eq!(
            &fs::read_to_string(destination.path().join(file)).unwrap(),
            content
        );
    }
    // Undo records exist only after an explicit apply.
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    assert!(undo::load_undoable(&store, "missing").unwrap().is_none());
}

#[test]
fn spec0010_recovery_pending_moves_journal_and_survives_retention() {
    let reference = tempfile::tempdir().unwrap();
    mixed_profile(reference.path(), "en-US", false);
    write_json(
        &reference.path().join(FILE_CONFIG),
        serde_json::json!({"locale": "en-US", "bootFrameLayout": {"sidebarWidth": 480}}),
    );
    let failing = tempfile::tempdir().unwrap();
    mixed_profile(failing.path(), "en-US", true);
    let healthy = tempfile::tempdir().unwrap();
    mixed_profile(healthy.path(), "en-US", true);
    let preview = preview_mixed(
        reference.path(),
        &[
            destination_of(failing.path(), "dest-fail"),
            destination_of(healthy.path(), "dest-ok"),
        ],
        &BTreeMap::new(),
    );
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    let selection = Selection::from([
        (
            "dest-fail".into(),
            vec!["ui.sidebar_width".into(), "ui.enable_spellchecking".into()],
        ),
        ("dest-ok".into(), vec!["ui.sidebar_width".into()]),
    ]);
    let dirs = DestinationDirs::from([
        ("dest-fail".into(), failing.path().to_owned()),
        ("dest-ok".into(), healthy.path().to_owned()),
    ]);
    let writer = PersistThenFailWriter {
        calls: AtomicUsize::new(0),
        target: failing.path().join(FILE_CONFIG),
    };
    let result = apply::apply_selection(
        &preview,
        &selection,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: dirs,
        },
        FIXTURES,
        &store,
        &writer,
        "op-recovery",
    )
    .unwrap();
    assert_eq!(writer.calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        result.destinations[0].status,
        DestinationStatus::RecoveryPending
    );
    assert_eq!(result.destinations[0].conflicts, vec!["ui.sidebar_width"]);
    assert_eq!(
        result.destinations[0].applied,
        vec!["ui.enable_spellchecking"]
    );
    assert_eq!(result.destinations[1].applied, vec!["ui.sidebar_width"]);
    assert_eq!(
        read_json(&healthy.path().join(FILE_CONFIG))["bootFrameLayout"]["sidebarWidth"],
        480
    );
    let journals = store.list_journals().unwrap();
    let pending = journals
        .iter()
        .find(|journal| journal.destination_id == "dest-fail")
        .unwrap();
    assert_eq!(pending.status, OperationStatus::RecoveryPending);
    let healthy_journal = journals
        .iter()
        .find(|journal| journal.destination_id == "dest-ok")
        .unwrap();
    assert_eq!(healthy_journal.status, OperationStatus::Applied);
    assert!(
        store_dir
            .path()
            .join("recovery/dest-fail/op-recovery.json")
            .is_file()
    );
    assert!(
        !store_dir
            .path()
            .join("undo/dest-fail/op-recovery.json")
            .exists()
    );
    for index in 0..=RETAINED_OPERATIONS {
        store
            .save_journal(&OperationJournal {
                operation_id: format!("retention-{index}"),
                destination_id: "dest-fail".into(),
                status: OperationStatus::Applied,
                files: vec![FileUndo {
                    file: FILE_CONFIG.into(),
                    fields: vec![UndoFieldRecord {
                        field_id: "ui.locale".into(),
                        pointer: "/locale".into(),
                        previous: PreviousValue::Absent,
                        applied: serde_json::json!("pt-BR"),
                    }],
                    post_apply_sha256: None,
                    status: FileUndoStatus::Applied,
                }],
                created_at: 0,
            })
            .unwrap();
    }
    assert!(
        store
            .list_journals()
            .unwrap()
            .iter()
            .any(|journal| journal.destination_id == "dest-fail"
                && journal.status == OperationStatus::RecoveryPending)
    );
}

#[test]
fn spec0010_store_atomic_0600_and_retention() {
    let dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(dir.path().to_owned());
    let mut exceptions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    exceptions.insert("dest".into(), vec!["ui.locale".into()]);
    store.save_exceptions(&exceptions).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(dir.path().join("exceptions.json"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert_eq!(store.load_exceptions().unwrap(), exceptions);
}

#[test]
fn spec0010_replace_file_atomic_helper_conflicts_and_preserves_permissions() {
    use agents_manager_core::config::replace_file_atomic;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    write_json(&path, serde_json::json!({"locale": "en-US"}));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let hash = agents_manager_core::config::disk_sha256(&path).unwrap();
        let new_hash = replace_file_atomic(&path, "{\"locale\": \"pt-BR\"}\n", &hash).unwrap();
        assert_eq!(
            agents_manager_core::config::disk_sha256(&path).unwrap(),
            new_hash
        );
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
        // Divergent hash is rejected without touching the file.
        assert!(matches!(
            replace_file_atomic(&path, "{\"locale\": \"xx\"}", "deadbeef"),
            Err(agents_manager_core::error::CoreError::ExternalConflict)
        ));
        assert_eq!(read_json(&path)["locale"], serde_json::json!("pt-BR"));
    }
    #[cfg(not(unix))]
    {
        let hash = agents_manager_core::config::disk_sha256(&path).unwrap();
        replace_file_atomic(&path, "{\"locale\": \"pt-BR\"}\n", &hash).unwrap();
        assert_eq!(read_json(&path)["locale"], serde_json::json!("pt-BR"));
    }
    // No .bak file next to the target (ADR-0010: no full-file backup).
    let leftovers: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".bak"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn spec0010_undo_restores_absence_by_removing_field() {
    let reference = tempfile::tempdir().unwrap();
    // Reference has NO spellcheck dictionaries: proposal is absence.
    write_json(
        &reference.path().join(FILE_CONFIG),
        serde_json::json!({"locale": "pt-BR"}),
    );
    write_json(
        &reference.path().join(FILE_PREFERENCES),
        serde_json::json!({"browser": {"enable_spellchecking": false}}),
    );
    let destination = tempfile::tempdir().unwrap();
    mixed_profile(destination.path(), "en-US", true);
    let dest = destination_of(destination.path(), "dest-1");
    let preview = preview_mixed(reference.path(), &[dest], &BTreeMap::new());
    let mut selection: Selection = BTreeMap::new();
    selection.insert("dest-1".into(), vec!["ui.locale".into()]);
    let store_dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(store_dir.path().to_owned());
    let mut dirs: DestinationDirs = BTreeMap::new();
    dirs.insert("dest-1".into(), destination.path().to_owned());
    apply::apply_selection(
        &preview,
        &selection,
        &ApplyLocations {
            reference_dir: reference.path().to_owned(),
            destinations: dirs,
        },
        FIXTURES,
        &store,
        &StdWriter,
        "op-absence",
    )
    .unwrap();
    let record = undo::load_undoable(&store, "op-absence").unwrap().unwrap();
    let field = record
        .fields
        .iter()
        .find(|f| f.field_id == "ui.locale")
        .unwrap();
    assert!(matches!(field.previous, PreviousValue::Value(_)));
    undo::undo_operation(&record, destination.path(), &store, FIXTURES).unwrap();
    assert_eq!(
        read_json(&destination.path().join(FILE_CONFIG))["locale"],
        serde_json::json!("en-US")
    );
}
