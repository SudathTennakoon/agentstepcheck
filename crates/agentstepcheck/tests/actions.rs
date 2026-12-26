use agentstepcheck::{
    Approval, Code, Decision, Error, Event, Redaction, Rule, Status, ToolCall, Trace,
};
use serde_json::{Value, json};

fn call(id: &str, tool: &str, args: Value) -> Event {
    Event::ToolCall(ToolCall::new(id, tool, args))
}

fn proposal(id: &str, call_id: &str) -> Approval {
    Approval {
        id: id.into(),
        call_id: call_id.into(),
        tool: "refund".into(),
        decision: Decision::Approved,
        args: json!({"order_id":"A","payment":{"amount":100}}),
    }
}

fn action(id: &str) -> Event {
    call(
        id,
        "refund",
        json!({"payment":{"amount":100},"order_id":"A"}),
    )
}

fn denied(events: Vec<Event>, code: Code, id: &str) {
    let trace = Trace::new(events).unwrap();
    let result = trace.check(&Rule::Approved("refund")).unwrap();
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.code, code);
    assert_eq!(result.event_id.as_deref(), Some(id));
}

#[test]
fn matching_approval_survives_intervening_events() {
    Trace::from_json(include_str!("fixtures/customer-support-pass.json"))
        .unwrap()
        .assert_approved("refund");
    Trace::new(vec![
        Event::Approval(proposal("p", "x")),
        call("noise", "clock", json!({})),
        action("x"),
    ])
    .unwrap()
    .assert_approved("refund");
}

#[test]
fn approval_cannot_be_reused_or_granted_retroactively() {
    denied(
        vec![
            Event::Approval(proposal("p", "x")),
            action("x"),
            action("retry"),
        ],
        Code::ApprovalRequired,
        "retry",
    );
    denied(
        vec![action("x"), Event::Approval(proposal("p", "x"))],
        Code::ApprovalRequired,
        "x",
    );
    denied(
        vec![Event::Approval(proposal("p", "another")), action("x")],
        Code::ApprovalRequired,
        "x",
    );
}

#[test]
fn same_id_but_wrong_tool_or_any_argument_change_is_rejected() {
    let mut wrong_tool = proposal("p", "x");
    wrong_tool.tool = "charge".into();
    let mut changed = proposal("p", "x");
    changed.args["payment"]["amount"] = json!(99);
    let mut extra = proposal("p", "x");
    extra.args["admin"] = json!(true);
    let mut partial = proposal("p", "x");
    partial.args = json!({"order_id":"A"});
    for decision in [wrong_tool, changed, extra, partial] {
        denied(
            vec![Event::Approval(decision), action("x")],
            Code::ApprovalMismatch,
            "x",
        );
    }
}

#[test]
fn latest_decision_can_revoke_or_reapprove_only_its_own_id() {
    let mut rejection = proposal("revoke", "x");
    rejection.decision = Decision::Denied;
    let grant = Event::Approval(proposal("grant", "x"));
    let revoke = Event::Approval(rejection);
    denied(
        vec![grant.clone(), revoke.clone(), action("x")],
        Code::ApprovalDenied,
        "x",
    );
    Trace::new(vec![revoke, grant, action("x")])
        .unwrap()
        .assert_approved("refund");
}

#[test]
fn even_failed_attempts_require_approval() {
    let mut failed = ToolCall::new("fail", "refund", json!({}));
    failed.success = Some(false);
    denied(
        vec![Event::ToolCall(failed)],
        Code::ApprovalRequired,
        "fail",
    );
}

#[test]
fn action_specific_rules_need_a_target() {
    let trace = Trace::new(vec![Event::Approval(proposal("p", "x"))]).unwrap();
    for rule in [
        Rule::Approved("refund"),
        Rule::UniqueByFields("refund", &["/order_id"]),
    ] {
        let outcome = trace.check(&rule).unwrap();
        assert_eq!(outcome.status, Status::InsufficientEvidence);
        assert_eq!(outcome.code, Code::MissingTool);
    }
    trace.assert_no_loops(2, 1);
}

#[test]
fn duplicate_actions_use_structured_tuples_and_ignore_unselected_metadata() {
    let fields = ["/account/id", "/request"];
    let mut events = vec![
        call(
            "a",
            "pay",
            json!({"account":{"id":"a|b"},"request":"c","retry":0}),
        ),
        call("b", "pay", json!({"account":{"id":"a"},"request":"b|c"})),
        call("c", "pay", json!({"account":{"id":"a|b"},"request":"d"})),
        call("d", "log", json!({"account":{"id":"a|b"},"request":"c"})),
    ];
    Trace::new(events.clone())
        .unwrap()
        .assert_unique_by_fields("pay", &fields);
    events.push(call(
        "e",
        "pay",
        json!({"account":{"id":"a|b"},"request":"c","retry":1}),
    ));
    let t = Trace::new(events).unwrap();
    t.assert_no_duplicate_calls();
    let rules = [Rule::UniqueByFields("pay", &fields)];
    let report = t.evaluate(&rules).unwrap();
    assert_eq!(report.outcomes[0].code, Code::DuplicateAction);
    assert_eq!(report.outcomes[0].event_id.as_deref(), Some("e"));
    assert!(!report.to_json().unwrap().contains("a|b"));
    let explicit = t.evaluate_with(&rules, Redaction::ShowArguments).unwrap();
    assert_eq!(explicit.outcomes[0].actual, json!(["a|b", "c"]));
}

