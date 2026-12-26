use std::{collections::HashMap, fmt};

use serde_json::Value;

use crate::{Code, Outcome, Redaction, Rule, Status, ToolCall, Trace};

/// A source field and the target argument that depends on it.
///
/// [`Rule::ArgumentFrom`] reads the source arguments. [`Rule::ResultFrom`]
/// reads results of explicitly successful calls. Without a key, any preceding
/// eligible value can match. With [`Flow::by`], only the latest eligible source
/// with the same argument key is used. Each target attempt is checked.
///
/// ```
/// use agentstepcheck::{Comparison, Flow, Trace};
/// let trace = Trace::from_json(r#"{"version":"1.0","events":[
///   {"type":"tool_call","id":"a","tool":"get_order","args":{"id":"A"},
///    "success":true,"result":{"total":100}},
///   {"type":"tool_call","id":"b","tool":"refund","args":{"order_id":"A","amount":80}}
/// ]}"#)?;
/// let limit = Flow::new("get_order", "/total", "refund", "/amount")
///     .by("/id", "/order_id");
/// trace.assert_compare_result(limit, Comparison::Le);
/// trace.assert_argument_from(Flow::new("get_order", "/id", "refund", "/order_id"));
/// # Ok::<(), agentstepcheck::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub struct Flow<'a> {
    pub(crate) source: &'a str,
    pub(crate) source_field: &'a str,
    pub(crate) target: &'a str,
    pub(crate) target_field: &'a str,
    pub(crate) keys: Option<(&'a str, &'a str)>,
}

impl<'a> Flow<'a> {
    /// Select two different tools and their respective JSON Pointers.
    pub const fn new(
        source: &'a str,
        source_field: &'a str,
        target: &'a str,
        target_field: &'a str,
    ) -> Self {
        Self {
            source,
            source_field,
            target,
            target_field,
            keys: None,
        }
    }

    /// Relate calls by equal, non-null argument values. Both pointers read arguments,
    /// even when the value being compared comes from a result.
    pub const fn by(mut self, source_key: &'a str, target_key: &'a str) -> Self {
        self.keys = Some((source_key, target_key));
        self
    }

    pub(crate) fn describe(
        &self,
        f: &mut fmt::Formatter<'_>,
        origin: &str,
        op: Option<Comparison>,
    ) -> fmt::Result {
        write!(
            f,
            "{:?} args {:?} {} preceding {:?} {origin} {:?}",
            self.target,
            self.target_field,
            op.unwrap_or(Comparison::Eq),
            self.source,
            self.source_field
        )?;
        if let Some((a, b)) = self.keys {
            write!(f, " by {a:?} and {b:?}")?;
        }
        Ok(())
    }
}

/// Integer comparison in target-to-source order. For example, `Le` means target ≤ source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    /// Equal.
    Eq,
    /// Different.
    Ne,
    /// Less than.
    Lt,
    /// Less than or equal.
    Le,
    /// Greater than.
    Gt,
    /// Greater than or equal.
    Ge,
}

impl Comparison {
    fn accepts(self, target: i128, source: i128) -> bool {
        match self {
            Self::Eq => target == source,
            Self::Ne => target != source,
            Self::Lt => target < source,
            Self::Le => target <= source,
            Self::Gt => target > source,
            Self::Ge => target >= source,
        }
    }
}

impl fmt::Display for Comparison {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
        })
    }
}

fn integer(value: &Value) -> Option<i128> {
    value
        .as_i64()
        .map(i128::from)
        .or_else(|| value.as_u64().map(i128::from))
}

fn field<'a>(object: &'a Value, pointer: &str) -> Option<&'a Value> {
    object.pointer(pointer).filter(|v| !v.is_null())
}

// Index only observations already seen. An unkeyed flow indexes the value
// itself. A keyed flow replaces the previous observation for that key.
#[derive(Default)]
struct Sources<'a> {
    values: HashMap<&'a Value, Result<&'a Value, Code>>,
    last_value: Option<&'a Value>,
    incomplete: Option<Code>,
}

