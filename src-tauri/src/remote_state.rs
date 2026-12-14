use agents_manager_core::{
    domain::{RemoteConfigDocument, SshEnvironment},
    error::CoreError,
};
use std::{
    collections::{HashMap, VecDeque},
    io::Read,
    sync::Mutex,
    time::{Duration, Instant},
};

/// Maximum number of active remote editing sessions retained in memory.
pub const MAX_REMOTE_SESSIONS: usize = 32;

/// Pending reviews expire quickly: a review holds a full draft (potentially
/// with secrets) in memory, and a stale one must never become saveable.
pub const REVIEW_TTL: Duration = Duration::from_secs(300);

/// CSPRNG token: 16 bytes (128 bits) of OS randomness, hex-encoded, with a
/// distinct per-purpose prefix (`handle-` for session handles, `review-` for
/// review tokens) so the two namespaces can never be confused or replayed
/// across purposes. Falls back to UUIDv4 entropy where `/dev/urandom` is
/// unavailable.
fn random_token(prefix: &str) -> String {
    let mut bytes = [0u8; 16];
    #[cfg(unix)]
    let filled = std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .is_ok();
    #[cfg(not(unix))]
    let filled = false;
    let hex = if filled {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    } else {
        uuid_fallback_hex(
            uuid::Uuid::new_v4().simple().to_string(),
            uuid::Uuid::new_v4().simple().to_string(),
        )
    };
    format!("{prefix}-{hex}")
}

/// Fallback entropy when `/dev/urandom` is unavailable. Each UUIDv4 carries
/// 122 random bits (the version nibble and the two variant bits are fixed),
/// so one UUID alone cannot fill a 128-bit token — and merely truncating
/// `first + second` to its last 32 hex chars would keep only the second
/// UUID's 122 bits. Instead, collect the *random* nibbles of both UUIDs
/// (dropping nibble 12, the version, and nibble 16, the variant high nibble
/// — 30 nibbles = 120 bits per UUID, 240 bits total, conservatively ignoring
/// the variant nibble's 2 random bits) and fold them into 32 nibbles by
/// XOR-ing successive 32-nibble chunks. Each folded nibble is the XOR of one
/// or two independent uniform nibbles over disjoint inputs, hence uniform
/// and independent: the result carries the full 128 bits (32 nibbles × 4)
/// drawn from the two UUIDs' combined entropy.
fn uuid_fallback_hex(first: String, second: String) -> String {
    let mut folded = [0u8; 32];
    let mut index = 0;
    for uuid in [&first, &second] {
        for (position, ch) in uuid.chars().enumerate() {
            if position == 12 || position == 16 {
                continue;
            }
            folded[index % 32] ^= ch.to_digit(16).unwrap_or(0) as u8;
            index += 1;
        }
    }
    folded.iter().map(|n| format!("{n:x}")).collect()
}

pub fn next_token() -> String {
    random_token("handle")
}

fn next_review_token() -> String {
    random_token("review")
}

pub struct ReviewVault<T> {
    reviews: HashMap<String, (String, T, Instant)>,
}
impl<T> Default for ReviewVault<T> {
    fn default() -> Self {
        Self {
            reviews: HashMap::new(),
        }
    }
}
impl<T> ReviewVault<T> {
    fn purge_expired(&mut self, now: Instant) {
        self.reviews.retain(|_, (_, _, expiry)| *expiry > now);
    }

    /// Issues a review for `session`, invalidating any previous pending
    /// review for the same session (at most one pending review per session).
    pub fn issue(&mut self, session: String, draft: T) -> String {
        let now = Instant::now();
        self.purge_expired(now);
        self.reviews.retain(|_, (owner, _, _)| owner != &session);
        let token = next_review_token();
        self.reviews
            .insert(token.clone(), (session, draft, now + REVIEW_TTL));
        token
    }
    pub fn invalidate(&mut self, session: &str) {
        self.reviews.retain(|_, (owner, _, _)| owner != session);
    }

    pub fn consume(&mut self, token: &str) -> Option<(String, T)> {
        let (session, draft, expiry) = self.reviews.remove(token)?;
        if expiry <= Instant::now() {
            return None;
        }
        self.reviews.retain(|_, (owner, _, _)| owner != &session);
        Some((session, draft))
    }
}

