//! How long a keyring call may wait. Reading or clearing an entry can show an
//! unlock prompt: someone who started the action gets time to answer it, while
//! background work gives up soon instead of piling up behind a dialog.
use super::{COMMAND_TIMEOUT, USER_PROMPT_TIMEOUT};
use std::{cell::Cell, time::Duration};

thread_local! {
    static USER_WAITING: Cell<bool> = const { Cell::new(false) };
}

struct Restore(bool);

impl Drop for Restore {
    fn drop(&mut self) {
        USER_WAITING.set(self.0);
    }
}

/// Runs an action the user started. Covers keyring calls made on this thread.
pub(crate) fn for_user<T>(action: impl FnOnce() -> T) -> T {
    let _restore = Restore(USER_WAITING.replace(true));
    action()
}

pub(super) fn timeout() -> Duration {
    if USER_WAITING.get() {
        USER_PROMPT_TIMEOUT
    } else {
        COMMAND_TIMEOUT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_actions_the_user_started_wait_for_a_prompt() {
        assert_eq!(timeout(), COMMAND_TIMEOUT);
        for_user(|| {
            for_user(|| assert_eq!(timeout(), USER_PROMPT_TIMEOUT));
            assert_eq!(timeout(), USER_PROMPT_TIMEOUT);
        });
        assert_eq!(timeout(), COMMAND_TIMEOUT);
    }
}
