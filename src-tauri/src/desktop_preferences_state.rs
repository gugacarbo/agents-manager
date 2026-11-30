use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use agents_manager_claude_accounts::desktop_preferences::projection::ProjectionPreview;
use agents_manager_core::error::CoreError;

pub(crate) struct Review {
    pub projection: ProjectionPreview,
    pub identities: BTreeMap<String, Option<String>>,
    pub blocked_destinations: BTreeMap<String, String>,
}

type CurrentReview = Option<(String, Arc<Review>)>;

/// Only the latest review is retained. Its projection stays in Rust and is
/// consumed only when a mutation starts.
#[derive(Clone, Default)]
pub struct DesktopPreferencesState(Arc<Mutex<CurrentReview>>);

impl DesktopPreferencesState {
    pub(crate) fn issue(&self, id: String, review: Review) -> Result<(), CoreError> {
        *self.0.lock().map_err(|_| unavailable())? = Some((id, Arc::new(review)));
        Ok(())
    }

    pub(crate) fn snapshot(&self, id: &str) -> Result<Arc<Review>, CoreError> {
        let guard = self.0.lock().map_err(|_| unavailable())?;
        match guard.as_ref() {
            Some((expected, review)) if expected == id => Ok(Arc::clone(review)),
            _ => Err(missing_review()),
        }
    }

    pub(crate) fn consume(&self, review: &Arc<Review>) -> Result<(), CoreError> {
        let mut guard = self.0.lock().map_err(|_| unavailable())?;
        if guard
            .as_ref()
            .is_some_and(|(_, current)| Arc::ptr_eq(current, review))
        {
            *guard = None;
            Ok(())
        } else {
            Err(missing_review())
        }
    }
}

fn missing_review() -> CoreError {
    CoreError::NotFound {
        target: "current preference review; create a new preview".into(),
    }
}

fn unavailable() -> CoreError {
    CoreError::IoError {
        message: "Preference review state is unavailable.".into(),
    }
}
