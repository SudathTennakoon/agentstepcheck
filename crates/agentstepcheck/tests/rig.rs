#![cfg(feature = "rig")]

use agentstepcheck::{Error, RegressionPolicy, RigError, Rule, Trace, Usage};
use rig_core::completion::{CompletionRequest, CompletionResponse, Message, Usage as RigUsage};
use rig_core::effect::{
    Answered, Disposition, EffectId, EffectKind, EffectRecord, model_key, tool_key,
};
use rig_core::message::{Origin, ToolResultContent};
use rig_core::serve::{DispatchContext, RecordBuffer, Recorder};
use rig_core::tool::{ToolExecutionError, ToolOutput, ToolResult};
use rig_core::{ErrorKind, ErrorReport};
use serde_json::{Value, json};

fn tool(id: u64, name: &str, result: ToolResult) -> EffectRecord {
    EffectRecord::new(
        EffectId::from_raw(id),
        tool_key(name),
        EffectKind::ToolCall {
            name: name.into(),
            args: json!({"order":{"id":"private-id"},"items":[1,2]}).to_string(),
        },
        Ok(Answered::ToolResult { result }),
    )
}

fn lookup(id: u64) -> EffectRecord {
    tool(
        id,
        "lookup",
        ToolResult::success(ToolOutput::json(json!({"paid": 500}))),
    )
}

#[test]
fn embedded_arguments_cannot_silently_round_identifiers() {
    let mut record = lookup(1);
    let EffectKind::ToolCall { args, .. } = &mut record.kind else {
        unreachable!()
    };
    *args = r#"{"id":18446744073709551617}"#.into();
    assert!(matches!(
        Trace::from_rig_records(&[record]),
        Err(RigError::Trace(agentstepcheck::Error::IntegerOutOfRange))
    ));
}

fn completion(id: u64, input: Option<u64>, output: Option<u64>) -> EffectRecord {
    let mut usage = RigUsage::new();
    usage.input_tokens = input;
    usage.output_tokens = output;
    let response = CompletionResponse::new(
        vec![],
        usage,
        Origin::new("local", "local", "local"),
        json!({"private":"provider-data"}),
    );
    EffectRecord::new(
        EffectId::from_raw(id),
        model_key("local"),
        EffectKind::Completion {
            request: CompletionRequest::new(Message::user("private-prompt")).into(),
            stream: id.is_multiple_of(2),
        },
        Ok(Answered::Completion(response.into())),
    )
}

// Check every successful case via both the Rig wire format and native schema.
fn import(records: &[EffectRecord]) -> Trace {
    let trace = Trace::from_rig_records(records).unwrap();
    let wire = serde_json::to_string(records).unwrap();
    assert_eq!(Trace::from_rig_json(&wire).unwrap(), trace);
    assert_eq!(Trace::from_json(&trace.to_json().unwrap()).unwrap(), trace);
    trace
}

#[test]
fn actual_buffer_rejects_pending_work_and_preserves_begin_order_without_draining() {
    let buffer = RecordBuffer::new();
    let a = lookup(7);
    let b = tool(3, "pay", ToolResult::success(ToolOutput::text("ok")));
    for r in [&a, &b] {
        buffer.begin(
            r.id,
            r.key.clone(),
            r.kind.clone(),
            DispatchContext::default(),
        );
    }
    buffer.resolve(b.id, b.outcome);
    assert!(matches!(
        Trace::from_rig_buffer(&buffer),
        Err(RigError::InFlight)
    ));
    buffer.resolve(a.id, a.outcome);
    let trace = Trace::from_rig_buffer(&buffer).unwrap();
    assert_eq!(buffer.resolved(), 2);
    assert_eq!(trace, import(&buffer.records()));
    assert_eq!(
        trace.calls().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        ["effect:7", "effect:3"]
    );
    assert!(
        trace
            .evaluate(&[Rule::Before("lookup", "pay"), Rule::NoFailedCalls])
            .unwrap()
            .passed()
    );
    trace.assert_argument("lookup", "/items/1", 2);
    assert_eq!(trace.version(), "1.0");
    assert_eq!(trace.agent(), None);
    assert_eq!(trace.usage(), None);
}

