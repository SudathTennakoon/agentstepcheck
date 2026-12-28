use agentstepcheck::{catalog, policy};
use serde_json::json;
use std::collections::BTreeSet;

#[test]
fn each_example_is_a_real_rule() {
    let mut names = BTreeSet::new();
    for info in catalog::rules().unwrap() {
        assert!(names.insert(info.name.clone()));
        let doc = json!({"version":"1.0","rules":[info.example]});
        let specs = policy::validate_rules(&doc).unwrap();
        assert_eq!(specs[0].rule().name(), info.name);
        assert!(info.diagnostic_codes.iter().any(|c| c == "Passed"));
    }
    assert_eq!(names.len(), 22);
}

#[test]
fn schemas_are_bundled_and_no_paths_are_opened() {
    for name in [
        "trace",
        "rules",
        "regression",
        "comparison",
        "report",
        "batch-report",
    ] {
        let doc: serde_json::Value = serde_json::from_str(catalog::schema(name).unwrap()).unwrap();
        assert_eq!(doc["type"], "object");
    }
    assert_eq!(catalog::schema("../Cargo.toml"), None);
}
