//! Why a provider request failed, where the account status depends on it.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureKind {
    /// The credential or session was refused: the user must sign in again.
    AuthRejected,
    RateLimited,
    /// Network, billing, incompatible response, local storage and the rest.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProviderFailure {
    pub kind: FailureKind,
    /// Shown to the user as is.
    pub message: String,
}

impl ProviderFailure {
    pub(crate) fn auth_rejected(message: impl Into<String>) -> Self {
        Self {
            kind: FailureKind::AuthRejected,
            message: message.into(),
        }
    }

    pub(crate) fn rate_limited(message: impl Into<String>) -> Self {
        Self {
            kind: FailureKind::RateLimited,
            message: message.into(),
        }
    }
}

impl From<String> for ProviderFailure {
    fn from(message: String) -> Self {
        Self {
            kind: FailureKind::Other,
            message,
        }
    }
}

impl From<&str> for ProviderFailure {
    fn from(message: &str) -> Self {
        Self::from(message.to_owned())
    }
}

impl From<ProviderFailure> for String {
    fn from(failure: ProviderFailure) -> Self {
        failure.message
    }
}