#[derive(Clone)]
pub struct RemoteSession {
    pub environment: SshEnvironment,
    pub revision: u64,
    pub document: RemoteConfigDocument,
    pub requires_verification: bool,
}

/// Identity of the authenticated destination a session is bound to: exactly the
/// physical fields `verify_remote_config` compares (`same_destination`) —
/// host_key/host/user/port/path/entry, deliberately *without* the registry
/// environment id, so two registry entries pointing at the same physical
/// destination dedupe/track saves as one destination. Used to dedupe active
/// sessions and to track in-flight saves.
pub fn destination_key(session: &RemoteSession) -> String {
    let doc = &session.document;
    format!(
        "{}\0{}\0{}\0{}\0{}\0{:?}",
        doc.host_key, doc.host, doc.user, doc.port, doc.path, doc.entry.id
    )
}

/// Snapshot taken when a verification read starts; publishing is only allowed
/// while no save for the same destination began or finished in the meantime.
pub struct VerifyGuard {
    pub handle: String,
    pub destination: String,
    pub generation: u64,
}

/// Baseline snapshot of per-destination save generations captured by
/// [`RemoteState::begin_open`] *before* an open read starts. Publishing via
/// [`RemoteState::insert_session_checked`] is refused if the destination's
/// generation moved since this snapshot (a save finished during the read,
/// so the document may be pre-rename content) or a save is in flight.
pub struct OpenGuard {
    pub generations: HashMap<String, u64>,
}

/// Bounded FIFO store of active remote editing sessions.
#[derive(Default)]
pub struct SessionStore {
    sessions: HashMap<String, RemoteSession>,
    order: VecDeque<String>,
}

impl SessionStore {
    /// Looks up a session by handle.
    pub fn get(&self, handle: &str) -> Option<&RemoteSession> {
        self.sessions.get(handle)
    }

    /// Looks up a mutable reference to a session by handle.
    pub fn get_mut(&mut self, handle: &str) -> Option<&mut RemoteSession> {
        self.sessions.get_mut(handle)
    }

    /// Inserts a session, evicting the oldest entries if already at [`MAX_REMOTE_SESSIONS`]
    /// and removing any other active session bound to the same destination.
    ///
    /// Returns the handles of any evicted sessions so callers can invalidate dependent state.
    pub fn insert(&mut self, handle: String, session: RemoteSession) -> Vec<String> {
        let mut evicted = Vec::new();
        let destination = destination_key(&session);
        let duplicates: Vec<String> = self
            .sessions
            .iter()
            .filter(|(existing_handle, existing)| {
                **existing_handle != handle && destination_key(existing) == destination
            })
            .map(|(existing_handle, _)| existing_handle.clone())
            .collect();
        for duplicate in duplicates {
            if self.sessions.remove(&duplicate).is_some() {
                evicted.push(duplicate);
            }
        }
        self.order.retain(|existing| !evicted.contains(existing));
        if self.sessions.contains_key(&handle) {
            self.order.retain(|existing| existing != &handle);
        } else {
            while self.sessions.len() >= MAX_REMOTE_SESSIONS {
                let Some(oldest) = self.order.pop_front() else {
                    break;
                };
                if self.sessions.remove(&oldest).is_some() {
                    evicted.push(oldest);
                }
            }
        }
        self.order.push_back(handle.clone());
        self.sessions.insert(handle, session);
        evicted
    }

    /// Removes and returns a session by handle.
    pub fn remove(&mut self, handle: &str) -> Option<RemoteSession> {
        let removed = self.sessions.remove(handle)?;
        self.order.retain(|existing| existing != handle);
        Some(removed)
    }

    /// Returns deduplicated SSH environments across active sessions in insertion order.
    pub fn connected_environments(&self) -> Vec<SshEnvironment> {
        let mut seen = std::collections::HashSet::new();
        let mut envs = Vec::new();
        for handle in &self.order {
            if let Some(session) = self.sessions.get(handle)
                && seen.insert(session.environment.id.clone())
            {
                envs.push(session.environment.clone());
            }
        }
        envs
    }
}

fn state_error() -> CoreError {
    CoreError::IoError {
        message: "Remote editor state unavailable.".into(),
    }
}

