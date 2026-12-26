//! Offline import of the OTLP/JSON subset used by GenAI execute_tool spans.
use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::{Event, ToolCall, Trace};

/// Import errors omit attribute values and parser snippets. A duplicate
/// event error can identify the offending hexadecimal span ID.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum OtlpError {
    /// The input is not a supported OTLP JSON envelope.
    #[error("invalid OTLP JSON or structure at line {line}, column {column}")]
    InvalidDocument {
        /// One-based line number.
        line: usize,
        /// Column in the input line.
        column: usize,
    },
    /// A trace selector must be a nonzero 16-byte hexadecimal ID.
    #[error("expected a nonzero 32-digit hexadecimal trace ID")]
    InvalidTraceId,
    /// The batch contains tool spans belonging to different traces.
    #[error("multiple tool traces in export, select a trace ID")]
    MultipleTraces,
    /// A selection without tool spans cannot establish an empty recording.
    #[error("no matching gen_ai.operation.name=execute_tool spans")]
    NoToolSpans,
    /// A span has missing or ambiguous evidence.
    #[error("invalid OTLP span {index}: {reason}")]
    InvalidSpan {
        /// Zero-based span position across all resources and scopes.
        index: usize,
        /// Explanation without attribute values.
        reason: &'static str,
    },
    /// The resulting events failed native trace validation.
    #[error(transparent)]
    Trace(#[from] crate::Error),
}

#[derive(Deserialize)]
struct Export {
    #[serde(rename = "resourceSpans")]
    resources: Vec<Resource>,
}

#[derive(Deserialize)]
struct Resource {
    #[serde(rename = "scopeSpans", default)]
    scopes: Vec<Scope>,
}

#[derive(Deserialize)]
struct Scope {
    #[serde(default)]
    spans: Vec<Span>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Span {
    trace_id: String,
    span_id: String,
    #[serde(default)]
    attributes: Vec<Attribute>,
    start_time_unix_nano: Option<Value>,
    end_time_unix_nano: Option<Value>,
    #[serde(default)]
    status: SpanStatus,
}

#[derive(Deserialize, Default)]
struct SpanStatus {
    #[serde(default)]
    code: u32,
}

#[derive(Deserialize)]
struct Attribute {
    key: String,
    value: Value,
}

fn valid_id(id: &str, digits: usize) -> bool {
    id.len() == digits && id.bytes().all(|b| b.is_ascii_hexdigit()) && id.bytes().any(|b| b != b'0')
}

fn timestamp(value: &Value) -> Option<u64> {
    match value {
        Value::String(s) if s.bytes().all(|b| b.is_ascii_digit()) => s.parse().ok(),
        _ => value.as_u64(),
    }
}

fn string(value: &Value) -> Option<&str> {
    let fields = value.as_object()?;
    if fields.len() != 1 {
        return None;
    }
    fields
        .get("stringValue")?
        .as_str()
        .filter(|s| !s.trim().is_empty())
}

// A protobuf message with no repeated values may omit the values key.
fn values(value: &Value) -> Option<&[Value]> {
    match value.as_object()?.get("values") {
        None => Some(&[]),
        Some(v) => Some(v.as_array()?),
    }
}

// Decode only mapped AnyValues. Unknown attributes never become arguments.
fn decode(value: &Value) -> Option<Value> {
    let fields = value.as_object()?;
    if fields.len() != 1 {
        return None;
    }
    let (kind, data) = fields.iter().next()?;
    match kind.as_str() {
        "stringValue" => Some(data.as_str()?.into()),
        "boolValue" => Some(data.as_bool()?.into()),
        "intValue" => {
            let n = match data {
                Value::String(s) => s.parse::<i64>().ok()?,
                _ => data.as_i64()?,
            };
            Some(n.into())
        }
        "doubleValue" => Some(data.as_f64()?.into()),
        "arrayValue" => values(data)?
            .iter()
            .map(decode)
            .collect::<Option<Vec<_>>>()
            .map(Value::Array),
        "kvlistValue" => {
            let mut object = Map::new();
            for entry in values(data)? {
                let key = entry.get("key")?.as_str()?;
                if object
                    .insert(key.into(), decode(entry.get("value")?)?)
                    .is_some()
                {
                    return None;
                }
            }
            Some(Value::Object(object))
        }
        _ => None,
    }
}

fn arguments(value: &Value) -> Option<Value> {
    let args = match string(value) {
        Some(json) => serde_json::from_str(json).ok()?,
        None => decode(value)?,
    };
    args.is_object().then_some(args)
}

impl Span {
    fn tool(&self, index: usize) -> Result<Option<(u64, ToolCall)>, OtlpError> {
        let invalid = |reason| OtlpError::InvalidSpan { index, reason };
        let mut attrs = HashMap::new();
        for attr in &self.attributes {
            if attrs.insert(attr.key.as_str(), &attr.value).is_some() {
                return Err(invalid("duplicate attribute key"));
            }
        }
        let Some(operation) = attrs.get("gen_ai.operation.name") else {
            if attrs.contains_key("gen_ai.tool.name")
                || attrs.contains_key("gen_ai.tool.call.arguments")
            {
                return Err(invalid("missing gen_ai.operation.name"));
            }
            return Ok(None);
        };
        if string(operation).ok_or_else(|| invalid("invalid gen_ai.operation.name"))?
            != "execute_tool"
        {
            return Ok(None);
        }
        if !valid_id(&self.span_id, 16) {
            return Err(invalid("invalid spanId"));
        }
        let name = attrs
            .get("gen_ai.tool.name")
            .and_then(|v| string(v))
            .ok_or_else(|| invalid("missing or invalid gen_ai.tool.name"))?;
        let args = attrs
            .get("gen_ai.tool.call.arguments")
            .and_then(|v| arguments(v))
            .ok_or_else(|| invalid("gen_ai.tool.call.arguments must contain a recorded object"))?;
        let mut call = ToolCall::new(self.span_id.to_ascii_lowercase(), name, args);
        if let Some(result) = attrs.get("gen_ai.tool.call.result") {
            call.result =
                Some(decode(result).ok_or_else(|| invalid("invalid gen_ai.tool.call.result"))?);
        }
        let error = attrs.get("error.type");
        if error.is_some_and(|v| string(v).is_none()) {
            return Err(invalid("invalid error.type"));
        }
        call.success = match self.status.code {
            0 if error.is_some() => Some(false),
            0 => None,
            1 if error.is_some() => return Err(invalid("OK status contradicts error.type")),
            1 => Some(true),
            2 => Some(false),
            _ => return Err(invalid("invalid status code")),
        };
        let start = self
            .start_time_unix_nano
            .as_ref()
            .and_then(timestamp)
            .ok_or_else(|| invalid("missing or invalid startTimeUnixNano"))?;
        if let Some(end) = &self.end_time_unix_nano {
            let elapsed = timestamp(end)
                .and_then(|t| t.checked_sub(start))
                .ok_or_else(|| invalid("invalid endTimeUnixNano or negative duration"))?;
            call.duration_ms = Some(elapsed / 1_000_000);
        }
        Ok(Some((start, call)))
    }
}

impl Trace {
    /// Import one trace from an OTLP/JSON span export (feature `otlp`).
    /// Only GenAI `execute_tool` spans with recorded argument objects are imported.
    /// Calls are sorted by start time, preserving export order for ties.
    /// No approval, result, success or usage evidence is fabricated.
    pub fn from_otlp_json(input: &str) -> Result<Self, OtlpError> {
        import(input, None)
    }

