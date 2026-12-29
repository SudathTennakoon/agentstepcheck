use crate::{Comparison, Error, Flow};
use serde_json::Value;
use std::fmt;

/// A condition on a trace. Names are case-sensitive and fields are JSON Pointers.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Rule<'a> {
    /// At least one invocation.
    Called(&'a str),
    /// No invocation.
    NeverCalled(&'a str),
    /// Exact invocation count for a tool.
    CallCount(&'a str, usize),
    /// Inclusive upper bound on all calls.
    MaxCalls(usize),
    /// Inclusive lower bound on all calls.
    MinCalls(usize),
    /// The first invocation of the first tool precedes the first invocation of the second.
    Before(&'a str, &'a str),
    /// The first invocation of the first tool follows the first invocation of the second.
    After(&'a str, &'a str),
    /// Every matching call has the expected value at the given pointer.
    Argument(&'a str, &'a str, Value),
    /// Every matching invocation succeeded.
    Success(&'a str),
    /// No invocation failed. Missing outcomes are insufficient evidence.
    NoFailedCalls,
    /// Inclusive bound on the sum of input and output tokens.
    MaxTokens(u64),
    /// Inclusive bound on the cost in millionths of a currency unit.
    MaxCostMicros(u64),
    /// Inclusive bound on the duration of the entire trace.
    MaxDurationMs(u64),
    /// No two calls have the same tool and argument object.
    NoDuplicateCalls,
    /// The argument at this pointer is distinct across all matching calls.
    UniqueBy(&'a str, &'a str),
    /// Every target argument matches a preceding source argument.
    ArgumentFrom(Flow<'a>),
    /// Every target argument matches a preceding successful result.
    ResultFrom(Flow<'a>),
    /// Compare each target integer against the latest related source argument.
    CompareArgument(Flow<'a>, Comparison),
    /// Compare each target integer against the latest related successful result.
    CompareResult(Flow<'a>, Comparison),
    /// Require a prior approval for the exact call ID, tool and arguments.
    Approved(&'a str),
    /// Require distinct tuples of selected arguments for the tool.
    UniqueByFields(&'a str, &'a [&'a str]),
    /// Reject contiguous repeats of a tool call or sequence of calls.
    NoLoops {
        /// Number of consecutive copies that triggers a violation, at least two.
        repetitions: usize,
        /// Largest sequence length to examine, at least one.
        max_period: usize,
    },
}

impl Rule<'_> {
    /// Stable identifier used in reports.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Called(_) => "called",
            Self::NeverCalled(_) => "never_called",
            Self::CallCount(..) => "call_count",
            Self::MaxCalls(_) => "max_calls",
            Self::MinCalls(_) => "min_calls",
            Self::Before(..) => "before",
            Self::After(..) => "after",
            Self::Argument(..) => "argument",
            Self::Success(_) => "success",
            Self::NoFailedCalls => "no_failed_calls",
            Self::MaxTokens(_) => "max_tokens",
            Self::MaxCostMicros(_) => "max_cost_micros",
            Self::MaxDurationMs(_) => "max_duration_ms",
            Self::NoDuplicateCalls => "no_duplicate_calls",
            Self::UniqueBy(..) => "unique_by",
            Self::ArgumentFrom(..) => "argument_from",
            Self::ResultFrom(..) => "result_from",
            Self::CompareArgument(..) => "compare_argument",
            Self::CompareResult(..) => "compare_result",
            Self::Approved(..) => "approved",
            Self::UniqueByFields(..) => "unique_by_fields",
            Self::NoLoops { .. } => "no_loops",
        }
    }

    pub(crate) fn validate(&self) -> Result<(), Error> {
        let invalid = |reason| Error::InvalidRule {
            rule: self.name(),
            reason,
        };
        let tool = match self {
            Self::Before(a, b) | Self::After(a, b) => {
                if a == b {
                    return Err(invalid("order requires two different tools"));
                }
                if b.trim().is_empty() {
                    return Err(invalid("blank tool name"));
                }
                a
            }
            Self::Argument(_, _, expected) if crate::numbers::ambiguous(expected) => {
                return Err(Error::IntegerOutOfRange);
            }
            Self::Argument(tool, field, _) | Self::UniqueBy(tool, field) => {
                if !valid_pointer(field) {
                    return Err(invalid("invalid JSON Pointer"));
                }
                tool
            }
            Self::ArgumentFrom(flow)
            | Self::ResultFrom(flow)
            | Self::CompareArgument(flow, _)
            | Self::CompareResult(flow, _) => {
                if flow.source.trim().is_empty()
                    || flow.target.trim().is_empty()
                    || flow.source == flow.target
                {
                    return Err(invalid("provide two different, nonblank tools"));
                }
                if !valid_pointer(flow.source_field)
                    || !valid_pointer(flow.target_field)
                    || flow
                        .keys
                        .is_some_and(|(a, b)| !valid_pointer(a) || !valid_pointer(b))
                {
                    return Err(invalid("invalid JSON Pointer"));
                }
                if flow.keys.is_none()
                    && matches!(self, Self::CompareArgument(..) | Self::CompareResult(..))
                {
                    return Err(invalid(
                        "integer comparisons require a correlation key via Flow::by",
                    ));
                }
                return Ok(());
            }
            Self::NoLoops {
                repetitions,
                max_period,
            } => {
                if *repetitions < 2 || *max_period == 0 {
                    return Err(invalid(
                        "repetitions must be at least 2 and max_period must be positive",
                    ));
                }
                return Ok(());
            }
            Self::UniqueByFields(tool, fields) => {
                let mut seen = std::collections::HashSet::new();
                if fields.is_empty()
                    || fields
                        .iter()
                        .any(|field| !valid_pointer(field) || !seen.insert(*field))
                {
                    return Err(invalid("provide one or more distinct JSON Pointers"));
                }
                tool
            }
            Self::Approved(tool)
            | Self::Called(tool)
            | Self::NeverCalled(tool)
            | Self::Success(tool)
            | Self::CallCount(tool, _) => tool,
            _ => return Ok(()),
        };
        if tool.trim().is_empty() {
            return Err(invalid("blank tool name"));
        }
        Ok(())
    }
}

// serde_json resolves a pointer but does not reject all invalid escape sequences.
pub(crate) fn valid_pointer(field: &str) -> bool {
    if !field.is_empty() && !field.starts_with('/') {
        return false;
    }
    let mut bytes = field.bytes();
    while let Some(b) = bytes.next() {
        if b == b'~' && !matches!(bytes.next(), Some(b'0' | b'1')) {
            return false;
        }
    }
    true
}

impl fmt::Display for Rule<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArgumentFrom(flow) => flow.describe(f, "args", None),
            Self::ResultFrom(flow) => flow.describe(f, "result", None),
            Self::CompareArgument(flow, op) => flow.describe(f, "args", Some(*op)),
            Self::CompareResult(flow, op) => flow.describe(f, "result", Some(*op)),
            Self::Approved(tool) => write!(f, "require prior approval for every {tool:?} call"),
            Self::UniqueByFields(tool, fields) => {
                write!(f, "require distinct {fields:?} tuples for {tool:?}")
            }
            Self::NoLoops {
                repetitions,
                max_period,
            } => write!(
                f,
                "avoid {repetitions} consecutive copies of sequences up to {max_period} calls"
            ),
            Self::Called(tool) => write!(f, "call {tool:?} at least once"),
            Self::NeverCalled(tool) => write!(f, "never call {tool:?}"),
            Self::CallCount(tool, n) => write!(f, "call {tool:?} exactly {n} times"),
            Self::MaxCalls(n) => write!(f, "make at most {n} calls"),
            Self::MinCalls(n) => write!(f, "make at least {n} calls"),
            Self::Before(a, b) => write!(f, "call {a:?} before {b:?}"),
            Self::After(a, b) => write!(f, "call {a:?} after {b:?}"),
            Self::Argument(tool, field, _) => {
                write!(f, "match argument {field:?} on every {tool:?} call")
            }
            Self::Success(tool) => write!(f, "all {tool:?} calls succeed"),
            Self::NoFailedCalls => write!(f, "all calls succeed"),
            Self::MaxTokens(n) => write!(f, "use at most {n} tokens"),
            Self::MaxCostMicros(n) => write!(f, "spend at most {n} micros"),
            Self::MaxDurationMs(n) => write!(f, "finish within {n} ms"),
            Self::NoDuplicateCalls => write!(f, "avoid duplicate invocations"),
            Self::UniqueBy(tool, field) => write!(f, "use distinct {field:?} values for {tool:?}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_syntax() {
        for p in ["", "/", "/a~0b~1", "/~01", "/π/0"] {
            assert!(valid_pointer(p));
        }
        for p in ["a", "#/id", "/~", "/a~2", "/~~0"] {
            assert!(!valid_pointer(p));
        }
    }

    #[test]
    fn rule_display_escapes_labels_and_hides_expectations() {
        let rule = Rule::Argument("send\nmail", "/token", Value::from("secret"));
        let text = rule.to_string();
        assert!(!text.contains("secret"));
        assert!(!text.contains('\n'));
        assert!(text.contains("/token"));
    }
}