/// Save tracking for all destinations, behind a *single* lock so that
/// "is a save in flight?" and "what is the generation?" are always read
/// atomically together, and `finish_save` can bump the generation and clear
/// the in-flight mark atomically (no window in between).
#[derive(Default)]
struct SaveState {
    /// Destinations with a save currently in flight: destination key -> handle.
    in_flight: HashMap<String, String>,
    /// Per-destination counter bumped when a save finishes, so a verification
    /// read that started before/during the save can never publish its
    /// (possibly pre-rename) document as a fresh, unflagged session.
    generations: HashMap<String, u64>,
}

#[derive(Default)]
pub struct RemoteState {
    sessions: Mutex<SessionStore>,
    reviews: Mutex<ReviewVault<String>>,
    saves: Mutex<SaveState>,
}

impl RemoteState {
    /// Returns a cloned session for `handle`, or `CoreError::RemoteDestinationChanged` if missing.
    pub fn get_session(&self, handle: &str) -> Result<RemoteSession, CoreError> {
        self.sessions
            .lock()
            .map_err(|_| state_error())?
            .get(handle)
            .cloned()
            .ok_or(CoreError::RemoteDestinationChanged)
    }

    /// Stores a new session under `handle`, evicting the oldest session(s) beyond capacity
    /// and invalidating any pending reviews bound to evicted handles.
    pub fn insert_session(&self, handle: String, session: RemoteSession) -> Result<(), CoreError> {
        let destination = destination_key(&session);
        let mut sessions = self.sessions.lock().map_err(|_| state_error())?;
        let mut reviews = self.reviews.lock().map_err(|_| state_error())?;
        // Refuse to publish a fresh, unflagged session for a destination while
        // a save is in flight: its document may be the pre-rename content.
        // The saves lock is held across check + insert, so a concurrent
        // `finish_save` either lands entirely before (rejected above if it
        // was still in flight) or blocks until the insert is done.
        let saves = self.saves.lock().map_err(|_| state_error())?;
        if saves.in_flight.contains_key(&destination) {
            return Err(CoreError::RemoteDestinationChanged);
        }
        for evicted in sessions.insert(handle, session) {
            reviews.invalidate(&evicted);
        }
        Ok(())
    }

    /// Captures a snapshot of all destinations' save generations. Must be
    /// taken *before* the blocking read in `open_remote_config`, so that a
    /// save finishing during the read is detectable at publish time.
    pub fn begin_open(&self) -> Result<OpenGuard, CoreError> {
        let saves = self.saves.lock().map_err(|_| state_error())?;
        Ok(OpenGuard {
            generations: saves.generations.clone(),
        })
    }

    /// Like [`Self::insert_session`], but additionally refuses to publish if
    /// the destination's save generation changed since `guard` was captured
    /// (i.e. a save finished during the read — the document may be the
    /// pre-rename content, and publishing it unflagged would dedupe-evict
    /// the `requires_verification` session left by that save) or a save for
    /// the destination is in flight. The saves lock is held across check +
    /// insert, so a concurrent `finish_save` cannot slip between them.
    pub fn insert_session_checked(
        &self,
        handle: String,
        session: RemoteSession,
        guard: &OpenGuard,
    ) -> Result<(), CoreError> {
        let destination = destination_key(&session);
        let mut sessions = self.sessions.lock().map_err(|_| state_error())?;
        let mut reviews = self.reviews.lock().map_err(|_| state_error())?;
        let saves = self.saves.lock().map_err(|_| state_error())?;
        if saves.in_flight.contains_key(&destination)
            || saves.generations.get(&destination).copied().unwrap_or(0)
                != guard.generations.get(&destination).copied().unwrap_or(0)
        {
            return Err(CoreError::RemoteDestinationChanged);
        }
        for evicted in sessions.insert(handle, session) {
            reviews.invalidate(&evicted);
        }
        Ok(())
    }

    /// Issues a review token bound to an active, unflagged session handle.
    pub fn issue_review(&self, handle: &str, content: String) -> Result<String, CoreError> {
        let sessions = self.sessions.lock().map_err(|_| state_error())?;
        let session = sessions
            .get(handle)
            .ok_or(CoreError::RemoteDestinationChanged)?;
        if session.requires_verification {
            return Err(CoreError::RemoteDestinationChanged);
        }
        let destination = destination_key(session);
        let saves = self.saves.lock().map_err(|_| state_error())?;
        if saves.in_flight.contains_key(&destination) {
            return Err(CoreError::RemoteDestinationChanged);
        }
        drop(saves);
        let mut reviews = self.reviews.lock().map_err(|_| state_error())?;
        Ok(reviews.issue(handle.to_owned(), content))
    }

