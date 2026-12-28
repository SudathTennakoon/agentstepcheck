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

macro_rules! contracts {
    ($($name:ident),* $(,)?)=>{$(
        mod $name {
            #[test]
            fn positive(){super::check(stringify!($name),true);}
            #[test]
            fn negative_and_missing(){super::check(stringify!($name),false);}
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