#[test]
fn keeps_original_handler_answer_and_timing_instead_of_review_or_routing_key() {
    let mut r = lookup(u64::MAX);
    r.key = tool_key("alias");
    r.reviewed = Some(Err(ErrorReport::new(ErrorKind::Other, "private-review")));
    r.started_ms = Some(88);
    r.finished_ms = Some(101);
    let trace = import(&[r]);
    let call = trace.calls().next().unwrap();
    assert_eq!(call.id, format!("effect:{}", u64::MAX));
    assert_eq!(call.tool, "lookup");
    assert_eq!(call.result, Some(json!({"paid":500})));
    assert_eq!(call.success, Some(true));
    assert_eq!(call.duration_ms, Some(13));
    assert!(!trace.to_json().unwrap().contains("private-review"));
}

#[test]
fn text_is_literal_and_ambiguous_results_do_not_invent_structured_evidence() {
    let text = r#"{"looks":"structured"}"#;
    let multi = ToolOutput::content(vec![
        ToolResultContent::text("first"),
        ToolResultContent::json(json!(123)),
    ])
    .unwrap();
    let outputs = [
        ToolOutput::text(text),
        ToolOutput::json(Value::Null),
        multi,
        ToolOutput::json(json!(false)),
    ];
    let records = outputs
        .into_iter()
        .enumerate()
        .map(|(i, v)| tool(i as u64, "read", ToolResult::success(v)))
        .collect::<Vec<_>>();
    let trace = import(&records);
    assert!(trace.calls().all(|c| c.success == Some(true)));
    assert_eq!(
        trace.calls().map(|c| c.result.clone()).collect::<Vec<_>>(),
        [Some(json!(text)), None, None, Some(json!(false))]
    );
}

#[test]
fn counts_unsuccessful_attempts_and_omits_error_details() {
    let mut dispatch_error = lookup(1);
    dispatch_error.outcome = Err(ErrorReport::new(ErrorKind::Other, "private-handler"));
    let records = [
        dispatch_error,
        tool(
            2,
            "pay",
            ToolResult::failed(ToolExecutionError::other("private-error")),
        ),
        tool(
            3,
            "pay",
            ToolResult::failed(ToolExecutionError::refused("private-refusal")),
        ),
    ];
    let trace = import(&records);
    assert_eq!(trace.calls().count(), 3);
    assert!(
        trace
            .calls()
            .all(|c| c.success == Some(false) && c.result.is_none())
    );
    let report = trace.evaluate(&[Rule::NoFailedCalls]).unwrap();
    assert_eq!(report.summary.failed, 1);
    assert!(!report.to_string().contains("private-id"));
    let native = trace.to_json().unwrap();
    for secret in ["private-error", "private-handler", "private-refusal"] {
        assert!(!native.contains(secret));
    }
    let comparison = import(&[lookup(1)])
        .compare(&trace, &RegressionPolicy::default())
        .unwrap();
    assert!(!comparison.passed());
    assert!(!comparison.to_json().unwrap().contains("private-id"));
}

#[test]
fn excludes_early_answers_and_skips_without_inventing_approvals() {
    let mut early = lookup(1);
    early.disposition = Disposition::AnsweredBeforeStart;
    let skipped = tool(2, "pay", ToolResult::skipped("private-policy"));
    assert!(import(&[early, skipped]).events().is_empty());
    assert!(
        !import(&[lookup(3)])
            .evaluate(&[Rule::Approved("lookup")])
            .unwrap()
            .passed()
    );
}

