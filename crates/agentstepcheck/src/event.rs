use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An observation in trace order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// An attempted tool invocation, including failed attempts.
    ToolCall(ToolCall),
    /// A recorded decision. Checked by [`crate::Rule::Approved`].
    Approval(Approval),
}

impl Event {
    /// Identifier shared by all event kinds in one trace.
    pub fn id(&self) -> &str {
        match self {
            Self::ToolCall(call) => &call.id,
            Self::Approval(approval) => &approval.id,
        }
    }

    pub(crate) fn validate(&self, index: usize) -> Result<(), crate::Error> {
        let invalid = |field| crate::Error::InvalidEvent { index, field };
        let (tool, args, result) = match self {
            Self::ToolCall(call) => (&call.tool, &call.args, call.result.as_ref()),
            Self::Approval(decision) => {
                if decision.call_id.trim().is_empty() {
                    return Err(invalid("call_id"));
                }
                (&decision.tool, &decision.args, None)
            }
        };
        if self.id().trim().is_empty() {
            return Err(invalid("id"));
        }
        if tool.trim().is_empty() {
            return Err(invalid("tool"));
        }
        if !args.is_object() {
            return Err(invalid("args"));
        }
        if crate::numbers::ambiguous(args) || result.is_some_and(crate::numbers::ambiguous) {
            return Err(crate::Error::IntegerOutOfRange);
        }
        Ok(())
    }
}

/// A tool invocation. Arguments must be a JSON object, including for no-argument tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolCall {
    /// Unique event ID.
    pub id: String,
    /// Case-sensitive tool name.
    pub tool: String,
    /// Input object. Use an empty object for a no-argument tool.
    pub args: Value,
    /// Returned data, if recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// None means the outcome was not recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success: Option<bool>,
    /// Time spent in this invocation, in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

impl ToolCall {
    /// Construct a call with no outcome or timing information.
    pub fn new(id: impl Into<String>, tool: impl Into<String>, args: Value) -> Self {
        Self {
            id: id.into(),
            tool: tool.into(),
            args,
            result: None,
            success: None,
            duration_ms: None,
        }
    }
}

/// Approval metadata retained for round trips. It never counts as a call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    /// Unique ID of this decision.
    pub id: String,
    /// Referenced invocation, which may never occur.
    pub call_id: String,
    /// Name of the proposed tool.
    pub tool: String,
    /// Recorded decision.
    pub decision: Decision,
    /// Proposed input object.
    pub args: Value,
}

/// Recorded approval outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// The proposal was approved.
    Approved,
    /// The proposal was denied.
    Denied,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validation_reports_location_without_echoing_arguments() {
        let event = Event::ToolCall(ToolCall::new("x", "lookup", json!(["private"])));
        let error = event.validate(7).unwrap_err();
        assert_eq!(error.to_string(), "invalid args at event 7");
    }

    #[test]
    fn denied_approval_can_refer_to_an_unexecuted_call() {
        let event = Event::Approval(Approval {
            id: "p".into(),
            call_id: "never-executed".into(),
            tool: "send".into(),
            decision: Decision::Denied,
            args: json!({}),
        });
        let trace = crate::Trace::new(vec![event]).unwrap();
        assert_eq!(trace.calls().count(), 0);
        assert_eq!(
            crate::Trace::from_json(&trace.to_json().unwrap()).unwrap(),
            trace
        );
    }
}
