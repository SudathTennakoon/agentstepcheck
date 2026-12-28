//! Versioned rule and regression policies shared by the CLI and language bindings.
//! Pass a decoded document, including its string `version` field. The optional
//! `yaml` feature includes the CLI's strict YAML decoder.

use crate::{Comparison, Flow, RegressionPolicy, Rule};
use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;

/// Structural policy errors. Parameter values are omitted from diagnostics.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum PolicyError {
    /// Input exceeded a caller-supplied policy bound.
    #[error("policy limit exceeded: {0}")]
    LimitExceeded(&'static str),
    /// Invalid YAML syntax or unsupported YAML features.
    #[cfg(feature = "yaml")]
    #[error("invalid YAML{0}")]
    Yaml(String),
    /// Malformed top-level rule document.
    #[error("expected a mapping with version: \"1.0\" and a non-empty rules list")]
    Document,
    /// Unsupported schema version.
    #[error("unsupported rules version, expected the string \"1.0\"")]
    Version,
    /// Malformed regression document.
    #[error("expected version: \"1.0\" and a non-empty regression mapping")]
    RegressionDocument,
    /// Every regression check is disabled.
    #[error("enable at least one regression check")]
    Disabled,
    /// Invalid or unknown setting.
    #[error(
        "invalid regression setting, expected known names with unsigned integer limits or boolean switches"
    )]
    RegressionSetting,
    /// One rule could not be decoded.
    #[error("rule {index}: {message}")]
    Rule {
        /// One-based position in the rules list.
        index: usize,
        /// Schema diagnostic.
        message: String,
    },
}

/// Decode a single YAML policy, rejecting duplicate keys, merge keys,
/// unsupported tags and non-finite numbers. Diagnostics omit input snippets.
#[cfg(feature = "yaml")]
pub fn parse_yaml(input: &str) -> Result<Value, PolicyError> {
    parse_yaml_with(input, crate::Limits::default())
}

/// Parse one policy, honoring the caller's byte, nesting and rule bounds.
/// Rule count is checked after YAML decoding, before building rule specifications.
#[cfg(feature = "yaml")]
pub fn parse_yaml_with(input: &str, limits: crate::Limits) -> Result<Value, PolicyError> {
    if limits.max_input_bytes.is_some_and(|max| input.len() > max) {
        return Err(PolicyError::LimitExceeded("input bytes"));
    }
    use serde_saphyr::{MergeKeyPolicy, NonFiniteFloatPolicy, Options};
    let mut options = Options::default();
    if let Some(depth) = limits.max_depth {
        let budget = options.budget.get_or_insert_with(Default::default);
        budget.max_depth = budget.max_depth.min(depth);
    }
    options.strict_booleans = true;
    options.reject_unsupported_tags = true;
    options.reject_tagged_field_names = true;
    options.merge_keys = MergeKeyPolicy::Error;
    options.non_finite_float_policy = NonFiniteFloatPolicy::RejectAlways;
    options.with_snippet = false;
    let doc: Value = serde_saphyr::from_str_with_options(input, options).map_err(|error| {
        // Parser snippets can contain secrets from nearby expected values.
        let at = error
            .location()
            .map(|pos| format!(" at line {}, column {}", pos.line(), pos.column()))
            .unwrap_or_default();
        PolicyError::Yaml(at)
    })?;
    if let (Some(max), Some(entries)) =
        (limits.max_rules, doc.get("rules").and_then(Value::as_array))
        && entries.len() > max
    {
        return Err(PolicyError::LimitExceeded("rules"));
    }
    Ok(doc)
}

/// Decode a versioned regression policy. The evaluator checks that at least
/// one comparison is enabled when the policy is used.
pub fn regression(doc: &Value) -> Result<RegressionPolicy, PolicyError> {
    let settings = doc
        .get("regression")
        .filter(|_| doc.as_object().is_some_and(|o| o.len() == 2) && doc["version"] == "1.0")
        .and_then(Value::as_object)
        .filter(|m| !m.is_empty())
        .ok_or(PolicyError::RegressionDocument)?;
    // Explicit null must never silently turn off a configured threshold.
    if settings.values().any(Value::is_null) {
        return Err(PolicyError::RegressionSetting);
    }
    RegressionPolicy::deserialize(&doc["regression"]).map_err(|_| PolicyError::RegressionSetting)
}