    /// Atomically consumes a review token, marks its owning session as requiring
    /// verification, and marks the destination as `SaveInFlight` until
    /// [`Self::finish_save`] is called with the returned handle.
    pub fn begin_save(
        &self,
        review_id: &str,
    ) -> Result<(String, RemoteSession, String), CoreError> {
        let mut sessions = self.sessions.lock().map_err(|_| state_error())?;
        let mut reviews = self.reviews.lock().map_err(|_| state_error())?;
        let (handle, content) = reviews
            .consume(review_id)
            .ok_or(CoreError::RemoteDestinationChanged)?;
        let session = sessions
            .get_mut(&handle)
            .ok_or(CoreError::RemoteDestinationChanged)?;
        if session.requires_verification {
            return Err(CoreError::RemoteDestinationChanged);
        }
        let destination = destination_key(session);
        let mut saves = self.saves.lock().map_err(|_| state_error())?;
        if saves.in_flight.contains_key(&destination) {
            return Err(CoreError::RemoteDestinationChanged);
        }
        saves.in_flight.insert(destination, handle.clone());
        session.requires_verification = true;
        Ok((handle, session.clone(), content))
    }

    /// Bumps the destination generation and releases the `SaveInFlight` mark
    /// for `handle`, atomically under the single saves lock: the generation
    /// is bumped *before* the mark is removed and both happen inside one
    /// lock acquisition, so no `begin_verify`/`publish_verified` check can
    /// observe "not in flight" together with the pre-bump generation.
    /// Invalidates any verification guard captured before/during the save.
    pub fn finish_save(&self, handle: &str) -> Result<(), CoreError> {
        let mut saves = self.saves.lock().map_err(|_| state_error())?;
        let Some(destination) = saves
            .in_flight
            .iter()
            .find(|(_, owner)| owner.as_str() == handle)
            .map(|(destination, _)| destination.clone())
        else {
            return Ok(());
        };
        let generation = saves.generations.entry(destination.clone()).or_insert(0);
        *generation = generation.saturating_add(1);
        saves
            .in_flight
            .retain(|dest, owner| !(dest == &destination && owner == handle));
        Ok(())
    }

    /// Captures the destination + save generation for a verification read of
    /// `handle`. Fails while a save for that destination is in flight.
    pub fn begin_verify(&self, handle: &str) -> Result<VerifyGuard, CoreError> {
        let sessions = self.sessions.lock().map_err(|_| state_error())?;
        let session = sessions
            .get(handle)
            .ok_or(CoreError::RemoteDestinationChanged)?;
        let destination = destination_key(session);
        // Single lock: the in-flight check and the generation snapshot are
        // atomic w.r.t. `finish_save` (which bumps, then unmarks, under the
        // same lock).
        let saves = self.saves.lock().map_err(|_| state_error())?;
        if saves.in_flight.contains_key(&destination) {
            return Err(CoreError::RemoteDestinationChanged);
        }
        Ok(VerifyGuard {
            handle: handle.to_owned(),
            generation: saves.generations.get(&destination).copied().unwrap_or(0),
            destination,
        })
    }

    /// Atomically replaces the guarded session with a freshly read one, only if
    /// no save for the destination is in flight and none finished since the
    /// guard was captured. Same-destination sessions are deduped by insertion.
    pub fn publish_verified(
        &self,
        guard: &VerifyGuard,
        handle: String,
        session: RemoteSession,
    ) -> Result<(), CoreError> {
        let mut sessions = self.sessions.lock().map_err(|_| state_error())?;
        let mut reviews = self.reviews.lock().map_err(|_| state_error())?;
        if destination_key(&session) != guard.destination
            || !sessions.sessions.contains_key(&guard.handle)
        {
            return Err(CoreError::RemoteDestinationChanged);
        }
        // Hold the saves lock across both checks *and* the insert below, so a
        // concurrent `finish_save` cannot bump the generation (or clear the
        // mark) in the gap between checking and publishing a stale document.
        let saves = self.saves.lock().map_err(|_| state_error())?;
        if saves.in_flight.contains_key(&guard.destination)
            || saves
                .generations
                .get(&guard.destination)
                .copied()
                .unwrap_or(0)
                != guard.generation
        {
            return Err(CoreError::RemoteDestinationChanged);
        }
        for evicted in sessions.insert(handle, session) {
            reviews.invalidate(&evicted);
        }
        reviews.invalidate(&guard.handle);
        Ok(())
    }

