#![cfg(feature = "otlp")]

use agentstepcheck::{Code, Error, OtlpError, RegressionPolicy, Rule, Trace};
use serde_json::{Value, json};

const ID: &str = "0123456789abcdef0123456789abcdef";
const OTHER: &str = "b123456789abcdef0123456789abcdef";

fn span(name: &str, id: &str, start: u64) -> Value {
    json!({
        "traceId": ID, "spanId": id, "startTimeUnixNano": start.to_string(),
        "attributes": [
            {"key":"gen_ai.operation.name","value":{"stringValue":"execute_tool"}},
            {"key":"gen_ai.tool.name","value":{"stringValue":name}},
            {"key":"gen_ai.tool.call.arguments","value":{"stringValue":r#"{"key":"private-argument"}"#}}
        ]
    })
}

fn export(spans: Vec<Value>) -> String {
    json!({"resourceSpans":[{"scopeSpans":[{"spans":spans}]}]}).to_string()
}

fn imported(span: Value) -> Result<Trace, OtlpError> {
    Trace::from_otlp_json(&export(vec![span]))
}

#[test]
fn embedded_arguments_cannot_silently_round_identifiers() {
    let mut s = span("lookup", "abcdef0123456789", 1);
    s["attributes"][2]["value"]["stringValue"] = json!(r#"{"id":18446744073709551617}"#);
    assert!(matches!(
        imported(s),
        Err(OtlpError::Trace(Error::IntegerOutOfRange))
    ));
}

#[test]
fn combines_scopes_and_resources_in_stable_start_order_and_ignores_non_tool_spans() {
    let mut later = span("last", "AAAAAAAAAAAAAAAA", u64::MAX - 1);
    later["traceId"] = ID.to_uppercase().into();
    later["endTimeUnixNano"] = u64::MAX.into();
    later["ignoredField"] = json!(true);
    let mut first = span("first", "0000000000000001", 1);
    first["startTimeUnixNano"] = 1.into();
    first["endTimeUnixNano"] = "2000999".into();
    let tied = span("second", "0000000000000002", 1);
    let chat = json!({"traceId":OTHER,"spanId":"1234123412341234","attributes":[
        {"key":"gen_ai.operation.name","value":{"stringValue":"chat"}}
    ]});
    let data = json!({"resourceSpans":[
        {"scopeSpans":[{"spans":[later,chat]},{"spans":[first]}]},
        {"scopeSpans":[{"spans":[tied]}]}
    ]})
    .to_string();
    let trace = Trace::from_otlp_json(&data).unwrap();
    let calls = trace.calls().collect::<Vec<_>>();
    assert_eq!(
        calls.iter().map(|c| c.tool.as_str()).collect::<Vec<_>>(),
        ["first", "second", "last"]
    );
    assert_eq!(calls[0].duration_ms, Some(2));
    assert_eq!(calls[1].duration_ms, None);
    assert_eq!(calls[2].duration_ms, Some(0));
    assert_eq!(calls[2].id, "aaaaaaaaaaaaaaaa");
    assert_eq!(trace.version(), "1.0");
    assert_eq!(Trace::from_json(&trace.to_json().unwrap()).unwrap(), trace);
    assert_eq!(Trace::from_otlp_json(&data).unwrap(), trace);
}

#[test]
fn decodes_structured_arguments_results_and_integer_boundaries() {
    let mut s = span("lookup", "abcdef0123456789", 123);
    s["attributes"][2]["value"] = json!({"kvlistValue":{"values":[
        {"key":"flags","value":{"arrayValue":{"values":[
            {"boolValue":true},{"intValue":"-9223372036854775808"},{"intValue":5},{"doubleValue":1.25},
            {"kvlistValue":{}},{"arrayValue":{}},{"stringValue":"123"}
        ]}}}
    ]}});
    let attrs = s["attributes"].as_array_mut().unwrap();
    attrs.push(
        json!({"key":"gen_ai.tool.call.result","value":{"kvlistValue":{"values":[
            {"key":"payload","value":{"stringValue":"private-result"}}
        ]}}}),
    );
    attrs.push(json!({"key":"unrelated","value":{"bytesValue":"YWJj"}}));
    let trace = imported(s).unwrap();
    trace.assert_argument(
        "lookup",
        "/flags",
        json!([true, i64::MIN, 5, 1.25, {}, [], "123"]),
    );
    let call = trace.calls().next().unwrap();
    assert_eq!(call.result.as_ref().unwrap()["payload"], "private-result");
    assert_eq!(call.success, None);
}

#[test]
fn unsupported_or_ambiguous_values_fail_without_echoing_arguments() {
    let mut s = span("lookup", "abcdef0123456789", 123);
    for value in [
        json!({"stringValue":"private-argument"}),
        json!({"stringValue":"[]"}),
        json!({"bytesValue":"private-argument"}),
        json!({"kvlistValue":{},"boolValue":true}),
        json!({"kvlistValue":{"values":[{"key":"x","value":{"intValue":"9223372036854775808"}}]}}),
        json!({"kvlistValue":{"values":[{"key":"x","value":{"intValue":0}},{"key":"x","value":{"intValue":1}}]}}),
        json!({"kvlistValue":{"values":"private-argument"}}),
    ] {
        s["attributes"][2]["value"] = value;
        let error = imported(s.clone()).unwrap_err();
        assert!(matches!(error, OtlpError::InvalidSpan { index: 0, .. }));
        assert!(!format!("{error:?} {error}").contains("private-argument"));
    }
    s["status"] = json!({"code":"private-argument"});
    let err = imported(s).unwrap_err();
    assert!(matches!(err, OtlpError::InvalidDocument { .. }));
    assert!(!format!("{err:?} {err}").contains("private-argument"));
}

#[test]
fn unset_status_and_absent_metadata_never_fabricate_success_or_usage() {
    let s = span("lookup", "abcdef0123456789", 123);
    let t = imported(s).unwrap();
    let c = t.calls().next().unwrap();
    assert!(t.usage().is_none() && c.result.is_none() && c.success.is_none());
    assert_eq!(
        t.check(&Rule::NoFailedCalls).unwrap().code,
        Code::MissingOutcome
    );
    assert_eq!(
        t.check(&Rule::MaxDurationMs(99)).unwrap().code,
        Code::MissingUsage
    );
    assert_eq!(
        t.check(&Rule::Approved("lookup")).unwrap().code,
        Code::ApprovalRequired
    );
    let r = t
        .evaluate(&[Rule::Argument("lookup", "/key", json!("private-expected"))])
        .unwrap();
    assert!(!r.to_json().unwrap().contains("private-"));
    assert!(!r.to_junit_xml().contains("private-"));
}

#[test]
fn status_and_error_type_feed_regression_checks() {
    let mut s = span("lookup", "abcdef0123456789", 123);
    s["status"] = json!({"code":1});
    let ok = imported(s.clone()).unwrap();
    ok.assert_no_failed_calls();
    s["status"] = json!({"code":2});
    let failed = imported(s.clone()).unwrap();
    let r = ok.compare(&failed, &RegressionPolicy::default()).unwrap();
    assert_eq!(r.new_failures, ["lookup"]);
    s["status"] = json!({"code":0});
    assert_eq!(
        imported(s.clone()).unwrap().calls().next().unwrap().success,
        None
    );
    s["attributes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key":"error.type","value":{"stringValue":"timeout"}}));
    assert_eq!(imported(s.clone()).unwrap(), failed);
    for code in [1, 3] {
        s["status"] = json!({"code":code});
        assert!(matches!(
            imported(s.clone()),
            Err(OtlpError::InvalidSpan { .. })
        ));
    }
}

#[test]
fn selects_one_trace_without_combining_unrelated_runs() {
    let a = span("a", "abcdef0123456789", 1);
    let mut b = span("b", "abcdef0123456789", 1);
    b["traceId"] = OTHER.into();
    let data = export(vec![a, b]);
    assert!(matches!(
        Trace::from_otlp_json(&data),
        Err(OtlpError::MultipleTraces)
    ));
    let t = Trace::from_otlp_json_for(&data, &ID.to_uppercase()).unwrap();
    t.assert_called("a");
    t.assert_never_called("b");
    Trace::from_otlp_json_for(&data, OTHER)
        .unwrap()
        .assert_called("b");
    for id in [
        "bad",
        "00000000000000000000000000000000",
        "z123456789abcdef0123456789abcdef",
    ] {
        assert!(matches!(
            Trace::from_otlp_json_for(&data, id),
            Err(OtlpError::InvalidTraceId)
        ));
    }
    assert!(matches!(
        Trace::from_otlp_json_for(&data, "ffffffffffffffffffffffffffffffff"),
        Err(OtlpError::NoToolSpans)
    ));
}

#[test]
fn validates_ids_timestamps_and_uniqueness() {
    let s = span("a", "abcdef0123456789", 123);
    let mut other = s.clone();
    other["spanId"] = "ABCDEF0123456789".into();
    assert!(matches!(
        Trace::from_otlp_json(&export(vec![s.clone(), other])),
        Err(OtlpError::Trace(Error::DuplicateId(_)))
    ));
    for (field, invalid) in [
        ("startTimeUnixNano", Value::Null),
        ("startTimeUnixNano", json!(-1)),
        ("endTimeUnixNano", json!("122")),
        ("endTimeUnixNano", json!("18446744073709551616")),
        ("spanId", json!("xyz")),
        ("spanId", json!("0000000000000000")),
        ("traceId", json!("abcd")),
    ] {
        let mut bad = s.clone();
        bad[field] = invalid;
        assert!(matches!(imported(bad), Err(OtlpError::InvalidSpan { .. })));
    }
}

#[test]
fn incomplete_tools_cannot_be_silently_skipped_or_treated_as_empty_inputs() {
    assert!(matches!(
        Trace::from_otlp_json("{}"),
        Err(OtlpError::InvalidDocument { .. })
    ));
    assert!(matches!(
        Trace::from_otlp_json(&export(vec![])),
        Err(OtlpError::NoToolSpans)
    ));
    let s = span("a", "abcdef0123456789", 123);
    for i in 0..3 {
        let mut bad = s.clone();
        bad["attributes"].as_array_mut().unwrap().remove(i);
        assert!(matches!(
            imported(bad.clone()),
            Err(OtlpError::InvalidSpan { .. })
        ));
        let mut duplicate = s.clone();
        duplicate["attributes"]
            .as_array_mut()
            .unwrap()
            .push(s["attributes"][i].clone());
        assert!(matches!(
            imported(duplicate),
            Err(OtlpError::InvalidSpan { .. })
        ));
    }
    let mut empty = s;
    empty["attributes"][2]["value"] = json!({"stringValue":"{}"});
    imported(empty).unwrap().assert_argument("a", "", json!({}));
}

fn bounded(json: &str, limits: agentstepcheck::Limits) -> Result<Trace, OtlpError> {
    let mut s = span("lookup", "abcdef0123456789", 1);
    s["attributes"][2]["value"]["stringValue"] = json!(json);
    let input = export(vec![s]);
    Trace::from_otlp_json_with(&input, None, limits)
}

#[test]
fn strict_import_checks_escaped_keys_inside_argument_strings() {
    let input = r#"{"x":[{"id":1,"\u0069d":2}]}"#;
    bounded(input, Default::default()).unwrap();
    let limits = agentstepcheck::Limits {
        strict: true,
        ..Default::default()
    };
    assert!(matches!(
        bounded(input, limits),
        Err(OtlpError::Trace(Error::DuplicateKey))
    ));
}

#[test]
fn import_counts_only_real_calls() {
    let mut limits = agentstepcheck::Limits {
        max_events: Some(1),
        ..Default::default()
    };
    bounded(r#"{"events":[1,2,3]}"#, limits).unwrap();
    limits.max_events = Some(0);
    assert!(matches!(
        bounded("{}", limits),
        Err(OtlpError::Trace(Error::LimitExceeded("events")))
    ));
}

#[test]
fn embedded_containers_have_their_own_depth_budget() {
    let limits = agentstepcheck::Limits {
        max_depth: Some(20),
        ..Default::default()
    };
    bounded("{}", limits).unwrap();
    let input = format!(r#"{{"deep":{}0{}}}"#, "[".repeat(21), "]".repeat(21));
    assert!(matches!(
        bounded(&input, limits),
        Err(OtlpError::Trace(Error::LimitExceeded("depth")))
    ));
}

#[test]
fn embedded_arguments_preserve_adjacent_decimals() {
    for strict in [false, true] {
        let trace = bounded(
            r#"{"n":[9007199254740991.0,9007199254740990.0]}"#,
            agentstepcheck::Limits {
                strict,
                ..Default::default()
            },
        )
        .unwrap();
        let call = trace.calls().next().unwrap();
        assert_eq!(
            call.args["n"],
            json!([9007199254740991.0, 9007199254740990.0])
        );
    }
}