/// Validate a complete regression configuration without reading any traces.
pub fn validate_config(doc: &Value) -> Result<RegressionPolicy, PolicyError> {
    let policy = regression(doc)?;
    policy.validate().map_err(|_| PolicyError::Disabled)?;
    Ok(policy)
}

/// Validate structure and semantics, reporting one-based rule positions.
pub fn validate_rules(doc: &Value) -> Result<Vec<RuleSpec<'_>>, PolicyError> {
    let specs = rules(doc)?;
    for (i, spec) in specs.iter().enumerate() {
        spec.rule().validate().map_err(|e| PolicyError::Rule {
            index: i + 1,
            message: e.to_string(),
        })?;
    }
    Ok(specs)
}

/// A decoded rule borrowing its strings from a policy document.
pub struct RuleSpec<'a>(Spec<'a>);

impl RuleSpec<'_> {
    /// Borrow the parameters for use with [`crate::Trace::evaluate`].
    pub fn rule(&self) -> Rule<'_> {
        self.0.rule()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
enum Spec<'a> {
    Called {
        tool: &'a str,
    },
    NeverCalled {
        tool: &'a str,
    },
    CallCount {
        tool: &'a str,
        expected: usize,
    },
    MaxCalls {
        limit: usize,
    },
    MinCalls {
        limit: usize,
    },
    Before {
        first: &'a str,
        second: &'a str,
    },
    After {
        first: &'a str,
        second: &'a str,
    },
    Argument {
        tool: &'a str,
        field: &'a str,
        expected: Value,
    },
    Success {
        tool: &'a str,
    },
    NoFailedCalls {},
    MaxTokens {
        limit: u64,
    },
    MaxCostMicros {
        limit: u64,
    },
    MaxDurationMs {
        limit: u64,
    },
    NoDuplicateCalls {},
    UniqueBy {
        tool: &'a str,
        field: &'a str,
    },
    ArgumentFrom(Propagation<'a>),
    ResultFrom(Propagation<'a>),
    CompareArgument(Compare<'a>),
    CompareResult(Compare<'a>),
    Approved {
        tool: &'a str,
    },
    UniqueByFields {
        tool: &'a str,
        fields: Vec<&'a str>,
    },
    NoLoops {
        repetitions: usize,
        max_period: usize,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Propagation<'a> {
    source: &'a str,
    source_field: &'a str,
    target: &'a str,
    target_field: &'a str,
    source_key: Option<&'a str>,
    target_key: Option<&'a str>,
}

impl Propagation<'_> {
    fn flow(&self) -> Flow<'_> {
        let flow = Flow::new(
            self.source,
            self.source_field,
            self.target,
            self.target_field,
        );
        match (self.source_key, self.target_key) {
            (Some(source), Some(target)) => flow.by(source, target),
            _ => flow,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Compare<'a> {
    source: &'a str,
    source_field: &'a str,
    target: &'a str,
    target_field: &'a str,
    source_key: &'a str,
    target_key: &'a str,
    #[serde(deserialize_with = "operator")]
    op: Comparison,
}

impl Compare<'_> {
    fn flow(&self) -> Flow<'_> {
        Flow::new(
            self.source,
            self.source_field,
            self.target,
            self.target_field,
        )
        .by(self.source_key, self.target_key)
    }
}

fn operator<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Comparison, D::Error> {
    match <&str>::deserialize(d)? {
        "eq" | "==" => Ok(Comparison::Eq),
        "ne" | "!=" => Ok(Comparison::Ne),
        "lt" | "<" => Ok(Comparison::Lt),
        "le" | "<=" => Ok(Comparison::Le),
        "gt" | ">" => Ok(Comparison::Gt),
        "ge" | ">=" => Ok(Comparison::Ge),
        _ => Err(serde::de::Error::custom(
            "expected op eq, ne, lt, le, gt or ge",
        )),
    }
}

/// Decode a non-empty versioned rule list in declaration order. The
/// evaluator checks semantic constraints such as valid JSON Pointers.
///
/// ```
/// use agentstepcheck::{Trace, policy};
/// let doc = serde_json::json!({"version":"1.0","rules":[{"max_calls":{"limit":0}}]});
/// let specs = policy::rules(&doc)?;
/// let rules: Vec<_> = specs.iter().map(policy::RuleSpec::rule).collect();
/// assert!(Trace::new(vec![])?.evaluate(&rules)?.passed());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn rules(doc: &Value) -> Result<Vec<RuleSpec<'_>>, PolicyError> {
    let obj = doc.as_object().ok_or(PolicyError::Document)?;
    if obj.len() != 2 || !obj.contains_key("version") {
        return Err(PolicyError::Document);
    }
    if obj["version"] != "1.0" {
        return Err(PolicyError::Version);
    }
    let entries = obj
        .get("rules")
        .and_then(Value::as_array)
        .filter(|r| !r.is_empty())
        .ok_or(PolicyError::Document)?;
    entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let invalid = |message: &str| PolicyError::Rule {
                index: i + 1,
                message: message.to_owned(),
            };
            let map = entry
                .as_object()
                .filter(|o| o.len() == 1)
                .ok_or_else(|| invalid("expected exactly one rule name"))?;
            let params = map
                .values()
                .next()
                .and_then(Value::as_object)
                .ok_or_else(|| invalid("expected a parameter mapping, use {} for no parameters"))?;
            if params.contains_key("source_key") != params.contains_key("target_key")
                || ["source_key", "target_key"]
                    .iter()
                    .any(|key| params.get(*key).is_some_and(Value::is_null))
            {
                return Err(invalid(
                    "provide source_key and target_key together as JSON Pointers",
                ));
            }
            Spec::deserialize(entry).map(RuleSpec).map_err(|e| {
                // Only emit schema diagnostics. Type errors may include the input value.
                let msg = e.to_string();
                if msg.starts_with("missing field") || msg.starts_with("expected op") {
                    invalid(&msg)
                } else if msg.starts_with("unknown variant") {
                    invalid("unknown rule name")
                } else if msg.starts_with("unknown field") {
                    invalid("unknown parameter")
                } else {
                    invalid("invalid parameter type or value")
                }
            })
        })
        .collect()
}