#[test]
fn interrupted_dispatches_do_not_claim_success_or_failure() {
    for disposition in [
        Disposition::AnsweredWhileRunning,
        Disposition::Cancelled,
        Disposition::Superseded,
    ] {
        let mut r = lookup(1);
        r.disposition = disposition;
        if disposition != Disposition::AnsweredWhileRunning {
            assert!(Trace::from_rig_records(&[r.clone()]).is_err());
            r.started_ms = Some(0);
        }
        let trace = import(&[r]);
        let call = trace.calls().next().unwrap();
        assert_eq!(
            (call.success, &call.result, call.duration_ms),
            (None, &None, None)
        );
        assert_eq!(
            trace
                .evaluate(&[Rule::NoFailedCalls])
                .unwrap()
                .summary
                .insufficient_evidence,
            1
        );
    }
}

#[test]
fn proposed_calls_and_custom_effect_payloads_do_not_prove_execution() {
    use rig_core::message::{AssistantContent, ToolName};

    let mut proposal = completion(1, Some(12), Some(4));
    let Ok(Answered::Completion(response)) = &mut proposal.outcome else {
        unreachable!()
    };
    std::sync::Arc::make_mut(response)
        .choice
        .push(AssistantContent::tool_call(
            "call-1",
            ToolName::new("pay").unwrap(),
            json!({"amount": 100}),
        ));
    let custom = EffectRecord::new(
        EffectId::from_raw(2),
        tool_key("pay"),
        EffectKind::Custom {
            kind: "tool_call".into(),
            payload: json!({"name":"pay"}),
        },
        Ok(Answered::Custom {
            payload: json!("private-result"),
        }),
    );
    let trace = import(&[proposal, custom]);
    assert!(trace.calls().next().is_none());
    assert_eq!(trace.usage().unwrap().total_tokens(), Some(16));
    assert!(!trace.to_json().unwrap().contains("private-result"));
}

#[test]
fn sums_folded_completions_once_excluding_pre_start_answers_and_private_data() {
    let mut replay = completion(3, Some(99), Some(99));
    replay.disposition = Disposition::AnsweredBeforeStart;
    let trace = import(&[
        completion(1, Some(5), Some(0)),
        lookup(9),
        completion(2, Some(4), Some(7)),
        replay,
    ]);
    assert_eq!(
        trace.usage(),
        Some(&Usage {
            input_tokens: Some(9),
            output_tokens: Some(7),
            ..Usage::default()
        })
    );
    assert_eq!(trace.calls().count(), 1);
    assert!(trace.evaluate(&[Rule::MaxTokens(16)]).unwrap().passed());
    assert_eq!(
        trace
            .evaluate(&[Rule::MaxTokens(15)])
            .unwrap()
            .summary
            .failed,
        1
    );
    let native = trace.to_json().unwrap();
    assert!(!native.contains("private-prompt") && !native.contains("provider-data"));
}

#[test]
fn incomplete_completions_do_not_understate_budgets() {
    let first = completion(1, Some(1), Some(2));
    let partial = completion(2, Some(3), None);
    let trace = import(&[first.clone(), partial]);
    assert_eq!(trace.usage().unwrap().input_tokens, Some(4));
    assert_eq!(trace.usage().unwrap().output_tokens, None);
    assert!(trace.events().is_empty());
    assert_eq!(
        trace
            .evaluate(&[
                Rule::MaxTokens(100),
                Rule::MaxCostMicros(100),
                Rule::MaxDurationMs(100)
            ])
            .unwrap()
            .summary
            .insufficient_evidence,
        3
    );

    let mut failed = completion(3, None, None);
    failed.outcome = Err(ErrorReport::new(ErrorKind::Other, "private"));
    assert_eq!(import(&[failed, first.clone()]).usage(), None);

    let mut interrupted = completion(4, Some(2), Some(3));
    interrupted.disposition = Disposition::AnsweredWhileRunning;
    assert_eq!(import(&[first.clone(), interrupted]).usage(), None);
    let mut incomplete = RigUsage::new();
    incomplete.input_tokens = Some(3);
    incomplete += RigUsage::new();
    assert!(!incomplete.tokens_complete());
    let mut aggregate = completion(5, None, None);
    if let Ok(Answered::Completion(response)) = &mut aggregate.outcome {
        std::sync::Arc::make_mut(response).usage = incomplete;
    }
    assert_eq!(import(&[first, aggregate]).usage(), None);
}

