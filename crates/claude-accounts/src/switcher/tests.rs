#![allow(clippy::expect_used)]

use super::*;

#[test]
fn rollback_failed_error_is_distinct() {
    assert_eq!(
        SwitcherError::RollbackFailed.to_string(),
        "could not roll back the previous sign-in state"
    );
    let wire = serde_json::to_string(&SwitcherError::RollbackFailed).expect("serialize");
    assert_eq!(wire, "\"rollbackFailed\"");
}
