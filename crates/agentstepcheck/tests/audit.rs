use agentstepcheck::{Code, Comparison, Flow, Rule, Trace};

#[test]
fn approval_cannot_override_a_per_order_limit() {
    let limit = Flow::new("get_order", "/amount_cents", "refund", "/amount_cents")
        .by("/order_id", "/order_id");
    let rules = [
        Rule::Approved("refund"),
        Rule::CompareResult(limit, Comparison::Le),
    ];
    let valid = Trace::from_json(include_str!("fixtures/refunds-pass.json")).unwrap();
    valid.assert_compare_result(limit, Comparison::Le);
    assert!(valid.evaluate(&rules).unwrap().passed());

    let invalid = Trace::from_json(include_str!("fixtures/refunds-fail.json")).unwrap();
    let report = invalid.evaluate(&rules).unwrap();
    assert_eq!(report.summary.passed, 1);
    assert_eq!(report.summary.failed, 1);
    assert_eq!(report.outcomes[0].code, Code::Passed);
    assert_eq!(report.outcomes[1].code, Code::ComparisonFailed);
    assert_eq!(report.outcomes[1].event_id.as_deref(), Some("pay_a"));
    let encoded = report.to_json().unwrap();
    for secret in ["ORD-A", "ORD-B", "1500", "1600", "7500"] {
        assert!(!encoded.contains(secret));
    }
}

#[test]
fn related_sources_do_not_depend_on_the_order_of_targets() {
    use agentstepcheck::{Event, ToolCall};
    use serde_json::json;
    let mut events = Vec::new();
    for i in 0..10000 {
        let mut call = ToolCall::new(format!("get-{i}"), "get", json!({"id":i}));
        call.success = Some(true);
        call.result = Some(json!({"amount":i}));
        events.push(Event::ToolCall(call));
    }
    for i in (0..10000).rev() {
        let call = ToolCall::new(format!("pay-{i}"), "pay", json!({"id":i,"amount":i}));
        events.push(Event::ToolCall(call));
    }
    let trace = Trace::new(events).unwrap();
    let flow = Flow::new("get", "/amount", "pay", "/amount").by("/id", "/id");
    trace.assert_result_from(flow);
    trace.assert_compare_result(flow, Comparison::Eq);
    trace.assert_unique_by_fields("pay", &["/id", "/amount"]);
    trace.assert_no_loops(2, usize::MAX);
}
