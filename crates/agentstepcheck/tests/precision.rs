use agentstepcheck::{Code, Error, Event, Limits, Rule, ToolCall, Trace};
use serde_json::json;

fn approval(expected: &str, actual: &str) -> String {
    format!(
        r#"{{"version":"1.0","events":[
        {{"type":"approval","id":"a","call_id":"b","decision":"approved",
          "tool":"lookup","args":{{"ids":[{expected}]}}}},
        {{"type":"tool_call","id":"b","tool":"lookup","args":{{"ids":[{actual}]}}}}
    ]}}"#
    )
}

#[test]
fn supported_ids_remain_exact() {
    for (x, y) in [
        ("9007199254740992", "9007199254740993"),
        ("18446744073709551614", "18446744073709551615"),
        ("-9223372036854775808", "-9223372036854775807"),
        (r#""18446744073709551616""#, r#""18446744073709551617""#),
    ] {
        let json = approval(x, y);
        for trace in [
            Trace::from_json(&json).unwrap(),
            Trace::from_json_with(
                &json,
                Limits {
                    strict: true,
                    ..Default::default()
                },
            )
            .unwrap(),
            serde_json::from_str::<Trace>(&json).unwrap(),
        ] {
            assert_eq!(
                trace.check(&Rule::Approved("lookup")).unwrap().code,
                Code::ApprovalMismatch,
                "{x}"
            );
            let encoded = trace.to_json().unwrap();
            assert!(encoded.contains(x) && encoded.contains(y));
            assert_eq!(trace, Trace::from_json(&encoded).unwrap());
        }
    }
}

#[test]
fn reject_ambiguous_evidence_before_a_rule_can_use_it() {
    let strict = Limits {
        strict: true,
        ..Default::default()
    };
    for (x, y) in [
        ("18446744073709551616", "18446744073709551617"),
        ("9007199254740992.0", "9007199254740993.0"),
        ("-9007199254740992e0", "-9007199254740993e0"),
        ("-9223372036854775809", "-9223372036854775810"),
        (
            "10000000000000000000000000000000000000000",
            "10000000000000000000000000000000000000001",
        ),
    ] {
        for doc in [approval(x, y), approval(x, "0"), approval("0", y)] {
            for result in [Trace::from_json(&doc), Trace::from_json_with(&doc, strict)] {
                let err = result.unwrap_err();
                assert!(matches!(err, Error::IntegerOutOfRange));
                assert!(!err.diagnostic().contains(x));
                assert!(!err.diagnostic().contains(y));
            }
            assert!(serde_json::from_str::<Trace>(&doc).is_err());
        }
    }
}

#[test]
fn decoded_values_are_checked_in_results_and_rule_expectations() {
    let value =
        serde_json::from_str::<serde_json::Value>(r#"{"nested":[18446744073709551617]}"#).unwrap();
    let mut call = ToolCall::new("one", "read", json!({}));
    call.result = Some(value.clone());
    assert!(matches!(
        Trace::new(vec![Event::ToolCall(call)]),
        Err(Error::IntegerOutOfRange)
    ));
    let trace = Trace::new(vec![]).unwrap();
    assert!(matches!(
        trace.check(&Rule::Argument("read", "", value)),
        Err(Error::IntegerOutOfRange)
    ));
}

#[test]
fn generic_deserialization_cannot_distinguish_large_floats_from_overflow() {
    // Both arrive at Trace::new as the same Value. A check that only looks for
    // digit sequences in the original JSON would miss the decoded Rust path.
    let integer = serde_json::from_str::<serde_json::Value>("100000000000000000001").unwrap();
    assert_eq!(integer, json!(1e20));
    for token in ["1e20", "-1e20", "18446744073709551616.0"] {
        let input = approval(token, token);
        assert!(matches!(
            Trace::from_json(&input),
            Err(Error::IntegerOutOfRange)
        ));
    }
}

#[cfg(feature = "yaml")]
#[test]
fn oversized_policy_literals_cannot_supply_a_rounded_expectation() {
    use agentstepcheck::policy;
    for number in [
        "18446744073709551616",
        "-9223372036854775809",
        "340282366920938463463374607431768211456",
    ] {
        let text = format!(
            "version: '1.0'\nrules:\n  - argument: {{tool: read, field: /id, expected: {number}}}"
        );
        if let Ok(doc) = policy::parse_yaml(&text) {
            assert!(policy::validate_rules(&doc).is_err(), "{number}");
        }
    }
}

#[test]
fn retain_existing_decimal_and_object_semantics() {
    for (x, y, expected) in [
        ("1.0", "1.00", Code::Passed),
        ("1e0", "1.0", Code::Passed),
        ("0.0", "-0.0", Code::Passed),
        ("-0", "0.0", Code::Passed),
        ("1", "1.0", Code::ApprovalMismatch),
        ("1e15", "1000000000000000.0", Code::Passed),
        ("18446744073709551615", "18446744073709551615", Code::Passed),
        ("-9223372036854775808", "-9223372036854775808", Code::Passed),
    ] {
        let trace = Trace::from_json(&approval(x, y)).unwrap();
        assert_eq!(
            trace.check(&Rule::Approved("lookup")).unwrap().code,
            expected,
            "{x}"
        );
    }
}

#[test]
fn object_is_not_a_number() {
    let json = approval(r#"{"$serde_json::private::Number":"42"}"#, "42");
    let trace = Trace::from_json(&json).unwrap();
    assert_eq!(
        trace.check(&Rule::Approved("lookup")).unwrap().code,
        Code::ApprovalMismatch
    );
}

#[test]
fn nested_values_across_stack_boundaries_are_checked() {
    for depth in [31, 32, 33, 63, 64, 65] {
        let wrap = |token: &str| format!("{}{}{}", "[".repeat(depth), token, "]".repeat(depth));
        let trace = Trace::from_json(&approval(&wrap("3"), &wrap("3"))).unwrap();
        assert_eq!(
            trace.check(&Rule::Approved("lookup")).unwrap().code,
            Code::Passed
        );
        assert!(matches!(
            Trace::from_json(&approval("0", &wrap("1e20"))),
            Err(Error::IntegerOutOfRange)
        ));
    }
}

#[test]
fn below_float_limit_keeps_ordinary_measurements() {
    for token in [
        "9007199254740991.0",
        "-9007199254740991.0",
        "2.5e-5",
        "1.25e12",
    ] {
        let trace = Trace::from_json(&approval(token, token)).unwrap();
        assert_eq!(
            trace.check(&Rule::Approved("lookup")).unwrap().code,
            Code::Passed
        );
    }
}

#[test]
fn zero_and_matching_numeric_strings_remain_distinct() {
    for (a, b) in [
        ("0", r#""0""#),
        ("9007199254740993", r#""9007199254740993""#),
    ] {
        let trace = Trace::from_json(&approval(a, b)).unwrap();
        assert_eq!(
            trace.check(&Rule::Approved("lookup")).unwrap().code,
            Code::ApprovalMismatch
        );
    }
}

#[test]
fn equivalent_large_strings_are_valid_approvals() {
    let id = r#""999999999999999999999999999999999999999""#;
    let trace = Trace::from_json(&approval(id, id)).unwrap();
    assert_eq!(
        trace.check(&Rule::Approved("lookup")).unwrap().code,
        Code::Passed
    );
}

#[test]
fn adjacent_ids_never_alias_in_structural_rules() {
    for boundary in [
        i64::MIN as i128 + 32,
        -(1i128 << 53),
        1 << 53,
        1 << 63,
        u64::MAX as i128 - 32,
    ] {
        for n in boundary - 31..boundary + 31 {
            let first = ToolCall::new("one", "read", json!({"n":n}));
            let second = ToolCall::new("two", "read", json!({"n":n+1}));
            let trace = Trace::new(vec![Event::ToolCall(first), Event::ToolCall(second)]).unwrap();
            let rules = [
                Rule::NoDuplicateCalls,
                Rule::UniqueBy("read", "/n"),
                Rule::UniqueByFields("read", &["/n"]),
                Rule::NoLoops {
                    repetitions: 2,
                    max_period: 1,
                },
            ];
            assert!(trace.evaluate(&rules).unwrap().passed());
        }
    }
}

#[test]
fn keyed_flows_do_not_mix_neighbouring_integer_ids() {
    use agentstepcheck::Flow;
    let flow = Flow::new("lookup", "/n", "pay", "/n").by("/id", "/id");
    let first = ToolCall::new("one", "lookup", json!({"id":u64::MAX-1,"n":1}));
    let second = ToolCall::new("two", "pay", json!({"id":u64::MAX,"n":1}));
    let trace = Trace::new(vec![Event::ToolCall(first), Event::ToolCall(second)]).unwrap();
    assert_eq!(
        trace.check(&Rule::ArgumentFrom(flow)).unwrap().code,
        Code::NoMatchingSource
    );
}

#[cfg(feature = "yaml")]
#[test]
fn exact_integer_policy_endpoints() {
    use agentstepcheck::policy;
    for n in [
        "18446744073709551615",
        "-9223372036854775808",
        "9007199254740993",
    ] {
        let doc = policy::parse_yaml(&format!(
            "version: '1.0'\nrules:\n - argument: {{tool: lookup, field: /ids/0, expected: {n}}}"
        ))
        .unwrap();
        let specs = policy::validate_rules(&doc).unwrap();
        let t = Trace::from_json(&approval(n, n)).unwrap();
        assert_eq!(t.check(&specs[0].rule()).unwrap().code, Code::Passed);
    }
}

#[test]
fn large_measurements_are_finite_but_ambiguous() {
    for x in [9_007_199_254_740_992.0, -9_007_199_254_740_992.0, f64::MAX] {
        assert!(matches!(
            Trace::new(vec![Event::ToolCall(ToolCall::new(
                "e",
                "read",
                json!({"value":x})
            ))]),
            Err(Error::IntegerOutOfRange)
        ));
    }
}

#[test]
fn decimals_match_native_binary64_and_round_trip() {
    for (a, b, expected) in [
        (
            "9007199254740991.0",
            "9007199254740990.0",
            Code::ApprovalMismatch,
        ),
        (
            "-9007199254740991.0",
            "-9007199254740990.0",
            Code::ApprovalMismatch,
        ),
        (
            "0.12345678901234567",
            "0.12345678901234568",
            Code::ApprovalMismatch,
        ),
        (
            "-1.2345678901234567e-1",
            "-1.2345678901234568e-1",
            Code::ApprovalMismatch,
        ),
        ("5e-324", "1e-323", Code::ApprovalMismatch),
        ("0.1", "0.10000000000000001", Code::Passed),
        ("1.2345678901234567e-1", "0.12345678901234567", Code::Passed),
        ("-0.0", "0e0", Code::Passed),
    ] {
        let input = approval(a, b);
        // Use the standard library parser independently of serde_json.
        let x = a.parse::<f64>().unwrap();
        let y = b.parse::<f64>().unwrap();
        assert_eq!(x == y, expected == Code::Passed);
        let native = Trace::new(vec![Event::ToolCall(ToolCall::new(
            "b",
            "lookup",
            json!({"ids":[y]}),
        ))])
        .unwrap();
        for trace in [
            Trace::from_json(&input).unwrap(),
            Trace::from_json_with(
                &input,
                Limits {
                    strict: true,
                    ..Default::default()
                },
            )
            .unwrap(),
            serde_json::from_str::<Trace>(&input).unwrap(),
        ] {
            assert_eq!(
                trace.check(&Rule::Approved("lookup")).unwrap().code,
                expected,
                "{a} vs {b}"
            );
            assert_eq!(trace.calls().next(), native.calls().next());
            assert_eq!(trace, Trace::from_json(&trace.to_json().unwrap()).unwrap());
        }
    }
}

#[test]
fn decimal_distinctions_survive_hashing_propagation_and_correlation() {
    use agentstepcheck::{Comparison, Flow};
    let trace = Trace::from_json(
        r#"{"version":"1.0","events":[
        {"type":"tool_call","id":"a","tool":"read","args":{"n":0.12345678901234567,"i":1},
         "success":true,"result":{"n":0.12345678901234567,"i":1}},
        {"type":"tool_call","id":"b","tool":"pay","args":{"n":0.12345678901234568,"i":1}},
        {"type":"tool_call","id":"c","tool":"pay","args":{"n":0.12345678901234567,"i":1}}
    ]}"#,
    )
    .unwrap();
    let flow = Flow::new("read", "/n", "pay", "/n");
    let keyed = Flow::new("read", "/i", "pay", "/i").by("/n", "/n");
    let report = trace
        .evaluate(&[
            Rule::NoDuplicateCalls,
            Rule::UniqueBy("pay", "/n"),
            Rule::UniqueByFields("pay", &["/n", "/i"]),
            Rule::NoLoops {
                repetitions: 2,
                max_period: 1,
            },
            Rule::ArgumentFrom(flow),
            Rule::ResultFrom(flow),
            Rule::ArgumentFrom(keyed),
            Rule::ResultFrom(keyed),
            Rule::CompareArgument(keyed, Comparison::Eq),
            Rule::CompareResult(keyed, Comparison::Eq),
            Rule::Argument("pay", "/n", json!(0.12345678901234567)),
        ])
        .unwrap();
    assert_eq!(
        report.outcomes.iter().map(|o| o.code).collect::<Vec<_>>(),
        [
            Code::Passed,
            Code::Passed,
            Code::Passed,
            Code::Passed,
            Code::PropagationMismatch,
            Code::PropagationMismatch,
            Code::NoMatchingSource,
            Code::NoMatchingSource,
            Code::NoMatchingSource,
            Code::NoMatchingSource,
            Code::ArgumentMismatch,
        ]
    );
    for output in [report.to_json().unwrap(), report.to_junit_xml()] {
        assert!(!output.contains("0.123456789"));
    }
}

#[cfg(feature = "yaml")]
#[test]
fn decimal_policy_expectations_agree_with_json_evidence() {
    use agentstepcheck::policy;
    for (a, b) in [
        ("9007199254740991.0", "9007199254740990.0"),
        ("0.12345678901234567", "0.12345678901234568"),
        ("-1.2345678901234567e-1", "-1.2345678901234568e-1"),
    ] {
        let doc = policy::parse_yaml(&format!(
            "version: '1.0'\nrules:\n - argument: {{tool: lookup, field: /ids/0, expected: {a}}}"
        ))
        .unwrap();
        let specs = policy::validate_rules(&doc).unwrap();
        for (value, code) in [(a, Code::Passed), (b, Code::ArgumentMismatch)] {
            let trace = Trace::from_json(&approval(a, value)).unwrap();
            assert_eq!(
                trace.check(&specs[0].rule()).unwrap().code,
                code,
                "{a} vs {value}"
            );
        }
    }
}
