use agentstepcheck::{Error, Limits, Trace};
const INPUT: &str =
    r#"{"version":"1.0","events":[{"type":"tool_call","tool":"a","id":"a","args":{"x":1}}]}"#;
fn strict() -> Limits {
    Limits {
        strict: true,
        ..Default::default()
    }
}
#[test]
fn legacy_last_key_wins() {
    let t = Trace::from_json(&INPUT.replace("\"x\":1", "\"x\":0,\"x\":1")).unwrap();
    assert_eq!(t.calls().next().unwrap().args["x"], 1);
}
#[test]
fn reject_ambiguous_values_without_echoing_keys() {
    for pair in [
        r#""secret":1,"secret":0"#,
        r#""s\u0065cret":0,"secret":1"#,
        r#""nested":[{"a":0,"a":1}]"#,
    ] {
        let s = INPUT.replace("\"x\":1", pair);
        assert!(matches!(
            Trace::from_json_with(&s, strict()),
            Err(Error::DuplicateKey)
        ));
    }
}
#[test]
fn strict_preserves_values() {
    for value in [
        "true",
        "false",
        "null",
        "-1",
        "1.5",
        "18446744073709551615",
        r#"[{"x":1},{"x":"a"}]"#,
    ] {
        let s = INPUT.replace("\"x\":1", &format!("\"x\":{value}"));
        assert_eq!(
            Trace::from_json(&s).unwrap(),
            Trace::from_json_with(&s, strict()).unwrap()
        );
    }
}
#[test]
fn depth_boundary() {
    for depth in 0..=6 {
        let l = Limits {
            max_depth: Some(depth),
            ..strict()
        };
        assert_eq!(Trace::from_json_with(INPUT, l).is_ok(), depth >= 4);
    }
}
#[test]
fn byte_boundary() {
    for n in INPUT.len() - 1..=INPUT.len() + 1 {
        let l = Limits {
            max_input_bytes: Some(n),
            ..Default::default()
        };
        assert_eq!(Trace::from_json_with(INPUT, l).is_ok(), n >= INPUT.len());
    }
}
#[test]
fn event_boundary() {
    let input = INPUT.replace("\"x\":1", "\"events\":[1,2]");
    for n in 0..=2 {
        let l = Limits {
            max_events: Some(n),
            ..Default::default()
        };
        assert_eq!(Trace::from_json_with(&input, l).is_ok(), n >= 1);
    }
}
#[test]
fn reject_extra_documents() {
    assert!(matches!(
        Trace::from_json_with(&format!("{INPUT}{INPUT}"), strict()),
        Err(Error::Json(_))
    ));
}
#[test]
fn malformed_corpus_does_not_panic() {
    for n in 0..INPUT.len() {
        assert!(Trace::from_json_with(&INPUT[..n], strict()).is_err());
    }
    assert!(strict().check_json(&"[".repeat(5000)).is_err());
}
