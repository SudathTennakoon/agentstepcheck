use agentstepcheck::{Error, Event, ToolCall, Trace, Usage, VERSION};
use serde_json::json;

#[test]
fn rejects_malformed_and_partial_documents() {
    for input in [
        "{",
        "",
        r#"{}"#,
        r#"{"version":"1.0"}"#,
        r#"{"events":[]}"#,
        r#"{"version":"1.0","events":[],"usage":{"cost_micros":-1}}"#,
        r#"{"version":"1.0","events":[],"usage":{"input_tokens":18446744073709551616}}"#,
        r#"{"version":"1.0","events":[],"usage":{"duration_ms":0.2}}"#,
        r#"{"version":"1.0","events":[],"usgae":{}}"#,
        r#"{"version":"1.0","events":[]} trailing"#,
    ] {
        assert!(
            matches!(Trace::from_json(input), Err(Error::Json(_))),
            "{input}"
        );
    }
    assert!(matches!(
        Trace::from_file("tests/fixtures/nonexistent.json"),
        Err(Error::Io(_))
    ));
}

#[test]
fn version_is_explicit() {
    assert!(
        matches!(Trace::from_json(r#"{"version":"2.0","events":[]}"#), Err(Error::UnsupportedVersion(v)) if v=="2.0")
    );
    let trace = Trace::from_json(r#"{"version":"1.0","events":[]}"#).unwrap();
    assert_eq!(trace.version(), VERSION);
    assert_eq!(trace.agent(), None);
    assert_eq!(trace.usage(), None);
    assert!(trace.events().is_empty());
}

#[test]
fn invalid_events_rejected_via_both_parsers() {
    for event in [
        json!({"type":"message","id":"a"}),
        json!({"type":"tool_call","id":"a","tool":"a"}),
        json!({"type":"tool_call","id":"a","tool":"a","args":null}),
        json!({"type":"tool_call","id":"a","tool":"a","args":[]}),
        json!({"type":"tool_call","id":"a","tool":"a","args":{},"success":"true"}),
        json!({"type":"tool_call","id":"a","tool":"a","args":{},"sucess":true}),
        json!({"type":"tool_call","id":"a","args":{}}),
        json!({"type":"tool_call","tool":"a","args":{}}),
        json!({"type":"tool_call","id":" ","tool":"a","args":{}}),
        json!({"type":"tool_call","id":"a","tool":"","args":{}}),
        json!({"type":"approval","id":"a","tool":"a","args":{},"decision":"unknown","call_id":"c"}),
        json!({"type":"approval","id":"a","tool":"a","args":{},"decision":"approved","call_id":" "}),
    ] {
        let doc = json!({"version":"1.0","events":[event]}).to_string();
        assert!(Trace::from_json(&doc).is_err(), "{doc}");
        assert!(serde_json::from_str::<Trace>(&doc).is_err(), "{doc}");
    }
}

#[test]
fn ids_unique_even_across_event_types() {
    let source =
        include_str!("fixtures/customer-support-pass.json").replace("approval_001", "call_001");
    assert!(matches!(Trace::from_json(&source),Err(Error::DuplicateId(id)) if id=="call_001"));
    let call = Event::ToolCall(ToolCall::new("one", "search", json!({})));
    assert!(matches!(
        Trace::new(vec![call.clone(), call]),
        Err(Error::DuplicateId(_))
    ));
}

#[test]
fn programmatic_validation_and_roundtrip() {
    let bad = Event::ToolCall(ToolCall::new("a", "run", json!(false)));
    assert!(matches!(
        Trace::new(vec![bad]),
        Err(Error::InvalidEvent {
            index: 0,
            field: "args"
        })
    ));
    let mut call = ToolCall::new("a", "run", json!({"config":null}));
    call.result = Some(json!([{"items":42}]));
    let trace = Trace::new(vec![Event::ToolCall(call)])
        .unwrap()
        .with_agent("example")
        .with_usage(Usage {
            duration_ms: Some(u64::MAX),
            ..Usage::default()
        });
    let json = trace.to_json().unwrap();
    assert_eq!(Trace::from_json(&json).unwrap(), trace);
    assert_eq!(serde_json::from_str::<Trace>(&json).unwrap(), trace);
    assert!(!json.contains("success"));
}
