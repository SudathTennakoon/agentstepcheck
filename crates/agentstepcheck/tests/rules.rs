use agentstepcheck::{Code, Error, Event, Rule, Status, ToolCall, Trace, Usage};
use serde_json::{Value, json};

fn call(id: usize, tool: &str, args: Value, success: Option<bool>) -> Event {
    let mut call = ToolCall::new(id.to_string(), tool, args);
    call.success = success;
    Event::ToolCall(call)
}

fn check(trace: &Trace, rule: Rule<'_>, status: Status, code: Code) {
    let result = trace.check(&rule).unwrap();
    assert_eq!((result.status, result.code), (status, code), "{result}");
    assert_eq!(result.rule, rule.name());
    assert_eq!(trace.evaluate(&[rule]).unwrap().outcomes, [result]);
}

#[test]
fn empty_trace_has_observable_counts_but_no_outcomes_or_usage() {
    let t = Trace::new(vec![]).unwrap();
    t.assert_min_calls(0);
    t.assert_max_calls(0);
    t.assert_call_count("x", 0);
    t.assert_never_called("x");
    t.assert_no_duplicate_calls();
    t.assert_no_failed_calls();
    check(&t, Rule::Called("x"), Status::Failed, Code::NotCalled);
    check(&t, Rule::MinCalls(1), Status::Failed, Code::CallCount);
    check(&t, Rule::CallCount("x", 1), Status::Failed, Code::CallCount);
    for rule in [
        Rule::Argument("x", "/a", json!(1)),
        Rule::UniqueBy("x", "/a"),
        Rule::Success("x"),
        Rule::Before("x", "y"),
        Rule::After("x", "y"),
    ] {
        check(&t, rule, Status::InsufficientEvidence, Code::MissingTool);
    }
    for rule in [
        Rule::MaxTokens(1),
        Rule::MaxCostMicros(1),
        Rule::MaxDurationMs(1),
    ] {
        check(&t, rule, Status::InsufficientEvidence, Code::MissingUsage);
    }
}

#[test]
fn repeated_tools_unrelated_calls_and_failures_count() {
    let t = Trace::new(vec![
        call(0, "search", json!({}), Some(false)),
        call(1, "log", json!({}), None),
        call(2, "send", json!({}), Some(true)),
        call(3, "search", json!({"q":1}), Some(true)),
    ])
    .unwrap();
    t.assert_called("search");
    t.assert_never_called("Search");
    t.assert_success("send");
    t.assert_call_count("search", 2);
    t.assert_max_calls(4);
    t.assert_min_calls(4);
    t.assert_before("search", "send");
    t.assert_after("send", "search");
    t.assert_no_duplicate_calls();
    for rule in [
        Rule::MaxCalls(3),
        Rule::MinCalls(5),
        Rule::CallCount("search", 1),
    ] {
        check(&t, rule, Status::Failed, Code::CallCount);
    }
    for rule in [
        Rule::Before("send", "search"),
        Rule::After("search", "send"),
    ] {
        check(&t, rule, Status::Failed, Code::WrongOrder);
    }
    for rule in [
        Rule::Before("search", "missing"),
        Rule::After("search", "missing"),
    ] {
        check(&t, rule, Status::InsufficientEvidence, Code::MissingTool);
    }
    check(
        &t,
        Rule::NeverCalled("search"),
        Status::Failed,
        Code::ForbiddenCall,
    );
    check(
        &t,
        Rule::Success("search"),
        Status::Failed,
        Code::CallFailed,
    );
}

#[test]
fn missing_evidence_never_masks_a_later_violation() {
    let mut events = vec![
        call(0, "x", json!({}), None),
        call(1, "x", json!({"k":1}), Some(true)),
    ];
    let partial = Trace::new(events.clone()).unwrap();
    events.push(call(2, "x", json!({"k":1}), Some(false)));
    let complete = Trace::new(events).unwrap();
    for (rule, missing, failure) in [
        (Rule::Success("x"), Code::MissingOutcome, Code::CallFailed),
        (Rule::NoFailedCalls, Code::MissingOutcome, Code::CallFailed),
        (
            Rule::Argument("x", "/k", json!(2)),
            Code::MissingArgument,
            Code::ArgumentMismatch,
        ),
        (
            Rule::UniqueBy("x", "/k"),
            Code::MissingArgument,
            Code::DuplicateValue,
        ),
    ] {
        let unknown = if matches!(rule, Rule::Argument(..)) {
            Rule::Argument("x", "/k", json!(1))
        } else {
            rule.clone()
        };
        check(&partial, unknown, Status::InsufficientEvidence, missing);
        let result = complete.check(&rule).unwrap();
        assert_eq!(result.status, Status::Failed);
        assert_eq!(result.code, failure);
        assert_eq!(
            result.event_id.as_deref(),
            Some(if failure == Code::ArgumentMismatch {
                "1"
            } else {
                "2"
            })
        );
    }
}

