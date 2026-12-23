#![allow(clippy::unwrap_used, clippy::expect_used)]
use agents_manager_core::config::detect_secrets;

/// The same cases drive the TypeScript detector.
#[test]
fn shared_fixtures() {
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("fixtures/secret-detection.json")).unwrap();
    let mut failures = Vec::new();
    for case in cases {
        let content = case["content"].as_str().unwrap();
        let found: Vec<&str> = detect_secrets(content)
            .iter()
            .map(|span| &content[span.start_byte as usize..span.end_byte as usize])
            .collect();
        let expected: Vec<&str> = case["secrets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        if found != expected {
            failures.push(format!(
                "{}: expected {expected:?}, found {found:?}",
                case["name"]
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
