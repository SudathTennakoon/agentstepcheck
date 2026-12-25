use agentstepcheck::{Code, Rule, Status, Trace};
use std::path::Path;

fn fixture(name: &str, case: &str) -> Trace {
    Trace::from_file(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/{name}-{case}.json")),
    )
    .unwrap()
}

fn compare(name: &str, rules: &[Rule<'_>], codes: &[Code]) {
    let good = fixture(name, "pass");
    let bad = fixture(name, "fail");
    for trace in [&good, &bad] {
        assert_eq!(trace.agent(), Some(name));
        assert_eq!(Trace::from_json(&trace.to_json().unwrap()).unwrap(), *trace);
    }
    assert!(good.evaluate(rules).unwrap().passed());
    let report = bad.evaluate(rules).unwrap();
    assert!(!report.passed());
    assert_eq!(report.summary.failed, codes.len());
    assert_eq!(
        report.outcomes.iter().map(|o| o.code).collect::<Vec<_>>(),
        codes
    );
}

#[test]
fn customer_support() {
    compare(
        "customer-support",
        &[
            Rule::Before("get_order", "refund"),
            Rule::NoDuplicateCalls,
            Rule::UniqueBy("refund", "/order_id"),
        ],
        &[Code::WrongOrder, Code::DuplicateCall, Code::DuplicateValue],
    );
}

#[test]
fn email() {
    compare(
        "email",
        &[
            Rule::UniqueBy("send_email", "/draft_id"),
            Rule::CallCount("send_email", 1),
        ],
        &[Code::DuplicateValue, Code::CallCount],
    );
    fixture("email", "fail").assert_no_duplicate_calls();
}

#[test]
fn travel() {
    compare(
        "travel",
        &[Rule::After("book_flight", "search_flights")],
        &[Code::WrongOrder],
    );
    fixture("travel", "pass").assert_argument("book_flight", "/passengers/0/seat", "11A");
}

#[test]
fn coding() {
    compare(
        "coding",
        &[Rule::NoFailedCalls, Rule::NeverCalled("publish")],
        &[Code::CallFailed, Code::ForbiddenCall],
    );
}

#[test]
fn shopping() {
    compare(
        "shopping",
        &[Rule::Argument(
            "checkout",
            "/shipping/speed",
            "standard".into(),
        )],
        &[Code::ArgumentMismatch],
    );
}

#[test]
fn all_assertions_on_real_trace() {
    let trace = fixture("customer-support", "pass");
    assert_eq!(trace.events().len(), 3);
    trace.assert_called("get_order");
    trace.assert_never_called("delete_customer");
    trace.assert_call_count("refund", 1);
    trace.assert_min_calls(2);
    trace.assert_max_calls(2);
    trace.assert_before("get_order", "refund");
    trace.assert_after("refund", "get_order");
    trace.assert_argument("refund", "/amount_cents", 5000);
    trace.assert_success("refund");
    trace.assert_no_failed_calls();
    trace.assert_max_tokens(700);
    trace.assert_max_duration_ms(1500);
    trace.assert_max_cost_micros(20000);
    trace.assert_no_duplicate_calls();
    trace.assert_unique_by("refund", "/order_id");
}

#[test]
fn approvals_neither_count_as_calls_nor_excuse_forbidden_actions() {
    let trace = fixture("customer-support", "pass");
    let mut json = serde_json::to_value(trace).unwrap();
    json["events"][1]["call_id"] = "unrelated".into();
    json["events"][1]["tool"] = "delete_customer".into();
    let trace: Trace = serde_json::from_value(json).unwrap();
    trace.assert_never_called("delete_customer");
    let outcome = trace.check(&Rule::NeverCalled("refund")).unwrap();
    assert_eq!(outcome.status, Status::Failed);
    assert_eq!(outcome.event_id.as_deref(), Some("call_002"));
}
