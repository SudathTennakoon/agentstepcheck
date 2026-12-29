//! Small, deterministic mutation campaigns for CI. Increase ASC_MUTATIONS locally.
use agentstepcheck::{Code, Event, Limits, Redaction, Rule, ToolCall, Trace};
use serde_json::{Value, json};

fn mutations(seed: &str, mut check: impl FnMut(&str)) {
    let runs = std::env::var("ASC_MUTATIONS").map_or(256, |n| n.parse().unwrap());
    let tokens = [
        "",
        "}",
        "[",
        "\"",
        "\\",
        "~2",
        "\0",
        "∞",
        "0",
        "1e999",
        "18446744073709551616",
        "null",
        "/",
        "true",
    ];
    assert!(seed.is_ascii());
    let mut state = 17_u64;
    let mut next = |limit: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as usize % limit
    };
    check(seed);
    for _ in 0..runs {
        let mut sample = seed.to_owned();
        let pos = next(seed.len() + 1);
        let end = (pos + next(6)).min(seed.len());
        sample.replace_range(pos..end, tokens[next(tokens.len())]);
        check(&sample);
    }
}

fn strict() -> Limits {
    Limits {
        strict: true,
        max_input_bytes: Some(4096),
        max_events: Some(10),
        max_depth: Some(24),
        max_rules: Some(8),
    }
}

fn call(args: Value) -> Trace {
    Trace::new(vec![Event::ToolCall(ToolCall::new("e", "read", args))]).unwrap()
}

#[test]
fn trace_mutations() {
    mutations(
        &call(json!({"id":true,"nested":[1,2,null]}))
            .to_json()
            .unwrap(),
        |text| {
            if let Ok(t) = Trace::from_json_with(text, strict()) {
                assert_eq!(t, Trace::from_json(text).unwrap());
                assert_eq!(t, Trace::from_json(&t.to_json().unwrap()).unwrap());
            }
        },
    );
}

#[cfg(feature = "yaml")]
#[test]
fn policy_mutations() {
    use agentstepcheck::policy;
    mutations(
        "version: '1.0'\nrules:\n - argument: {tool: read, field: /id, expected: 10}",
        |text| {
            if let Ok(doc) = policy::parse_yaml_with(text, strict()) {
                if let Ok(specs) = policy::validate_rules(&doc) {
                    for spec in specs {
                        call(json!({})).check(&spec.rule()).unwrap();
                    }
                }
                let _ = policy::validate_config(&doc);
            }
        },
    );
}

#[cfg(feature = "otlp")]
#[test]
fn otlp_mutations() {
    let seed = r#"{"resourceSpans":[{"scopeSpans":[{"spans":[{"traceId":"1234567890abcdef1234567890abcdef","spanId":"1234567890abcdef","startTimeUnixNano":"5","attributes":[{"key":"gen_ai.operation.name","value":{"stringValue":"execute_tool"}},{"key":"gen_ai.tool.name","value":{"stringValue":"read"}},{"key":"gen_ai.tool.call.arguments","value":{"stringValue":"{}"}}]}]}]}]}"#;
    Trace::from_otlp_json_with(seed, None, strict()).unwrap();
    mutations(seed, |text| {
        if let Ok(t) = Trace::from_otlp_json_with(text, None, strict()) {
            assert_eq!(t, Trace::from_json(&t.to_json().unwrap()).unwrap());
        }
    });
}

#[test]
fn pointer_mutations() {
    let t = call(json!({"a/b":[{"~key":42}]}));
    mutations("/a~1b/0/~0key", |p| {
        if let Ok(out) = t.check(&Rule::Argument("read", p, json!(42))) {
            let value = t.calls().next().unwrap().args.pointer(p);
            assert_eq!(out.code == Code::Passed, value == Some(&json!(42)));
        }
    });
}

#[test]
fn numeric_mutations() {
    mutations("18446744073709551615", |token| {
        if let Ok(x) = token.parse::<u64>() {
            let doc = format!(
                r#"{{"version":"1.0","events":[{{"type":"tool_call","id":"e","tool":"read","args":{{"id":{token}}}}}]}}"#
            );
            if let Ok(t) = Trace::from_json_with(&doc, strict()) {
                assert_eq!(t.calls().next().unwrap().args["id"], json!(x));
            }
        }
    });
}

#[test]
fn report_mutations() {
    mutations("private<&> payload", |secret| {
        let t = call(json!({"private":secret}));
        let r = t
            .evaluate(&[Rule::Argument("read", "/private", Value::Null)])
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&r.to_json().unwrap()).unwrap()["outcomes"][0]["actual"],
            "[REDACTED]"
        );
        assert!(r.to_junit_xml().contains("failure"));
    });
}

#[test]
fn escaped_nested_credentials_never_survive_redaction() {
    for secret in [
        "api-key-synthetic",
        "synthetic-passphrase",
        "auth-token-synthetic",
        "18446744073709551617",
        "test@example.invalid",
        "test-card-0000",
    ] {
        let t = call(json!({"a/b":[{"~key":secret}]}));
        let rules = [
            Rule::Argument("read", "", json!({})),
            Rule::Argument("read", "/a~1b/0/~0key", Value::Null),
        ];
        for visibility in [
            Redaction::HideArguments,
            Redaction::HideFields(&["/a~1b/0/~0key"]),
        ] {
            let r = t.evaluate_with(&rules, visibility).unwrap();
            for output in [r.to_json().unwrap(), r.to_junit_xml(), r.to_string()] {
                assert!(!output.contains(secret));
            }
        }
        assert!(t.to_json().unwrap().contains(secret));
    }
}

#[test]
fn no_phantom_changes_for_identical_measured_runs() {
    use agentstepcheck::{RegressionPolicy, Usage};
    for n in [0, 1, 1 << 53, u64::MAX] {
        let mut measured = ToolCall::new("e", "read", json!({"n":n}));
        measured.success = Some(true);
        let t = Trace::new(vec![Event::ToolCall(measured)])
            .unwrap()
            .with_usage(Usage {
                input_tokens: Some(n),
                output_tokens: Some(n),
                duration_ms: Some(n),
                cost_micros: Some(n),
            });
        let same = Trace::from_json(&t.to_json().unwrap()).unwrap();
        assert!(
            t.compare(
                &same,
                &RegressionPolicy {
                    max_tokens_increase: Some(0),
                    max_cost_micros_increase: Some(0),
                    max_duration_ms_increase: Some(0),
                    max_calls_increase: Some(0),
                    ..Default::default()
                }
            )
            .unwrap()
            .passed()
        );
    }
}