#[test]
fn token_overflow_is_an_error_and_zero_is_known() {
    for limits in [(Some(u64::MAX), Some(0)), (Some(0), Some(u64::MAX))] {
        let records = [
            completion(1, limits.0, limits.1),
            completion(2, Some(1), Some(1)),
        ];
        assert!(matches!(
            Trace::from_rig_records(&records),
            Err(RigError::InvalidRecord { index: 1, .. })
        ));
    }
    let trace = import(&[completion(1, Some(0), Some(0))]);
    assert_eq!(trace.usage().unwrap().total_tokens(), Some(0));
}

#[test]
fn duration_needs_both_stamps_and_checked_subtraction() {
    let mut r = lookup(1);
    r.finished_ms = Some(0);
    assert_eq!(
        import(&[r.clone()]).calls().next().unwrap().duration_ms,
        None
    );
    r.started_ms = Some(0);
    assert_eq!(
        import(&[r.clone()]).calls().next().unwrap().duration_ms,
        Some(0)
    );
    r.started_ms = Some(1);
    assert!(Trace::from_rig_records(&[r]).is_err());
}

#[test]
fn rejects_empty_duplicate_or_mixed_runs_and_mismatched_results() {
    assert!(matches!(Trace::from_rig_json("[]"), Err(RigError::Empty)));
    assert!(matches!(
        Trace::from_rig_buffer(&RecordBuffer::new()),
        Err(RigError::Empty)
    ));
    let mut r = lookup(1);
    r.scope = Some("private-run".into());
    let mut second = lookup(2);
    for scope in [None, Some("other".into())] {
        second.scope = scope;
        let err = Trace::from_rig_records(&[r.clone(), second.clone()]).unwrap_err();
        assert!(matches!(err, RigError::InvalidRecord { index: 1, .. }));
        assert!(!err.to_string().contains("private-run"));
    }
    second.scope = r.scope.clone();
    assert_eq!(import(&[r, second]).calls().count(), 2);
    assert!(Trace::from_rig_records(&[completion(1, None, None), lookup(1)]).is_err());
    let mut bad = lookup(2);
    bad.outcome = completion(5, None, None).outcome;
    assert!(Trace::from_rig_records(&[bad]).is_err());
}

#[test]
fn rejects_invalid_wire_shapes_and_unsupported_arguments_without_echoing_them() {
    for input in [
        "{}",
        "synthetic-secret",
        r#"[{"id":"private-id"}]"#,
        r#"[{"id":1}]"#,
    ] {
        let err = Trace::from_rig_json(input).unwrap_err();
        assert!(matches!(err, RigError::InvalidDocument { .. }));
        assert!(!format!("{err:?}").contains("private-id"));
    }
    for (name, args) in [
        (" ", "{}"),
        ("lookup", "[1]"),
        ("lookup", "null"),
        ("lookup", r#""private-id""#),
        ("lookup", "{private-id"),
    ] {
        let mut bad = lookup(2);
        bad.kind = EffectKind::ToolCall {
            name: name.into(),
            args: args.into(),
        };
        let err = Trace::from_rig_records(&[lookup(1), bad]).unwrap_err();
        assert!(matches!(err, RigError::InvalidRecord { index: 1, .. }));
        assert!(!format!("{err:?}").contains("private-id"));
    }
}

fn bounded(json: &str, limits: agentstepcheck::Limits) -> Result<Trace, RigError> {
    let mut record = lookup(1);
    let EffectKind::ToolCall { args, .. } = &mut record.kind else {
        unreachable!()
    };
    *args = json.into();
    let input = serde_json::to_string(&[record]).unwrap();
    Trace::from_rig_json_with(&input, limits)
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
        Err(RigError::Trace(Error::DuplicateKey))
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
        Err(RigError::Trace(Error::LimitExceeded("events")))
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
        Err(RigError::Trace(Error::LimitExceeded("depth")))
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
