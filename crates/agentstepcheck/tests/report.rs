use agentstepcheck::{Code, Redaction, Rule, Status, Trace};
use serde_json::{Value, json};

fn trace() -> Trace {
    Trace::from_json(r#"{
        "version":"1.0","agent":"mailer","events":[
            {"type":"tool_call","id":"a","tool":"send","args":{"key":"actual-secret"},"result":"private-result","success":true},
            {"type":"tool_call","id":"b","tool":"send","args":{"key":"actual-secret"}}
        ]
    }"#).unwrap()
}

#[test]
fn report_is_deterministic_ordered_and_machine_readable() {
    let trace = trace();
    let rules = [
        Rule::Called("send"),
        Rule::MaxCalls(1),
        Rule::Success("send"),
    ];
    let report = trace.evaluate(&rules).unwrap();
    assert!(!report.passed());
    assert_eq!(report.events, 2);
    assert_eq!(report.outcomes[0].status, Status::Passed);
    assert_eq!(report.outcomes[1].code, Code::CallCount);
    assert_eq!(report.outcomes[1].actual, 2);
    assert_eq!(report.outcomes[1].expected, 1);
    assert_eq!(report.outcomes[2].event_id.as_deref(), Some("b"));
    let encoded = report.to_json().unwrap();
    assert_eq!(encoded, trace.evaluate(&rules).unwrap().to_json().unwrap());
    let json: Value = serde_json::from_str(&encoded).unwrap();
    assert_eq!(
        json["summary"],
        json!({"passed":1,"failed":1,"insufficient_evidence":1})
    );
    assert_eq!(json["agent"], "mailer");
    assert_eq!(json["outcomes"][1]["code"], "CallCount");
    assert_eq!(json["outcomes"][2]["status"], "insufficient_evidence");
    let text = report.to_string();
    for label in [
        "AgentStepCheck",
        "PASS called",
        "FAIL max_calls",
        "INSUFFICIENT success",
        "event \"b\"",
    ] {
        assert!(text.contains(label), "{text}");
    }
}

#[test]
fn insufficient_alone_blocks_a_passing_report() {
    let report = trace().evaluate(&[Rule::MaxCostMicros(0)]).unwrap();
    assert!(!report.passed());
    assert_eq!(report.summary.failed, 0);
    assert_eq!(report.summary.insufficient_evidence, 1);
}

#[test]
fn arguments_and_results_are_private_by_default() {
    let trace = trace();
    let rules = [
        Rule::Argument("send", "/key", json!("wanted-secret")),
        Rule::NoDuplicateCalls,
        Rule::UniqueBy("send", "/key"),
    ];
    let report = trace.evaluate(&rules).unwrap();
    assert_eq!(report.summary.failed, 3);
    for output in [
        report.to_string(),
        report.to_json().unwrap(),
        format!("{report:?}"),
    ] {
        assert!(output.contains("[REDACTED]"));
        for secret in ["actual-secret", "wanted-secret", "private-result"] {
            assert!(!output.contains(secret));
        }
    }
    let detailed = trace
        .evaluate_with(&rules, Redaction::ShowArguments)
        .unwrap();
    assert_eq!(detailed.outcomes[0].expected, "wanted-secret");
    assert_eq!(detailed.outcomes[0].actual, "actual-secret");
    assert_eq!(detailed.outcomes[1].actual["key"], "actual-secret");
    assert_eq!(detailed.outcomes[2].actual, "actual-secret");
    assert!(!detailed.to_json().unwrap().contains("private-result"));
}

#[test]
fn assertion_panics_identify_rule_and_event_without_values() {
    let payload =
        std::panic::catch_unwind(|| trace().assert_argument("send", "/key", "wanted-secret"))
            .unwrap_err();
    let text = payload.downcast_ref::<String>().unwrap();
    assert!(text.contains("ArgumentMismatch"));
    assert!(text.contains("event \"a\""));
    assert!(!text.contains("secret"));
}

#[test]
#[should_panic(expected = "INSUFFICIENT max_tokens")]
fn assertions_reject_missing_evidence() {
    trace().assert_max_tokens(100);
}

#[test]
#[should_panic(expected = "invalid before rule")]
fn assertions_reject_bad_config() {
    trace().assert_before("send", "send");
}
