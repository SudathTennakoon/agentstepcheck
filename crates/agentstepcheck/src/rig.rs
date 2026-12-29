//! Offline conversion of Rig dispatch records into native trace evidence.
use std::collections::HashSet;

use rig_core::effect::{Answered, Disposition, EffectKind, EffectRecord};
use rig_core::serve::RecordBuffer;
use serde_json::Value;

use crate::{Event, Limits, ToolCall, Trace, Usage};

/// Rig import errors omit prompts, arguments, result values and provider errors.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RigError {
    /// The input could not be decoded as a JSON array of Rig effect records.
    #[error("invalid Rig record array at line {line}, column {column}")]
    InvalidDocument {
        /// Line at which decoding failed.
        line: usize,
        /// Column at which decoding failed.
        column: usize,
    },
    /// A snapshot would silently omit unfinished dispatches.
    #[error("Rig recording still has in-flight dispatches")]
    InFlight,
    /// An empty recording supplies no evidence of a run.
    #[error("empty Rig recording")]
    Empty,
    /// A record is invalid or cannot be represented faithfully.
    #[error("invalid Rig record {index}: {reason}")]
    InvalidRecord {
        /// Zero-based index in the supplied record sequence.
        index: usize,
        /// Explanation without payload values.
        reason: &'static str,
    },
    /// The resulting events failed native trace validation.
    #[error(transparent)]
    Trace(#[from] crate::Error),
}

impl Trace {
    /// Snapshot one finished Rig run without draining its [`RecordBuffer`].
    ///
    /// Stop dispatching and await all workers first. Rig omits pending records
    /// from snapshots, so this rejects buffers with outstanding dispatches.
    pub fn from_rig_buffer(buffer: &RecordBuffer) -> Result<Self, RigError> {
        if buffer.in_flight() != 0 {
            return Err(RigError::InFlight);
        }
        Self::from_rig_records(&buffer.records())
    }

    /// Decode one run saved with `serde_json::to_string(&buffer.records())`.
    /// The array must use the Rig 0.47 effect record format, in dispatch order.
    /// No handler, provider or replay engine runs during conversion.
    pub fn from_rig_json(json: &str) -> Result<Self, RigError> {
        Self::from_rig_json_with(json, Limits::default())
    }

    /// Apply import limits to the record array and encoded tool arguments.
    pub fn from_rig_json_with(json: &str, limits: Limits) -> Result<Self, RigError> {
        limits.check_import(json).map_err(|e| match e {
            crate::Error::Json(e) => RigError::InvalidDocument {
                line: e.line(),
                column: e.column(),
            },
            other => other.into(),
        })?;
        let records = serde_json::from_str::<Vec<EffectRecord>>(json).map_err(|error| {
            RigError::InvalidDocument {
                line: error.line(),
                column: error.column(),
            }
        })?;
        Self::from_rig_records_with(&records, limits)
    }

    /// Convert one Rig run in dispatch order. Supply the entire recording,
    /// with unique effect IDs and a consistent scope (or all scopes absent).
    ///
    /// Records describe attempts, including failed dispatches and refusals.
    /// Pre-start answers and skipped calls are excluded. Handler results take
    /// precedence over reviewer replacements. Only successful single JSON or
    /// plain text results are retained. The trace can contain sensitive data.
    ///
    /// Each token counter is summed only if known across all attempted
    /// completions. No run duration, cost or approval events are inferred.
    ///
    /// ```
    /// use agentstepcheck::Trace;
    /// use rig_core::effect::{Answered, EffectId, EffectKind, EffectRecord, tool_key};
    /// use rig_core::tool::{ToolOutput, ToolResult};
    ///
    /// let record = EffectRecord::new(
    ///     EffectId::from_raw(1), tool_key("lookup"),
    ///     EffectKind::ToolCall { name: "lookup".into(), args: r#"{"id":7}"#.into() },
    ///     Ok(Answered::ToolResult { result: ToolResult::success(ToolOutput::text("found")) }),
    /// );
    /// let trace = Trace::from_rig_records(&[record])?;
    /// trace.assert_argument("lookup", "/id", 7);
    /// # Ok::<(), agentstepcheck::RigError>(())
    /// ```
    pub fn from_rig_records(records: &[EffectRecord]) -> Result<Self, RigError> {
        Self::from_rig_records_with(records, Limits::default())
    }