impl<'a> Sources<'a> {
    fn record(&mut self, call: &'a ToolCall, flow: Flow<'_>, result: bool) {
        if result && call.success == Some(false) {
            return;
        }
        let value = if !result {
            field(&call.args, flow.source_field).ok_or(Code::MissingArgument)
        } else if call.success.is_none() {
            Err(Code::MissingOutcome)
        } else {
            call.result
                .as_ref()
                .and_then(|v| field(v, flow.source_field))
                .ok_or(Code::MissingResult)
        };
        if let Some((pointer, _)) = flow.keys {
            let Some(key) = field(&call.args, pointer) else {
                self.incomplete.get_or_insert(Code::MissingArgument);
                return;
            };
            // An unknown outcome cannot displace an explicitly successful result.
            if value == Err(Code::MissingOutcome) {
                self.values.entry(key).or_insert(value);
            } else {
                self.values.insert(key, value);
            }
        } else {
            match value {
                Ok(v) => {
                    self.values.insert(v, Ok(v));
                    self.last_value = Some(v);
                }
                Err(reason) => {
                    self.incomplete.get_or_insert(reason);
                }
            }
        }
    }

    fn lookup(&self, flow: Flow<'_>, call: &ToolCall, actual: &Value) -> Result<&'a Value, Code> {
        let key = match flow.keys {
            Some((_, pointer)) => field(&call.args, pointer).ok_or(Code::MissingArgument)?,
            None => actual,
        };
        if let Some(value) = self.values.get(key) {
            return *value;
        }
        if let Some(reason) = self.incomplete {
            return Err(reason);
        }
        // If no value matched, report a concrete mismatch against the last
        // observed value only for unkeyed flows. Never borrow another order.
        self.last_value.ok_or(Code::NoMatchingSource)
    }
}

impl Rule<'_> {
    pub(crate) fn check_flow(
        &self,
        trace: &Trace,
        flow: Flow<'_>,
        op: Option<Comparison>,
        redaction: Redaction<'_>,
    ) -> Outcome {
        let result = matches!(self, Rule::ResultFrom(_) | Rule::CompareResult(..));
        let mut sources = Sources::default();
        let mut found = false;
        let mut unknown = None;
        for call in trace.calls() {
            if call.tool == flow.source {
                sources.record(call, flow, result);
                continue;
            }
            if call.tool != flow.target {
                continue;
            }
            found = true;
            let evidence = field(&call.args, flow.target_field)
                .ok_or(Code::MissingArgument)
                .and_then(|actual| {
                    sources
                        .lookup(flow, call, actual)
                        .map(|expected| (expected, actual))
                });
            let outcome = match evidence {
                Err(code) => {
                    let reason = match code {
                        Code::MissingResult => "source result field is missing or null",
                        Code::MissingOutcome => "source success was not recorded",
                        Code::MissingArgument => "argument or correlation key is missing or null",
                        _ => "no eligible preceding source for this target",
                    };
                    self.problem(
                        code,
                        reason,
                        Some(call),
                        "preceding source and complete values",
                        Value::Null,
                    )
                }
                Ok((expected, actual)) => {
                    let (code, reason) = if let Some(op) = op {
                        match (integer(actual), integer(expected)) {
                            (Some(a), Some(b)) if op.accepts(a, b) => continue,
                            (Some(_), Some(_)) => {
                                (Code::ComparisonFailed, "integer comparison failed")
                            }
                            _ => (Code::NonInteger, "comparison requires two exact integers"),
                        }
                    } else if actual == expected {
                        continue;
                    } else {
                        (
                            Code::PropagationMismatch,
                            "target differs from prior source values",
                        )
                    };
                    // Showing arguments never opts a caller into revealing tool results.
                    let source = if result {
                        Redaction::HideArguments
                    } else {
                        redaction
                    };
                    self.problem(
                        code,
                        reason,
                        Some(call),
                        source.argument(flow.source_field, expected),
                        redaction.argument(flow.target_field, actual),
                    )
                }
            };
            if outcome.status == Status::Failed {
                return outcome;
            }
            unknown.get_or_insert(outcome);
        }
        if !found {
            return self.absent(flow.target);
        }
        unknown.unwrap_or_else(|| self.passed())
    }
}
