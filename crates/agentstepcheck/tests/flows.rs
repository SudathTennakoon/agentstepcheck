use agentstepcheck::{
    Code, Comparison, Error, Event, Flow, Redaction, Rule, Status, ToolCall, Trace,
};
use serde_json::{Value, json};

const ID: Flow<'_> = Flow::new("get_order", "/id", "refund", "/order_id");
const LIMIT: Flow<'_> =
    Flow::new("get_order", "/total", "refund", "/amount").by("/id", "/order_id");
const CUSTOMER: Flow<'_> = Flow::new("search", "/matches/0/customer_id", "send", "/to/id");

fn order(id: &str, key: &str, total: Value) -> Event {
    let mut call = ToolCall::new(id, "get_order", json!({"id":key,"total":total}));
    call.success = Some(true);
    call.result = Some(json!({"total":total}));
    Event::ToolCall(call)
}

fn refund(id: &str, key: &str, amount: Value) -> Event {
    Event::ToolCall(ToolCall::new(
        id,
        "refund",
        json!({"order_id":key,"amount":amount}),
    ))
}

fn search(id: &str, customer: Value, success: Option<bool>) -> Event {
    let mut call = ToolCall::new(id, "search", json!({"query":"customer"}));
    call.success = success;
    call.result = Some(json!({"matches":[{"customer_id":customer}]}));
    Event::ToolCall(call)
}

fn send(id: &str, customer: Value) -> Event {
    Event::ToolCall(ToolCall::new(id, "send", json!({"to":{"id":customer}})))
}

fn verify(trace: &Trace, rule: Rule<'_>, status: Status, code: Code, event: &str) {
    let outcome = trace.check(&rule).unwrap();
    assert_eq!(outcome.status, status, "{outcome}");
    assert_eq!(outcome.code, code, "{outcome}");
    assert_eq!(outcome.event_id.as_deref(), Some(event));
    assert_eq!(trace.evaluate(&[rule]).unwrap().outcomes, [outcome]);
}

#[test]
fn interleaved_targets_use_their_own_order() {
    let trace = Trace::new(vec![
        order("a", "A", json!(25)),
        order("b", "B", json!(800)),
        Event::ToolCall(ToolCall::new("noise", "clock", json!({}))),
        refund("first", "B", json!(800)),
        refund("second", "A", json!(26)),
        order("later", "A", json!(1000)),
    ])
    .unwrap();
    trace.assert_argument_from(ID);
    for rule in [
        Rule::CompareResult(LIMIT, Comparison::Le),
        Rule::CompareArgument(LIMIT, Comparison::Le),
    ] {
        verify(
            &trace,
            rule,
            Status::Failed,
            Code::ComparisonFailed,
            "second",
        );
    }
}

#[test]
fn wrong_order_id_and_absent_prior_source_are_distinct() {
    let trace = Trace::new(vec![
        order("a", "A", json!(100)),
        refund("x", "B", json!(1)),
    ])
    .unwrap();
    verify(
        &trace,
        Rule::ArgumentFrom(ID),
        Status::Failed,
        Code::PropagationMismatch,
        "x",
    );
    verify(
        &trace,
        Rule::CompareResult(LIMIT, Comparison::Le),
        Status::Failed,
        Code::NoMatchingSource,
        "x",
    );
    let reversed = Trace::new(vec![
        refund("x", "A", json!(1)),
        order("a", "A", json!(100)),
    ])
    .unwrap();
    verify(
        &reversed,
        Rule::ArgumentFrom(ID),
        Status::Failed,
        Code::NoMatchingSource,
        "x",
    );
}

#[test]
fn an_unrelated_success_or_later_lookup_cannot_authorize_a_result() {
    let trace = Trace::new(vec![
        search("one", json!("C1"), Some(true)),
        search("two", json!("C2"), Some(false)),
        send("good", json!("C1")),
        send("bad", json!("C2")),
        search("late", json!("C2"), Some(true)),
    ])
    .unwrap();
    verify(
        &trace,
        Rule::ResultFrom(CUSTOMER),
        Status::Failed,
        Code::PropagationMismatch,
        "bad",
    );
    let failed = Trace::new(vec![
        search("one", json!("C1"), Some(false)),
        send("mail", json!("C1")),
    ])
    .unwrap();
    verify(
        &failed,
        Rule::ResultFrom(CUSTOMER),
        Status::Failed,
        Code::NoMatchingSource,
        "mail",
    );
}