#[test]
fn pointers_arrays_nulls_and_exact_json_values() {
    let args = json!({"a/b":{"~k":[null,42,"42"]}});
    let t = Trace::new(vec![call(1, "x", args.clone(), None)]).unwrap();
    t.assert_argument("x", "", args);
    t.assert_argument("x", "/a~1b/~0k/0", Value::Null);
    t.assert_argument("x", "/a~1b/~0k/1", 42);
    t.assert_unique_by("x", "/a~1b/~0k/0");
    check(
        &t,
        Rule::Argument("x", "/a~1b/~0k/2", json!(42)),
        Status::Failed,
        Code::ArgumentMismatch,
    );
    check(
        &t,
        Rule::Argument("x", "/a~1b/~0k/3", Value::Null),
        Status::InsufficientEvidence,
        Code::MissingArgument,
    );
}

#[test]
fn duplicate_detection_tracks_structural_values_across_separate_orders() {
    let t = Trace::new(vec![
        call(
            0,
            "refund",
            json!({"order":{"id":1},"amount":null}),
            Some(false),
        ),
        call(
            1,
            "refund",
            json!({"order":{"id":2},"amount":42}),
            Some(true),
        ),
        call(
            2,
            "refund",
            json!({"amount":null,"order":{"id":1}}),
            Some(true),
        ),
    ])
    .unwrap();
    for rule in [
        Rule::UniqueBy("refund", "/order"),
        Rule::UniqueBy("refund", "/amount"),
        Rule::NoDuplicateCalls,
    ] {
        let result = t.check(&rule).unwrap();
        assert_eq!(result.status, Status::Failed);
        assert_eq!(result.event_id.as_deref(), Some("2"));
    }
}

#[test]
fn budget_boundaries_missing_totals_and_overflow() {
    let usage = Usage {
        input_tokens: Some(u64::MAX),
        output_tokens: Some(1),
        cost_micros: Some(10),
        duration_ms: Some(20),
    };
    let trace = Trace::new(vec![]).unwrap().with_usage(usage);
    trace.assert_max_duration_ms(20);
    trace.assert_max_cost_micros(10);
    for rule in [
        Rule::MaxTokens(u64::MAX),
        Rule::MaxDurationMs(19),
        Rule::MaxCostMicros(9),
    ] {
        check(&trace, rule, Status::Failed, Code::BudgetExceeded);
    }
    assert_eq!(
        trace.check(&Rule::MaxTokens(u64::MAX)).unwrap().actual,
        "18446744073709551616"
    );
    for totals in [
        Usage {
            input_tokens: None,
            ..usage
        },
        Usage {
            output_tokens: None,
            ..usage
        },
    ] {
        check(
            &trace.clone().with_usage(totals),
            Rule::MaxTokens(u64::MAX),
            Status::InsufficientEvidence,
            Code::MissingUsage,
        );
    }
    trace
        .with_usage(Usage {
            output_tokens: Some(0),
            ..usage
        })
        .assert_max_tokens(u64::MAX);
}

#[test]
fn invalid_configurations_return_typed_errors() {
    let trace = Trace::new(vec![]).unwrap();
    assert!(matches!(trace.evaluate(&[]), Err(Error::EmptyRules)));
    for rule in [
        Rule::Called(" "),
        Rule::Before("x", "x"),
        Rule::After("x", ""),
        Rule::UniqueBy("x", "/~2"),
        Rule::Argument("x", "field", Value::Null),
    ] {
        assert!(matches!(trace.check(&rule), Err(Error::InvalidRule { .. })));
        assert!(matches!(
            trace.evaluate(&[Rule::MaxCalls(1), rule]),
            Err(Error::InvalidRule { .. })
        ));
    }
}

#[test]
fn large_trace_detects_last_duplicate() {
    let mut events: Vec<_> = (0..20000)
        .map(|id| call(id, "lookup", json!({"id":id}), Some(true)))
        .collect();
    events.push(call(20000, "lookup", json!({"id":0}), Some(true)));
    let t = Trace::new(events).unwrap();
    t.assert_call_count("lookup", 20001);
    t.assert_no_failed_calls();
    for rule in [Rule::NoDuplicateCalls, Rule::UniqueBy("lookup", "/id")] {
        let result = t.check(&rule).unwrap();
        assert_eq!(result.event_id.as_deref(), Some("20000"));
        assert_eq!(result.status, Status::Failed);
    }
}
