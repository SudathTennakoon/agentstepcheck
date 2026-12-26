use agentstepcheck::{Code, Error, Event, RegressionPolicy, Status, ToolCall, Trace, Usage};
use serde_json::{Value, json};

const OK: Option<bool> = Some(true);
const FAIL: Option<bool> = Some(false);

fn trace(calls: &[(&str, Option<bool>)]) -> Trace {
    Trace::new(
        calls
            .iter()
            .enumerate()
            .map(|(i, &(tool, success))| {
                let mut call = ToolCall::new(
                    format!("private-id-{i}"),
                    tool,
                    json!({"key":"private-arg"}),
                );
                call.success = success;
                call.duration_ms = Some(999);
                call.result = Some(json!("private-result"));
                Event::ToolCall(call)
            })
            .collect(),
    )
    .unwrap()
}

fn totals(n: u64) -> Usage {
    Usage {
        input_tokens: Some(n),
        output_tokens: Some(n),
        cost_micros: Some(n),
        duration_ms: Some(n),
    }
}

fn limits(n: u64) -> RegressionPolicy {
    RegressionPolicy {
        max_tokens_increase: Some(n.saturating_mul(2)),
        max_cost_micros_increase: Some(n),
        max_duration_ms_increase: Some(n),
        max_calls_increase: Some(n),
        ..Default::default()
    }
}

#[test]
fn increases_are_inclusive_and_decreases_pass() {
    let a = trace(&[("a", OK)]).with_usage(totals(10));
    let b = trace(&[("a", OK), ("a", OK)]).with_usage(totals(11));
    let report = a.compare(&b, &limits(1)).unwrap();
    assert_eq!(report.summary.passed, 6);
    assert_eq!(report.duration_ms.delta, Some(1));
    assert_eq!(report.tokens.delta, Some(2));
    assert_eq!(report.calls.delta, Some(1));
    a.assert_no_regressions(&b, &limits(1));
    let report = a.compare(&b, &limits(0)).unwrap();
    assert_eq!(report.summary.failed, 4);
    assert!(
        report.outcomes[..4]
            .iter()
            .all(|o| o.code == Code::IncreaseExceeded)
    );
    let reverse = b.compare(&a, &limits(0)).unwrap();
    assert!(reverse.passed());
    assert_eq!(reverse.tokens.delta, Some(-2));
    assert_eq!(reverse.calls.delta, Some(-1));
}

#[test]
fn unknown_usage_never_defaults_to_zero_or_sums_call_times() {
    let a = trace(&[("a", OK)]).with_usage(Usage {
        input_tokens: Some(0),
        ..Default::default()
    });
    let b = trace(&[("a", OK)]).with_usage(totals(0));
    for (x, y) in [(&a, &b), (&b, &a), (&a, &a)] {
        let report = x.compare(y, &limits(0)).unwrap();
        assert_eq!(report.summary.insufficient_evidence, 3);
        assert!(
            report.outcomes[..3]
                .iter()
                .all(|o| o.code == Code::MissingUsage && o.actual.is_null())
        );
        assert_eq!(report.tokens.delta, None);
        assert!(!report.passed());
        assert!(x.compare(y, &RegressionPolicy::default()).unwrap().passed());
    }
}

#[test]
fn wide_deltas_remain_exact_in_both_directions() {
    let a = trace(&[]).with_usage(totals(0));
    let b = trace(&[]).with_usage(totals(u64::MAX));
    let p = limits(u64::MAX);
    let r = a.compare(&b, &p).unwrap();
    assert_eq!(r.summary.failed, 1);
    assert_eq!(r.outcomes[0].actual, "36893488147419103230");
    let json: Value = serde_json::from_str(&r.to_json().unwrap()).unwrap();
    assert_eq!(json["tokens"]["delta"], "36893488147419103230");
    assert_eq!(json["cost_micros"]["delta"], u64::MAX);
    let reverse = b.compare(&a, &p).unwrap();
    assert!(reverse.passed());
    assert_eq!(
        serde_json::to_value(reverse).unwrap()["tokens"]["delta"],
        "-36893488147419103230"
    );
}