    /// Import one trace from a multi-trace OTLP/JSON batch, selecting by
    /// case-insensitive 32-digit hexadecimal trace ID (feature `otlp`).
    pub fn from_otlp_json_for(input: &str, trace_id: &str) -> Result<Self, OtlpError> {
        if !valid_id(trace_id, 32) {
            return Err(OtlpError::InvalidTraceId);
        }
        import(input, Some(trace_id))
    }
}

fn import(input: &str, selected: Option<&str>) -> Result<Trace, OtlpError> {
    let export: Export = serde_json::from_str(input).map_err(|e| OtlpError::InvalidDocument {
        line: e.line(),
        column: e.column(),
    })?;
    let spans = export
        .resources
        .into_iter()
        .flat_map(|resource| resource.scopes)
        .flat_map(|scope| scope.spans);
    let mut trace_id: Option<String> = None;
    let mut calls = Vec::new();
    for (index, span) in spans.enumerate() {
        if !valid_id(&span.trace_id, 32) {
            return Err(OtlpError::InvalidSpan {
                index,
                reason: "invalid traceId",
            });
        }
        if selected.is_some_and(|id| !span.trace_id.eq_ignore_ascii_case(id)) {
            continue;
        }
        if let Some(call) = span.tool(index)? {
            if let Some(id) = &trace_id {
                if !span.trace_id.eq_ignore_ascii_case(id) {
                    return Err(OtlpError::MultipleTraces);
                }
            } else {
                trace_id = Some(span.trace_id);
            }
            calls.push(call);
        }
    }
    if calls.is_empty() {
        return Err(OtlpError::NoToolSpans);
    }
    calls.sort_by_key(|(start, _)| *start);
    let events = calls
        .into_iter()
        .map(|(_, call)| Event::ToolCall(call))
        .collect();
    Ok(Trace::new(events)?)
}
