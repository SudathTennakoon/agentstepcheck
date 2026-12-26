use agentstepcheck::{
    Code, CustomOutcome, CustomRule, Error, Event, Redaction, Rule, RuleSet, Status, Trace,
};
use serde_json::json;
use std::cell::Cell;

struct Region<'a>(&'a str);

impl CustomRule for Region<'_> {
    fn name(&self) -> &'static str {
        "custom.region"
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.0.is_empty() {
            Err("empty region")
        } else {
            Ok(())
        }
    }

    fn evaluate(&self, trace: &Trace) -> CustomOutcome {
        for (index, event) in trace.events().iter().enumerate() {
            if let Event::ToolCall(call) = event {
                return match call.args.pointer("/account/region") {
                    None => CustomOutcome::insufficient("missing region").at(index),
                    Some(value) if value == self.0 => CustomOutcome::passed("correct region"),
                    Some(_) => CustomOutcome::failed("wrong region <account>").at_argument(
                        index,
                        "/account",
                        json!({"region":self.0, "plan":"trial"}),
                    ),
                };
            }
        }
        CustomOutcome::insufficient("no call")
    }
}

fn recording() -> Trace {
    Trace::from_json(r#"{"version":"1.0","agent":"support","events":[
        {"type":"approval","id":"p","call_id":"c","decision":"approved","tool":"send","args":{}},
        {"type":"tool_call","id":"c","tool":"send","args":{"account":{"region":"private-actual","plan":"trial"}},"result":"private-result"}
    ]}"#).unwrap()
}

#[test]
fn mixed_checks_preserve_order_and_reuse_standard_reports() {
    let expected = String::from("private-expected");
    let rule = Region(&expected);
    let checks = RuleSet::new()
        .with_rule(Rule::Called("send"))
        .with_custom(&rule)
        .with_rule(Rule::Success("send"));
    let trace = recording();
    let report = checks.evaluate(&trace).unwrap();
    assert_eq!(report.agent.as_deref(), Some("support"));
    assert_eq!(report.events, 2);
    assert_eq!(report.summary.passed, 1);
    assert_eq!(report.summary.failed, 1);
    assert_eq!(report.summary.insufficient_evidence, 1);
    assert_eq!(report.outcomes[0].code, Code::Passed);
    assert_eq!(report.outcomes[1].rule, "custom.region");
    assert_eq!(report.outcomes[1].status, Status::Failed);
    assert_eq!(report.outcomes[1].code, Code::CustomViolation);
    assert_eq!(report.outcomes[1].event_id.as_deref(), Some("c"));
    assert_eq!(report.outcomes[2].code, Code::MissingOutcome);
    assert_eq!(checks.evaluate(&trace).unwrap(), report);
    assert!(
        report
            .to_junit_xml()
            .contains("wrong region &lt;account&gt;")
    );
    for text in [
        report.to_string(),
        report.to_json().unwrap(),
        report.to_junit_xml(),
        format!("{report:?}"),
    ] {
        assert!(text.contains("custom.region") && text.contains("CustomViolation"));
        assert!(!text.contains("private-"));
    }
}

#[test]
fn masks_cover_custom_and_builtin_evidence_without_mutating_the_trace() {
    let trace = recording();
    let checks = RuleSet::new()
        .with_custom(&Region("private-expected"))
        .with_rule(Rule::Argument(
            "send",
            "/account/region",
            json!("private-expected"),
        ));
    let masked = checks
        .evaluate_with(&trace, Redaction::HideFields(&["/account/region"]))
        .unwrap();
    assert_eq!(masked.outcomes[0].expected["region"], "[REDACTED]");
    assert_eq!(masked.outcomes[0].actual["plan"], "trial");
    assert_eq!(masked.outcomes[1].actual, "[REDACTED]");
    assert!(!masked.to_json().unwrap().contains("private-"));
    let shown = checks
        .evaluate_with(&trace, Redaction::ShowArguments)
        .unwrap();
    assert_eq!(shown.outcomes[0].expected["region"], "private-expected");
    assert_eq!(shown.outcomes[0].actual["region"], "private-actual");
    assert!(!shown.to_json().unwrap().contains("private-result"));
    assert!(matches!(
        checks.evaluate_with(&trace, Redaction::HideFields(&[])),
        Err(Error::InvalidRedaction)
    ));
}

