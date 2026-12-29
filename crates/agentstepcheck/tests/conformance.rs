use agentstepcheck::{Limits, Trace, policy};
use serde_json::Value;

fn check(name: &str, pass: bool) {
    let data: Value = serde_json::from_str(include_str!("fixtures/conformance.json")).unwrap();
    let group = &data[name];
    let specs = policy::validate_rules(&group["policy"]).unwrap();
    let mut matched = false;
    for case in group["cases"].as_array().unwrap() {
        if (case["status"] == "passed") != pass {
            continue;
        }
        let trace = Trace::from_json_with(
            &case["trace"].to_string(),
            Limits {
                strict: true,
                ..Default::default()
            },
        )
        .unwrap();
        let outcome = trace.check(&specs[0].rule()).unwrap();
        assert_eq!(outcome.rule, name);
        assert_eq!(serde_json::to_value(outcome.code).unwrap(), case["code"]);
        assert_eq!(
            serde_json::to_value(outcome.status).unwrap(),
            case["status"]
        );
        matched = true;
    }
    assert!(matched);
}

fn round_trip(name: &str) {
    let data: Value = serde_json::from_str(include_str!("fixtures/conformance.json")).unwrap();
    let group = &data[name];
    let specs = policy::validate_rules(&group["policy"]).unwrap();
    for case in group["cases"].as_array().unwrap() {
        let original = Trace::from_json(&case["trace"].to_string()).unwrap();
        let encoded = original.to_json().unwrap();
        let decoded: Trace = serde_json::from_str(&encoded).unwrap();
        assert_eq!(original, decoded);
        let check =
            |trace: &Trace| serde_json::to_value(trace.check(&specs[0].rule()).unwrap()).unwrap();
        let outcome = check(&original);
        assert_eq!(outcome["code"], case["code"]);
        assert_eq!(outcome, check(&decoded));
    }
}

fn visibility(name: &str) {
    use agentstepcheck::Redaction;
    let data: Value = serde_json::from_str(include_str!("fixtures/conformance.json")).unwrap();
    let group = &data[name];
    let specs = policy::validate_rules(&group["policy"]).unwrap();
    for case in group["cases"].as_array().unwrap() {
        let trace: Trace = serde_json::from_value(case["trace"].clone()).unwrap();
        let rules = [specs[0].rule()];
        let baseline = trace.evaluate(&rules).unwrap();
        for policy in [
            Redaction::ShowArguments,
            Redaction::HideFields(&["/id", "/token"]),
        ] {
            let other = trace.evaluate_with(&rules, policy).unwrap();
            let a = &baseline.outcomes[0];
            let b = &other.outcomes[0];
            assert_eq!(
                (a.status, a.code, &a.event_id),
                (b.status, b.code, &b.event_id)
            );
        }
        assert_eq!(
            baseline.to_json().unwrap(),
            trace.evaluate(&rules).unwrap().to_json().unwrap()
        );
    }
}

macro_rules! contracts {
    ($($name:ident),* $(,)?)=>{$(
        mod $name {
            #[test]
            fn positive(){super::check(stringify!($name),true);}
            #[test]
            fn negative_and_missing(){super::check(stringify!($name),false);}
            #[test]
            fn default_round_trip(){super::round_trip(stringify!($name));}
            #[test]
            fn visibility_preserves_decisions(){super::visibility(stringify!($name));}
        }
    )*};
}
contracts!(
    called,
    never_called,
    call_count,
    max_calls,
    min_calls,
    before,
    after,
    argument,
    success,
    no_failed_calls,
    max_tokens,
    max_cost_micros,
    max_duration_ms,
    no_duplicate_calls,
    unique_by,
    argument_from,
    result_from,
    compare_argument,
    compare_result,
    approved,
    unique_by_fields,
    no_loops
);
