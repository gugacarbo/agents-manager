//! Identity comparison between stored and candidate Codex identities.

use super::CodexIdentity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IdentityMatch {
    Match,
    Mismatch,
    Unknown,
}

pub(super) fn compare_identity(saved: &CodexIdentity, candidate: &CodexIdentity) -> IdentityMatch {
    let (email_is_comparable, workspace_is_comparable) = (
        saved.email.is_some() && candidate.email.is_some(),
        saved.workspace_id.is_some() && candidate.workspace_id.is_some(),
    );
    let email_mismatch = email_is_comparable
        && !saved
            .email
            .as_deref()
            .zip(candidate.email.as_deref())
            .is_some_and(|(s, c)| s.eq_ignore_ascii_case(c));
    let workspace_mismatch =
        workspace_is_comparable && saved.workspace_id != candidate.workspace_id;
    if email_mismatch || workspace_mismatch {
        IdentityMatch::Mismatch
    } else if email_is_comparable && workspace_is_comparable {
        IdentityMatch::Match
    } else {
        IdentityMatch::Unknown
    }
}