impl Spec<'_> {
    fn rule(&self) -> Rule<'_> {
        match self {
            Self::Called { tool } => Rule::Called(tool),
            Self::NeverCalled { tool } => Rule::NeverCalled(tool),
            Self::CallCount { tool, expected } => Rule::CallCount(tool, *expected),
            Self::MaxCalls { limit } => Rule::MaxCalls(*limit),
            Self::MinCalls { limit } => Rule::MinCalls(*limit),
            Self::Before { first, second } => Rule::Before(first, second),
            Self::After { first, second } => Rule::After(first, second),
            Self::Argument {
                tool,
                field,
                expected,
            } => Rule::Argument(tool, field, expected.clone()),
            Self::Success { tool } => Rule::Success(tool),
            Self::NoFailedCalls {} => Rule::NoFailedCalls,
            Self::MaxTokens { limit } => Rule::MaxTokens(*limit),
            Self::MaxCostMicros { limit } => Rule::MaxCostMicros(*limit),
            Self::MaxDurationMs { limit } => Rule::MaxDurationMs(*limit),
            Self::NoDuplicateCalls {} => Rule::NoDuplicateCalls,
            Self::UniqueBy { tool, field } => Rule::UniqueBy(tool, field),
            Self::ArgumentFrom(flow) => Rule::ArgumentFrom(flow.flow()),
            Self::ResultFrom(flow) => Rule::ResultFrom(flow.flow()),
            Self::CompareArgument(c) => Rule::CompareArgument(c.flow(), c.op),
            Self::CompareResult(c) => Rule::CompareResult(c.flow(), c.op),
            Self::Approved { tool } => Rule::Approved(tool),
            Self::UniqueByFields { tool, fields } => Rule::UniqueByFields(tool, fields),
            Self::NoLoops {
                repetitions,
                max_period,
            } => Rule::NoLoops {
                repetitions: *repetitions,
                max_period: *max_period,
            },
        }
    }
}