    /// Apply limits to encoded arguments and the number of converted calls.
    pub fn from_rig_records_with(
        records: &[EffectRecord],
        limits: Limits,
    ) -> Result<Self, RigError> {
        let first = records.first().ok_or(RigError::Empty)?;
        let mut ids = HashSet::with_capacity(records.len());
        let mut events = Vec::new();
        let mut tokens = None;
        for (index, record) in records.iter().enumerate() {
            let invalid = |reason| RigError::InvalidRecord { index, reason };
            if record.scope != first.scope {
                return Err(invalid("mixed dispatch scopes"));
            }
            if !ids.insert(record.id) {
                return Err(invalid("duplicate effect ID"));
            }
            if let Ok(answer) = &record.outcome
                && answer.family() != record.kind.family()
            {
                return Err(invalid("answer does not match effect family"));
            }
            if record.disposition == Disposition::AnsweredBeforeStart {
                continue;
            }

            match &record.kind {
                EffectKind::ToolCall { name, args } => {
                    if let Some(call) = tool_call(index, record, name, args, limits)? {
                        limits.check_import_count(events.len() + 1)?;
                        events.push(Event::ToolCall(call));
                    }
                }
                EffectKind::Completion { .. } => {
                    let totals = tokens.get_or_insert(Usage {
                        input_tokens: Some(0),
                        output_tokens: Some(0),
                        ..Usage::default()
                    });
                    match &record.outcome {
                        Ok(Answered::Completion(response))
                            if record.disposition == Disposition::Ran
                                && response.usage.tokens_complete() =>
                        {
                            add_tokens(
                                &mut totals.input_tokens,
                                response.usage.input_tokens,
                                index,
                            )?;
                            add_tokens(
                                &mut totals.output_tokens,
                                response.usage.output_tokens,
                                index,
                            )?;
                        }
                        _ => *totals = Usage::default(),
                    }
                }
                _ => {}
            }
        }
        let trace = Self::new(events)?;
        Ok(match tokens {
            Some(usage) if usage != Usage::default() => trace.with_usage(usage),
            _ => trace,
        })
    }
}

fn add_tokens(total: &mut Option<u64>, next: Option<u64>, index: usize) -> Result<(), RigError> {
    *total = match (*total, next) {
        (Some(a), Some(b)) => Some(a.checked_add(b).ok_or(RigError::InvalidRecord {
            index,
            reason: "token count overflow",
        })?),
        _ => None,
    };
    Ok(())
}

fn tool_call(
    index: usize,
    record: &EffectRecord,
    name: &str,
    args: &str,
    limits: Limits,
) -> Result<Option<ToolCall>, RigError> {
    let invalid = |reason| RigError::InvalidRecord { index, reason };
    let (success, result) = match record.disposition {
        Disposition::Ran => match &record.outcome {
            Ok(Answered::ToolResult { result }) if result.is_skipped() => return Ok(None),
            Ok(Answered::ToolResult { result }) if result.is_success() => {
                let output = result.output();
                let value = output
                    .as_json()
                    .filter(|v| !v.is_null())
                    .cloned()
                    .or_else(|| output.as_text().map(Value::from));
                (Some(true), value)
            }
            _ => (Some(false), None),
        },
        Disposition::AnsweredWhileRunning => (None, None),
        Disposition::Cancelled | Disposition::Superseded if record.started_ms.is_some() => {
            (None, None)
        }
        _ => return Err(invalid("cannot establish whether tool dispatch started")),
    };
    if name.trim().is_empty() {
        return Err(invalid("blank tool name"));
    }
    limits.check_import(args).map_err(|e| match e {
        crate::Error::Json(_) => invalid("invalid tool arguments JSON"),
        other => other.into(),
    })?;
    let args = serde_json::from_str::<Value>(args)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| invalid("expected tool arguments to be a JSON object"))?;
    let mut call = ToolCall::new(record.id.to_string(), name, args);
    call.success = success;
    call.result = result;
    if let (Some(start), Some(end)) = (record.started_ms, record.finished_ms) {
        call.duration_ms = Some(
            end.checked_sub(start)
                .ok_or_else(|| invalid("reversed timestamps"))?,
        );
    }
    Ok(Some(call))
}