#[test]
fn default_policy_detects_sorted_tool_changes_and_failure_shifts() {
    let a = trace(&[("old", FAIL), ("x", OK), ("X", FAIL)]);
    let b = trace(&[("z", OK), ("x", FAIL), ("a", OK), ("a", OK)]);
    let r = a.compare(&b, &RegressionPolicy::default()).unwrap();
    assert_eq!(r.new_tools, ["a", "z"]);
    assert_eq!(r.removed_tools, ["X", "old"]);
    assert_eq!(r.new_failures, ["x"]);
    assert_eq!(r.candidate_tools["a"].calls, 2);
    assert_eq!(r.outcomes[0].code, Code::NewTool);
    assert_eq!(r.outcomes[1].code, Code::NewFailure);
    assert_eq!(r.summary.failed, 2);
    assert_eq!(
        r.to_json().unwrap(),
        a.compare(&b, &RegressionPolicy::default())
            .unwrap()
            .to_json()
            .unwrap()
    );
    for text in [
        r.to_string(),
        r.to_json().unwrap(),
        r.to_junit_xml(),
        format!("{r:?}"),
    ] {
        assert!(!text.contains("private-"));
    }
}

#[test]
fn failure_intervals_distinguish_proven_and_possible_increases() {
    use Status::*;
    for (base, next, expected) in [
        (vec![FAIL], vec![FAIL], Passed),
        (vec![FAIL], vec![None], Passed),
        (vec![None], vec![OK], Passed),
        (vec![None], vec![FAIL], InsufficientEvidence),
        (vec![OK], vec![None], InsufficientEvidence),
        (vec![None], vec![FAIL, FAIL], Failed),
        (vec![FAIL], vec![FAIL, FAIL], Failed),
        (vec![FAIL], vec![FAIL, None], InsufficientEvidence),
    ] {
        let recording = |xs: Vec<_>| trace(&xs.into_iter().map(|s| ("a", s)).collect::<Vec<_>>());
        let r = recording(base)
            .compare(&recording(next), &RegressionPolicy::default())
            .unwrap();
        assert_eq!(r.outcomes[1].status, expected);
        if expected == InsufficientEvidence {
            assert_eq!(r.uncertain_failures, ["a"]);
            assert_eq!(r.outcomes[1].code, Code::MissingOutcome);
        }
    }
}

#[test]
fn definite_failures_take_priority_over_uncertain_tools() {
    let r = trace(&[])
        .compare(
            &trace(&[("a", None), ("b", FAIL)]),
            &RegressionPolicy::default(),
        )
        .unwrap();
    assert_eq!(r.new_failures, ["b"]);
    assert_eq!(r.uncertain_failures, ["a"]);
    assert_eq!(r.outcomes[1].code, Code::NewFailure);
}

#[test]
fn disabled_checks_still_report_differences_but_an_empty_policy_is_invalid() {
    let a = trace(&[]);
    let b = trace(&[("x", FAIL)]);
    let mut policy = RegressionPolicy {
        deny_new_tools: false,
        deny_new_failures: false,
        ..Default::default()
    };
    assert!(matches!(a.compare(&b, &policy), Err(Error::EmptyPolicy)));
    policy.max_calls_increase = Some(1);
    let report = a.compare(&b, &policy).unwrap();
    assert!(report.passed());
    assert_eq!(report.new_failures, ["x"]);
    assert_eq!(report.new_tools, ["x"]);
    assert_eq!(report.outcomes.len(), 1);
}

#[test]
fn approvals_do_not_count_as_calls_or_new_tools() {
    let a = trace(&[]);
    let b = Trace::from_json(
        r#"{"version":"1.0","events":[
        {"type":"approval","id":"a","call_id":"b","decision":"denied","tool":"x","args":{}}
    ]}"#,
    )
    .unwrap();
    let r = a.compare(&b, &RegressionPolicy::default()).unwrap();
    assert!(r.passed());
    assert!(r.new_tools.is_empty());
    assert_eq!(r.calls.delta, Some(0));
}

#[test]
#[should_panic(expected = "NewTool")]
fn regression_assertion_panics_on_violations() {
    trace(&[]).assert_no_regressions(&trace(&[("added", OK)]), &RegressionPolicy::default());
}

#[test]
#[should_panic(expected = "MissingUsage")]
fn regression_assertion_panics_on_missing_evidence() {
    trace(&[]).assert_no_regressions(&trace(&[]), &limits(0));
}