#[test]
fn unkeyed_propagation_accepts_any_earlier_success_and_checks_all_attempts() {
    let mut events = vec![
        search("a", json!("A"), Some(true)),
        search("b", json!("B"), Some(true)),
        send("1", json!("A")),
        send("2", json!("B")),
    ];
    Trace::new(events.clone())
        .unwrap()
        .assert_result_from(CUSTOMER);
    let mut failed = ToolCall::new("3", "send", json!({"to":{"id":"C"}}));
    failed.success = Some(false);
    events.push(Event::ToolCall(failed));
    verify(
        &Trace::new(events).unwrap(),
        Rule::ResultFrom(CUSTOMER),
        Status::Failed,
        Code::PropagationMismatch,
        "3",
    );
}

#[test]
fn latest_keyed_source_replaces_old_values_and_failed_results_are_ignored() {
    let mut failed = ToolCall::new("failed", "get_order", json!({"id":"A","total":500}));
    failed.success = Some(false);
    failed.result = Some(json!({"total":500}));
    let t = Trace::new(vec![
        order("old", "A", json!(500)),
        order("current", "A", json!(20)),
        Event::ToolCall(failed),
        refund("x", "A", json!(500)),
    ])
    .unwrap();
    verify(
        &t,
        Rule::ResultFrom(LIMIT),
        Status::Failed,
        Code::PropagationMismatch,
        "x",
    );
    verify(
        &t,
        Rule::CompareResult(LIMIT, Comparison::Le),
        Status::Failed,
        Code::ComparisonFailed,
        "x",
    );
    t.assert_argument_from(LIMIT);
    t.assert_compare_argument(LIMIT, Comparison::Eq);
}

#[test]
fn keyed_source_with_missing_value_cannot_reuse_stale_success() {
    let t = Trace::new(vec![
        order("old", "A", json!(100)),
        order("new", "A", Value::Null),
        refund("x", "A", json!(100)),
    ])
    .unwrap();
    verify(
        &t,
        Rule::ResultFrom(LIMIT),
        Status::InsufficientEvidence,
        Code::MissingResult,
        "x",
    );
    verify(
        &t,
        Rule::ArgumentFrom(LIMIT),
        Status::InsufficientEvidence,
        Code::MissingArgument,
        "x",
    );
}

#[test]
fn nulls_missing_outcomes_and_unresolved_pointers_are_inconclusive() {
    for (source, target, expected) in [
        (
            search("a", json!("A"), None),
            send("x", json!("A")),
            Code::MissingOutcome,
        ),
        (
            search("a", Value::Null, Some(true)),
            send("x", json!("A")),
            Code::MissingResult,
        ),
        (
            search("a", json!("A"), Some(true)),
            send("x", Value::Null),
            Code::MissingArgument,
        ),
        (
            search("a", json!("A"), Some(true)),
            Event::ToolCall(ToolCall::new("x", "send", json!({}))),
            Code::MissingArgument,
        ),
    ] {
        verify(
            &Trace::new(vec![source, target]).unwrap(),
            Rule::ResultFrom(CUSTOMER),
            Status::InsufficientEvidence,
            expected,
            "x",
        );
    }
}

#[test]
fn null_or_absent_correlation_keys_cannot_match() {
    for (a, b) in [
        (
            json!({"id":null,"total":5}),
            json!({"order_id":null,"amount":1}),
        ),
        (json!({"total":5}), json!({"order_id":"A","amount":1})),
        (json!({"id":"A","total":5}), json!({"amount":1})),
    ] {
        let t = Trace::new(vec![
            Event::ToolCall(ToolCall::new("a", "get_order", a)),
            Event::ToolCall(ToolCall::new("x", "refund", b)),
        ])
        .unwrap();
        verify(
            &t,
            Rule::CompareArgument(LIMIT, Comparison::Le),
            Status::InsufficientEvidence,
            Code::MissingArgument,
            "x",
        );
    }
}

