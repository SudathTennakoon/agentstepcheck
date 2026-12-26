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

#[test]
fn selective_redaction_handles_containers_tuples_and_pointer_boundaries() {
    let t = Trace::from_json(r#"{"version":"1.0","events":[
        {"type":"tool_call","id":"a","tool":"send","args":{"items":[{"x/y~":"actual-secret","ok":"public"}],"key":"secret","keys":"visible"}},
        {"type":"tool_call","id":"b","tool":"send","args":{"items":[{"x/y~":"actual-secret","ok":"public"}],"key":"secret","keys":"visible"}}
    ]}"#).unwrap();
    let rules = [
        Rule::Argument(
            "send",
            "/items",
            json!([{"x/y~":"expected-secret","ok":"other"}]),
        ),
        Rule::Argument("send", "/items/0/x~1y~0", json!("expected-secret")),
        Rule::UniqueByFields("send", &["/key", "/keys", "/items/0"]),
        Rule::UniqueBy("send", "/key"),
        Rule::NoDuplicateCalls,
    ];
    let r = t
        .evaluate_with(&rules, Redaction::HideFields(&["/items/0/x~1y~0", "/key"]))
        .unwrap();
    assert_eq!(r.summary.failed, 5);
    for text in [
        r.to_string(),
        r.to_json().unwrap(),
        r.to_junit_xml(),
        format!("{r:?}"),
    ] {
        assert!(!text.contains("secret"), "{text}");
        assert!(text.contains("public") && text.contains("visible"));
    }
    assert_eq!(r.outcomes[0].expected[0]["x/y~"], "[REDACTED]");
    assert_eq!(r.outcomes[2].actual[0], "[REDACTED]");
    assert_eq!(r.outcomes[4].actual["keys"], "visible");
    assert!(t.to_json().unwrap().contains("actual-secret"));
    for pointer in ["", "/items", "/items/0"] {
        let r = t
            .evaluate_with(&rules[1..2], Redaction::HideFields(&[pointer]))
            .unwrap();
        assert_eq!(r.outcomes[0].actual, "[REDACTED]");
        assert_eq!(r.outcomes[0].expected, "[REDACTED]");
    }
}

#[test]
fn selective_redaction_uses_the_correct_end_of_a_flow() {
    use agentstepcheck::Flow;
    let t = Trace::from_json(r#"{"version":"1.0","events":[
        {"type":"tool_call","id":"a","tool":"find","args":{"src":"private-source"},"result":{"src":"private-result"},"success":true},
        {"type":"tool_call","id":"b","tool":"send","args":{"dst":"private-target"}}
    ]}"#).unwrap();
    let flow = Flow::new("find", "/src", "send", "/dst");
    let rules = [Rule::ArgumentFrom(flow), Rule::ResultFrom(flow)];
    let r = t
        .evaluate_with(&rules, Redaction::HideFields(&["/src"]))
        .unwrap();
    assert_eq!(r.outcomes[0].expected, "[REDACTED]");
    assert_eq!(r.outcomes[0].actual, "private-target");
    let r = t
        .evaluate_with(&rules, Redaction::HideFields(&["/dst"]))
        .unwrap();
    assert_eq!(r.outcomes[0].expected, "private-source");
    assert_eq!(r.outcomes[1].expected, "[REDACTED]");
    assert!(!r.to_json().unwrap().contains("private-target"));
    assert!(!r.to_junit_xml().contains("private-result"));
}

#[test]
fn invalid_masks_fail_even_if_no_argument_would_be_reported() {
    for paths in [&[][..], &["/bad~2"], &["/key", "relative"]] {
        assert!(matches!(
            trace().evaluate_with(&[Rule::Called("send")], Redaction::HideFields(paths)),
            Err(agentstepcheck::Error::InvalidRedaction)
        ));
    }
}

#[test]
fn junit_counts_failures_and_escapes_all_untrusted_content() {
    use agentstepcheck::JUnitSuite;
    let r = trace()
        .evaluate(&[
            Rule::Called("send"),
            Rule::Called("<&'\""),
            Rule::MaxTokens(1),
        ])
        .unwrap();
    let xml = JUnitSuite::to_xml(&[
        JUnitSuite::new("a&b\t\n", &r.outcomes),
        JUnitSuite::error("bad\u{1}", "err<\u{ffff}"),
    ]);
    assert!(xml.contains(r#"<testsuites tests="4" failures="2" errors="1">"#));
    assert_eq!(xml.matches("<testcase ").count(), 4);
    assert_eq!(xml.matches("<failure ").count(), 2);
    assert!(xml.contains("&lt;&amp;&apos;") && xml.contains("&quot;"));
    assert!(xml.contains("a&amp;b&#9;&#10;"));
    assert!(xml.contains("bad�") && xml.contains("err&lt;�"));
    assert!(xml.contains("MissingUsage"));
    assert!(!xml.contains("secret"));
}