#[test]
fn custom_only_checks_pass_or_require_evidence() {
    let checks = RuleSet::new().with_custom(&Region("private-actual"));
    checks.assert_matches(&recording());
    let trace = Trace::new(vec![]).unwrap();
    let r = checks.evaluate(&trace).unwrap();
    assert!(!r.passed());
    assert_eq!(r.outcomes[0].status, Status::InsufficientEvidence);
    assert_eq!(r.outcomes[0].code, Code::CustomInsufficientEvidence);
    assert!(r.to_junit_xml().contains("<failure "));
    assert!(
        std::panic::catch_unwind(|| RuleSet::new()
            .with_custom(&Region("x"))
            .assert_matches(&trace))
        .is_err()
    );
}

#[test]
fn assertions_report_the_failing_rule_and_hide_values() {
    let error = std::panic::catch_unwind(|| {
        RuleSet::new()
            .with_custom(&Region("private-expected"))
            .assert_matches(&recording())
    })
    .unwrap_err();
    let text = error.downcast_ref::<String>().unwrap();
    assert!(text.contains("custom.region"));
    assert!(!text.contains("private-"));
}

struct Probe<'a> {
    name: &'static str,
    runs: &'a Cell<usize>,
    make: fn() -> CustomOutcome,
}

impl CustomRule for Probe<'_> {
    fn name(&self) -> &'static str {
        self.name
    }
    fn evaluate(&self, _: &Trace) -> CustomOutcome {
        self.runs.set(self.runs.get() + 1);
        (self.make)()
    }
}

#[test]
fn validation_rejects_empty_sets_bad_names_and_invalid_parameters_before_execution() {
    let runs = Cell::new(0);
    let probe = Probe {
        name: "custom.probe",
        runs: &runs,
        make: || CustomOutcome::passed("ok"),
    };
    let trace = recording();
    assert!(matches!(
        RuleSet::new().evaluate(&trace),
        Err(Error::EmptyRules)
    ));
    for name in ["called", "", "custom.", "custom.bad\nname"] {
        let invalid = Probe { name, ..probe };
        assert!(matches!(
            RuleSet::new().with_custom(&invalid).evaluate(&trace),
            Err(Error::InvalidRule { .. })
        ));
    }
    assert!(matches!(
        RuleSet::new()
            .with_custom(&probe)
            .with_custom(&Region(""))
            .evaluate(&trace),
        Err(Error::InvalidRule {
            rule: "custom.region",
            ..
        })
    ));
    assert!(matches!(
        RuleSet::new()
            .with_custom(&probe)
            .with_rule(Rule::Called(""))
            .evaluate(&trace),
        Err(Error::InvalidRule { rule: "called", .. })
    ));
    assert_eq!(runs.get(), 0);
}

#[test]
fn malformed_custom_diagnostics_return_errors_instead_of_partial_reports() {
    let cases: [fn() -> CustomOutcome; 3] = [
        || CustomOutcome::failed("bad index").at(usize::MAX),
        || CustomOutcome::failed("bad pointer").at_argument(0, "/~2", "expected"),
        || CustomOutcome::passed(" "),
    ];
    let runs = Cell::new(0);
    for make in cases {
        let rule = Probe {
            name: "custom.probe",
            runs: &runs,
            make,
        };
        let result = RuleSet::new()
            .with_rule(Rule::MaxCalls(1))
            .with_custom(&rule)
            .evaluate(&recording());
        assert!(matches!(
            result,
            Err(Error::InvalidRule {
                rule: "custom.probe",
                ..
            })
        ));
    }
    assert_eq!(runs.get(), 3);
}