#[test]
fn later_violation_takes_precedence_over_unknown_target() {
    let trace = Trace::new(vec![
        order("a", "A", json!(1)),
        refund("unknown", "A", Value::Null),
        refund("bad", "A", json!(2)),
    ])
    .unwrap();
    verify(
        &trace,
        Rule::CompareResult(LIMIT, Comparison::Le),
        Status::Failed,
        Code::ComparisonFailed,
        "bad",
    );
}

#[test]
fn every_comparison_uses_target_on_the_left_and_exact_integers() {
    use Comparison::*;
    for (a, b, passing) in [
        (json!(u64::MAX), json!(i64::MIN), [Gt, Ge, Ne]),
        (json!(i64::MIN), json!(u64::MAX), [Lt, Le, Ne]),
        (json!(u64::MAX), json!(u64::MAX), [Eq, Le, Ge]),
        (
            json!(9007199254740993_u64),
            json!(9007199254740992_u64),
            [Gt, Ge, Ne],
        ),
    ] {
        let trace = Trace::new(vec![order("a", "A", b), refund("b", "A", a)]).unwrap();
        for op in [Eq, Ne, Lt, Le, Gt, Ge] {
            for rule in [
                Rule::CompareArgument(LIMIT, op),
                Rule::CompareResult(LIMIT, op),
            ] {
                assert_eq!(
                    trace.check(&rule).unwrap().status == Status::Passed,
                    passing.contains(&op),
                    "{rule}"
                );
            }
        }
    }
}

#[test]
fn strings_fractional_values_and_scripts_are_not_coerced() {
    for value in [
        json!("1"),
        json!(1.5),
        json!("run()"),
        json!(false),
        json!([]),
    ] {
        for (src, dst) in [(value.clone(), json!(1)), (json!(1), value)] {
            let t = Trace::new(vec![order("a", "A", src), refund("x", "A", dst)]).unwrap();
            verify(
                &t,
                Rule::CompareResult(LIMIT, Comparison::Le),
                Status::Failed,
                Code::NonInteger,
                "x",
            );
        }
    }
}

#[test]
fn no_targets_do_not_prove_a_relation() {
    let trace = Trace::new(vec![order("a", "A", json!(100))]).unwrap();
    for rule in [
        Rule::ArgumentFrom(ID),
        Rule::ResultFrom(CUSTOMER),
        Rule::CompareArgument(LIMIT, Comparison::Le),
        Rule::CompareResult(LIMIT, Comparison::Le),
    ] {
        let result = trace.check(&rule).unwrap();
        assert_eq!(
            (result.code, result.status),
            (Code::MissingTool, Status::InsufficientEvidence)
        );
    }
}

#[test]
fn invalid_flow_configuration_is_rejected_before_evaluation() {
    let t = Trace::new(vec![]).unwrap();
    for rule in [
        Rule::CompareResult(ID, Comparison::Le),
        Rule::CompareArgument(ID, Comparison::Ge),
        Rule::ArgumentFrom(Flow::new("source", "/id", "source", "/id")),
        Rule::ResultFrom(Flow::new("source", "/bad~2", "target", "/id")),
        Rule::ArgumentFrom(Flow::new(" ", "", "target", "")),
        Rule::ResultFrom(ID.by("id", "/id")),
        Rule::CompareResult(ID.by("/id", "bad"), Comparison::Gt),
    ] {
        assert!(matches!(t.check(&rule), Err(Error::InvalidRule { .. })));
    }
}

#[test]
fn source_results_remain_private_even_when_arguments_are_visible() {
    let t = Trace::new(vec![
        search("a", json!("secret-source"), Some(true)),
        send("x", json!("secret-target")),
    ])
    .unwrap();
    let rules = [Rule::ResultFrom(CUSTOMER)];
    let report = t.evaluate(&rules).unwrap();
    assert!(!report.to_json().unwrap().contains("secret"));
    assert!(!report.to_string().contains("secret"));
    let detailed = t.evaluate_with(&rules, Redaction::ShowArguments).unwrap();
    assert!(!detailed.to_json().unwrap().contains("secret-source"));
    assert_eq!(detailed.outcomes[0].actual, "secret-target");
}