    /// Removes a session and invalidates any pending reviews bound to it.
    pub fn remove_session(&self, handle: &str) -> Result<(), CoreError> {
        let mut sessions = self.sessions.lock().map_err(|_| state_error())?;
        let mut reviews = self.reviews.lock().map_err(|_| state_error())?;
        sessions.remove(handle);
        reviews.invalidate(handle);
        Ok(())
    }

    /// Returns the deduplicated list of SSH environments with active sessions.
    pub fn connected_environments(&self) -> Result<Vec<SshEnvironment>, CoreError> {
        Ok(self
            .sessions
            .lock()
            .map_err(|_| state_error())?
            .connected_environments())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use agents_manager_core::domain::{
        AgentKind, ConfigFormat, RemoteConfigEntry, RemoteConfigId, SshConnection,
    };

    #[test]
    fn uuid_fallback_combines_both_uuids_into_32_hex_chars() {
        let first = "a".repeat(32);
        let second = "b".repeat(32);
        let hex = uuid_fallback_hex(first.clone(), second.clone());
        assert_eq!(hex.len(), 32);
        assert!(hex.chars().all(|c| c.is_ascii_hexdigit()), "{hex}");
        // Both UUIDs contribute: 28 nibbles are `a ^ b`, then `a`, `a`, `b`, `b`
        // (positions 12/16 of each UUID are the fixed version/variant nibbles
        // and are dropped before folding).
        assert_eq!(hex, format!("{}aabb", "1".repeat(28)));
        assert_ne!(hex, first);
        assert_ne!(hex, second);
        // Deterministic combination of the inputs.
        assert_eq!(hex, uuid_fallback_hex(first.clone(), second.clone()));
        // Changing either UUID — even only its last random nibble — changes
        // the output, so no UUID is silently discarded.
        let other_first = format!("c{}", "a".repeat(31));
        assert_ne!(hex, uuid_fallback_hex(other_first, second.clone()));
        let other_second = format!("{}c", "b".repeat(31));
        assert_ne!(hex, uuid_fallback_hex(first, other_second));
    }

    fn sample_session(index: usize) -> RemoteSession {
        RemoteSession {
            environment: SshEnvironment {
                id: format!("env-{index}"),
                name: format!("Env {index}"),
                connection: SshConnection::Alias {
                    alias: format!("host-{index}"),
                },
            },
            revision: index as u64,
            document: RemoteConfigDocument {
                entry: RemoteConfigEntry {
                    id: RemoteConfigId::CodexConfig,
                    agent: AgentKind::Codex,
                    label: "config".into(),
                    format: ConfigFormat::Toml,
                },
                host: format!("host-{index}"),
                user: "user".into(),
                port: 22,
                path: format!("/home/user/.codex/config-{index}.toml"),
                content: format!("content-{index}"),
                sha256: format!("sha-{index}"),
                secret_spans: vec![],
                host_key: "key".into(),
                device: 1,
                inode: index as u64,
                mode: 0o600,
                uid: 1,
                gid: 1,
                metadata_hash: format!("meta-{index}"),
            },
            requires_verification: false,
        }
    }

    #[test]
    fn confirmation_is_bound_to_content_and_consumed_once() {
        let mut vault = ReviewVault::default();
        let token = vault.issue("session".into(), "draft".to_owned());
        assert_eq!(
            vault.consume(&token),
            Some(("session".into(), "draft".to_owned()))
        );
        assert!(vault.consume(&token).is_none());
    }
    #[test]
    fn issuing_a_new_review_invalidates_the_previous_pending_one() {
        let mut vault = ReviewVault::default();
        let first = vault.issue("session".into(), "one".to_owned());
        let second = vault.issue("session".into(), "two".to_owned());
        assert!(vault.consume(&first).is_none());
        assert_eq!(
            vault.consume(&second),
            Some(("session".into(), "two".to_owned()))
        );
        assert!(vault.consume(&second).is_none());
    }

    #[test]
    fn tokens_are_csprng_shaped_with_distinct_prefixes_and_no_reuse() {
        assert!(next_token().starts_with("handle-"));
        let mut vault = ReviewVault::default();
        let one = vault.issue("s".into(), "one".to_owned());
        let two = vault.issue("other".into(), "two".to_owned());
        for token in [&one, &two] {
            assert!(token.starts_with("review-"), "{token}");
            let suffix = token.strip_prefix("review-").unwrap();
            assert_eq!(suffix.len(), 32, "128-bit hex token: {token}");
            assert!(suffix.chars().all(|c| c.is_ascii_hexdigit()), "{token}");
        }
        assert_ne!(one, two);
        assert_ne!(next_token(), next_token());
    }

    #[test]
    fn expired_reviews_cannot_be_consumed_and_are_purged_on_issue() {
        let mut vault: ReviewVault<String> = ReviewVault::default();
        vault.reviews.insert(
            "review-expired".into(),
            (
                "session".into(),
                "stale".to_owned(),
                Instant::now() - Duration::from_secs(1),
            ),
        );
        assert!(vault.consume("review-expired").is_none());
        // Re-insert expired and confirm the next issue purges it.
        vault.reviews.insert(
            "review-expired-2".into(),
            (
                "other".into(),
                "stale".to_owned(),
                Instant::now() - Duration::from_secs(1),
            ),
        );
        vault.issue("session".into(), "fresh".to_owned());
        assert!(!vault.reviews.contains_key("review-expired-2"));
    }

    #[test]
    fn session_store_evicts_oldest_when_exceeding_max_capacity() {
        let mut store = SessionStore::default();
        for index in 0..MAX_REMOTE_SESSIONS {
            let evicted = store.insert(format!("handle-{index}"), sample_session(index));
            assert!(evicted.is_empty());
        }
        assert_eq!(store.sessions.len(), MAX_REMOTE_SESSIONS);

        let evicted = store.insert(
            format!("handle-{MAX_REMOTE_SESSIONS}"),
            sample_session(MAX_REMOTE_SESSIONS),
        );
        assert_eq!(evicted, vec!["handle-0".to_owned()]);
        assert_eq!(store.sessions.len(), MAX_REMOTE_SESSIONS);
        assert!(store.get("handle-0").is_none());
        assert!(store.get("handle-1").is_some());
        assert!(
            store
                .get(&format!("handle-{MAX_REMOTE_SESSIONS}"))
                .is_some()
        );

        // Removing a session frees capacity so the next insertion does not evict.
        assert!(store.remove("handle-1").is_some());
        let next = MAX_REMOTE_SESSIONS + 1;
        assert!(
            store
                .insert(format!("handle-{next}"), sample_session(next))
                .is_empty()
        );
        assert_eq!(store.sessions.len(), MAX_REMOTE_SESSIONS);
        assert!(store.get("handle-2").is_some());
    }

    #[test]
    fn evicting_session_invalidates_its_pending_reviews() {
        let state = RemoteState::default();
        state
            .insert_session("s-0".into(), sample_session(0))
            .unwrap();
        let evicted_review = state.issue_review("s-0", "draft-0".into()).unwrap();

        state
            .insert_session("s-1".into(), sample_session(1))
            .unwrap();
        let retained_review = state.issue_review("s-1", "draft-1".into()).unwrap();

        for index in 2..=MAX_REMOTE_SESSIONS {
            state
                .insert_session(format!("s-{index}"), sample_session(index))
                .unwrap();
        }

        assert!(matches!(
            state.get_session("s-0"),
            Err(CoreError::RemoteDestinationChanged)
        ));
        assert!(
            state
                .reviews
                .lock()
                .unwrap()
                .consume(&evicted_review)
                .is_none()
        );
        assert!(matches!(
            state.begin_save(&evicted_review),
            Err(CoreError::RemoteDestinationChanged)
        ));

        assert!(state.get_session("s-1").is_ok());
        let (handle, session, content) = state.begin_save(&retained_review).unwrap();
        assert_eq!(content, "draft-1");
        assert!(session.requires_verification);
        state.finish_save(&handle).unwrap();
    }

    #[test]
    fn save_in_flight_blocks_verify_and_stale_guard_never_publishes() {
        let state = RemoteState::default();
        state
            .insert_session("s-0".into(), sample_session(0))
            .unwrap();
        // Guard captured before the save starts (e.g. its read raced the save).
        let stale_guard = state.begin_verify("s-0").unwrap();
        let review = state.issue_review("s-0", "draft".into()).unwrap();
        let (handle, session, _) = state.begin_save(&review).unwrap();
        assert!(session.requires_verification);

        // While the save is in flight, verify cannot start or publish.
        assert!(matches!(
            state.begin_verify("s-0"),
            Err(CoreError::RemoteDestinationChanged)
        ));
        let fresh = sample_session(0);
        assert!(matches!(
            state.publish_verified(&stale_guard, "s-0-new".into(), fresh.clone()),
            Err(CoreError::RemoteDestinationChanged)
        ));

        state.finish_save(&handle).unwrap();

        // The pre-save guard is now stale (generation bumped): still rejected.
        assert!(matches!(
            state.publish_verified(&stale_guard, "s-0-new".into(), fresh.clone()),
            Err(CoreError::RemoteDestinationChanged)
        ));
        assert!(state.get_session("s-0-new").is_err());

        // A guard captured after the save finished publishes and replaces s-0.
        let guard = state.begin_verify("s-0").unwrap();
        state
            .publish_verified(&guard, "s-0-new".into(), fresh)
            .unwrap();
        assert!(state.get_session("s-0-new").is_ok());
        assert!(matches!(
            state.get_session("s-0"),
            Err(CoreError::RemoteDestinationChanged)
        ));
    }

    #[test]
    fn inserting_session_dedupes_same_destination_and_invalidates_its_reviews() {
        let state = RemoteState::default();
        state
            .insert_session("s-a".into(), sample_session(0))
            .unwrap();
        let review_a = state.issue_review("s-a", "draft-a".into()).unwrap();
        state
            .insert_session("s-b".into(), sample_session(0))
            .unwrap();
        assert!(matches!(
            state.get_session("s-a"),
            Err(CoreError::RemoteDestinationChanged)
        ));
        assert!(state.get_session("s-b").is_ok());
        assert!(matches!(
            state.begin_save(&review_a),
            Err(CoreError::RemoteDestinationChanged)
        ));
    }

    #[test]
    fn inserting_new_session_during_save_is_refused_and_not_published() {
        let state = RemoteState::default();
        state
            .insert_session("s-0".into(), sample_session(0))
            .unwrap();
        let review = state.issue_review("s-0", "draft".into()).unwrap();
        let (handle, _, _) = state.begin_save(&review).unwrap();

        // `open_remote_config` publishes through `insert_session`: while the
        // save is in flight a fresh unflagged session for the same
        // destination must be refused and must not replace the original.
        assert!(matches!(
            state.insert_session("s-open".into(), sample_session(0)),
            Err(CoreError::RemoteDestinationChanged)
        ));
        assert!(state.get_session("s-open").is_err());
        assert!(state.get_session("s-0").is_ok());

        // A different destination is unaffected by the in-flight save.
        state
            .insert_session("s-1".into(), sample_session(1))
            .unwrap();

        state.finish_save(&handle).unwrap();
        // After the save finishes, opening the same destination works again.
        state
            .insert_session("s-open".into(), sample_session(0))
            .unwrap();
        assert!(state.get_session("s-open").is_ok());
    }

    #[test]
    fn open_with_pre_save_snapshot_is_refused_after_finish_save() {
        let state = RemoteState::default();
        state
            .insert_session("s-0".into(), sample_session(0))
            .unwrap();
        // Open baseline captured before the read starts (as in
        // `open_remote_config`, before its `spawn_blocking` read).
        let stale_guard = state.begin_open().unwrap();
        let review = state.issue_review("s-0", "draft".into()).unwrap();
        let (handle, _, _) = state.begin_save(&review).unwrap();

        // Still in flight: refused.
        assert!(matches!(
            state.insert_session_checked("s-open".into(), sample_session(0), &stale_guard),
            Err(CoreError::RemoteDestinationChanged)
        ));

        // The save finishes during the read: no longer in flight, but the
        // generation moved, so the possibly pre-rename document must not
        // publish unflagged (it would dedupe-evict the flagged s-0).
        state.finish_save(&handle).unwrap();
        assert!(matches!(
            state.insert_session_checked("s-open".into(), sample_session(0), &stale_guard),
            Err(CoreError::RemoteDestinationChanged)
        ));
        assert!(state.get_session("s-open").is_err());
        let original = state.get_session("s-0").unwrap();
        assert!(original.requires_verification);

        // Happy path: a fresh baseline with no intervening save publishes
        // (and dedupes the flagged session as before).
        let guard = state.begin_open().unwrap();
        state
            .insert_session_checked("s-open".into(), sample_session(0), &guard)
            .unwrap();
        assert!(state.get_session("s-open").is_ok());
        assert!(matches!(
            state.get_session("s-0"),
            Err(CoreError::RemoteDestinationChanged)
        ));
    }

    #[test]
    fn destination_key_ignores_registry_env_id() {
        // Same physical destination (doc fields) under a different registry
        // environment id must be the same destination for dedupe/save
        // tracking (aligned with `same_destination`).
        let mut renamed = sample_session(0);
        renamed.environment.id = "env-other-registry-entry".into();
        assert_eq!(
            destination_key(&renamed),
            destination_key(&sample_session(0))
        );

        let state = RemoteState::default();
        state
            .insert_session("s-a".into(), sample_session(0))
            .unwrap();
        state.insert_session("s-b".into(), renamed).unwrap();
        assert!(matches!(
            state.get_session("s-a"),
            Err(CoreError::RemoteDestinationChanged)
        ));
        assert!(state.get_session("s-b").is_ok());
    }

    #[test]
    fn saving_under_one_registry_id_blocks_insert_under_another() {
        let state = RemoteState::default();
        state
            .insert_session("s-a".into(), sample_session(0))
            .unwrap();
        let review = state.issue_review("s-a", "draft".into()).unwrap();
        let (handle, _, _) = state.begin_save(&review).unwrap();

        let mut renamed = sample_session(0);
        renamed.environment.id = "env-other-registry-entry".into();
        assert!(matches!(
            state.insert_session("s-b".into(), renamed),
            Err(CoreError::RemoteDestinationChanged)
        ));
        state.finish_save(&handle).unwrap();
    }

    #[test]
    fn stale_guard_publish_raced_with_finish_save_never_lands() {
        // The (b) window: `finish_save` removing the mark before bumping the
        // generation. Race publish vs. finish repeatedly; the pre-save guard
        // must never publish, whichever side wins.
        for _ in 0..32 {
            let state = std::sync::Arc::new(RemoteState::default());
            state
                .insert_session("s-0".into(), sample_session(0))
                .unwrap();
            let guard = state.begin_verify("s-0").unwrap();
            let review = state.issue_review("s-0", "draft".into()).unwrap();
            let (handle, _, _) = state.begin_save(&review).unwrap();

            let publisher = {
                let state = state.clone();
                std::thread::spawn(move || {
                    state.publish_verified(&guard, "s-new".into(), sample_session(0))
                })
            };
            state.finish_save(&handle).unwrap();
            assert!(matches!(
                publisher.join().unwrap(),
                Err(CoreError::RemoteDestinationChanged)
            ));
            assert!(state.get_session("s-new").is_err());
        }
    }

    #[test]
    fn finish_save_without_mark_is_noop_and_does_not_bump_generation() {
        let state = RemoteState::default();
        state
            .insert_session("s-0".into(), sample_session(0))
            .unwrap();
        let review = state.issue_review("s-0", "draft".into()).unwrap();
        let (handle, _, _) = state.begin_save(&review).unwrap();
        state.finish_save(&handle).unwrap();

        let guard = state.begin_verify("s-0").unwrap();
        // Second finish for the same handle: no mark left, must not bump
        // (or the fresh guard above would be spuriously invalidated).
        state.finish_save(&handle).unwrap();
        state
            .publish_verified(&guard, "s-new".into(), sample_session(0))
            .unwrap();
        assert!(state.get_session("s-new").is_ok());
    }

    #[test]
    fn connected_environments_deduplicates_sessions_by_env_id() {
        let state = RemoteState::default();
        assert!(state.connected_environments().unwrap().is_empty());

        state
            .insert_session("s-0".into(), sample_session(0))
            .unwrap();
        state
            .insert_session("s-0-second".into(), sample_session(0))
            .unwrap();
        state
            .insert_session("s-1".into(), sample_session(1))
            .unwrap();

        let envs = state.connected_environments().unwrap();
        assert_eq!(envs.len(), 2);
        assert_eq!(envs[0].id, "env-0");
        assert_eq!(envs[1].id, "env-1");
    }
}