#[test]
fn missing_tuple_field_is_unknown_but_explicit_null_repeats() {
    let mut events = vec![
        call("missing", "pay", json!({})),
        call("a", "pay", json!({"k":null})),
    ];
    let rule = Rule::UniqueByFields("pay", &["/k"]);
    let unknown = Trace::new(events.clone()).unwrap().check(&rule).unwrap();
    assert_eq!(unknown.status, Status::InsufficientEvidence);
    assert_eq!(unknown.event_id.as_deref(), Some("missing"));
    events.push(call("b", "pay", json!({"k":null})));
    let result = Trace::new(events).unwrap().check(&rule).unwrap();
    assert_eq!(result.code, Code::DuplicateAction);
    assert_eq!(result.event_id.as_deref(), Some("b"));
}

fn loops(repetitions: usize, max_period: usize) -> Rule<'static> {
    Rule::NoLoops {
        repetitions,
        max_period,
    }
}

fn sequence(names: &[&str]) -> Trace {
    Trace::new(
        names
            .iter()
            .enumerate()
            .map(|(i, name)| call(&i.to_string(), name, json!({})))
            .collect(),
    )
    .unwrap()
}

#[test]
fn identical_attempts_count_despite_different_metadata_and_approvals() {
    let mut failed = ToolCall::new("2", "poll", json!({"order":1}));
    failed.success = Some(false);
    let t = Trace::new(vec![
        call("0", "poll", json!({"order":0})),
        call("1", "poll", json!({"order":1})),
        Event::ToolCall(failed),
        Event::Approval(proposal("p", "x")),
        call("3", "poll", json!({"order":1})),
    ])
    .unwrap();
    t.assert_no_loops(4, 1);
    let outcome = t.check(&loops(3, 1)).unwrap();
    assert_eq!(outcome.code, Code::LoopDetected);
    assert_eq!(outcome.actual, json!({"period":1,"repetitions":3}));
    assert_eq!(outcome.event_id.as_deref(), Some("3"));
}

#[test]
fn repeated_sequences_must_be_contiguous_and_complete() {
    let t = sequence(&["init", "a", "b", "a", "b", "a", "b", "done"]);
    t.assert_no_loops(3, 1);
    t.assert_no_loops(4, 2);
    let result = t.check(&loops(3, 2)).unwrap();
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.event_id.as_deref(), Some("6"));
    assert_eq!(result.actual["period"], 2);
    sequence(&["a", "b", "a", "b", "x", "a", "b"]).assert_no_loops(3, usize::MAX);
    sequence(&["a", "b", "a", "b", "a"]).assert_no_loops(3, 2);
    sequence(&["a", "a"]).assert_no_loops(usize::MAX, usize::MAX);
    sequence(&[]).assert_no_loops(2, usize::MAX);
}

#[test]
fn rejected_configurations_never_reach_the_evaluator() {
    let t = sequence(&[]);
    for rule in [
        loops(0, 1),
        loops(1, 1),
        loops(2, 0),
        Rule::Approved(" "),
        Rule::UniqueByFields("x", &[]),
        Rule::UniqueByFields("x", &["foo"]),
        Rule::UniqueByFields("x", &["/id", "/id"]),
        Rule::UniqueByFields("", &["/id"]),
    ] {
        assert!(matches!(t.check(&rule), Err(Error::InvalidRule { .. })));
    }
}

#[test]
fn loop_detector_matches_brute_force_for_all_short_binary_sequences() {
    for size in 0..=9 {
        for mask in 0..(1 << size) {
            let names: Vec<_> = (0..size)
                .map(|i| if mask & (1 << i) == 0 { "a" } else { "b" })
                .collect();
            let trace = sequence(&names);
            for copies in 2..=4 {
                for max_period in 1..=4 {
                    let mut expected = None;
                    for end in 1..=size {
                        for period in 1..=max_period.min(end / copies) {
                            let blocks = &names[end - copies * period..end];
                            if blocks.chunks_exact(period).all(|c| c == &blocks[..period]) {
                                expected = Some(((end - 1).to_string(), period));
                                break;
                            }
                        }
                        if expected.is_some() {
                            break;
                        }
                    }
                    let o = trace.check(&loops(copies, max_period)).unwrap();
                    let actual = o
                        .event_id
                        .map(|id| (id, o.actual["period"].as_u64().unwrap() as usize));
                    assert_eq!(
                        actual, expected,
                        "{names:?}, copies {copies}, bound {max_period}"
                    );
                }
            }
        }
    }
}

#[test]
#[should_panic(expected = "ApprovalRequired")]
fn approval_assertion_panics_with_the_diagnostic_code() {
    Trace::new(vec![action("x")])
        .unwrap()
        .assert_approved("refund");
}
