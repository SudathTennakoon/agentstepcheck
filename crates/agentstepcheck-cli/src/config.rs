//! Decode the YAML data model first so quoted strings and numeric values stay distinct.
//! Borrow tool names and pointers from that document for the entire batch.
use agentstepcheck::{Comparison, Flow, RegressionPolicy, Rule};
use serde::Deserialize;
use serde_json::Value;
use serde_saphyr::{MergeKeyPolicy, NonFiniteFloatPolicy, Options};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("invalid YAML{0}")]
    Yaml(String),
    #[error("expected a mapping with version: \"1.0\" and a non-empty rules list")]
    Document,
    #[error("unsupported rules version, expected the string \"1.0\"")]
    Version,
    #[error("expected version: \"1.0\" and a non-empty regression mapping")]
    RegressionDocument,
    #[error(
        "invalid regression setting, expected known names with unsigned integer limits or boolean switches"
    )]
    RegressionSetting,
    #[error("rule {index}: {message}")]
    Rule { index: usize, message: String },
}

pub fn parse(input: &str) -> Result<Value, ConfigError> {
    let mut options = Options::default();
    options.strict_booleans = true;
    options.reject_unsupported_tags = true;
    options.reject_tagged_field_names = true;
    options.merge_keys = MergeKeyPolicy::Error;
    options.non_finite_float_policy = NonFiniteFloatPolicy::RejectAlways;
    options.with_snippet = false;
    serde_saphyr::from_str_with_options(input, options).map_err(|error| {
        // Parser snippets can contain secrets from nearby expected values.
        let at = error
            .location()
            .map(|pos| format!(" at line {}, column {}", pos.line(), pos.column()))
            .unwrap_or_default();
        ConfigError::Yaml(at)
    })
}

pub fn regression(input: &str) -> Result<RegressionPolicy, ConfigError> {
    let doc = parse(input)?;
    let settings = doc
        .get("regression")
        .filter(|_| doc.as_object().is_some_and(|o| o.len() == 2) && doc["version"] == "1.0")
        .and_then(Value::as_object)
        .filter(|m| !m.is_empty())
        .ok_or(ConfigError::RegressionDocument)?;
    // Explicit null must never silently turn off a configured threshold.
    if settings.values().any(Value::is_null) {
        return Err(ConfigError::RegressionSetting);
    }
    RegressionPolicy::deserialize(&doc["regression"]).map_err(|_| ConfigError::RegressionSetting)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Spec<'a> {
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
pub struct Propagation<'a> {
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
pub struct Compare<'a> {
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

pub fn specs(doc: &Value) -> Result<Vec<Spec<'_>>, ConfigError> {
    let obj = doc.as_object().ok_or(ConfigError::Document)?;
    if obj.len() != 2 || !obj.contains_key("version") {
        return Err(ConfigError::Document);
    }
    if obj["version"] != "1.0" {
        return Err(ConfigError::Version);
    }
    let entries = obj
        .get("rules")
        .and_then(Value::as_array)
        .filter(|r| !r.is_empty())
        .ok_or(ConfigError::Document)?;
    entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let invalid = |message: &str| ConfigError::Rule {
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
            Spec::deserialize(entry).map_err(|e| {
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
    pub fn rule(&self) -> Rule<'_> {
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
#[cfg(test)]
mod tests {
    use super::*;

    fn rejects(input: &str) {
        if let Ok(doc) = parse(input) {
            assert!(specs(&doc).is_err(), "unexpectedly accepted {input}");
        }
    }

    #[test]
    fn rejects_bad_document_shape_duplicate_keys_and_extra_documents() {
        let good = include_str!("../rules.yaml");
        for bad in [
            "",
            "[]",
            "rules: []",
            "version: '1.0'",
            "version: '1.0'\nrules: null",
            "version: '2.0'\nrules: [{called: {tool: x}}]",
            "version: '1.0'\nversion: '1.0'\nrules: [{called: {tool: x}}]",
        ] {
            rejects(bad);
        }
        rejects(&format!("{good}\n---\n{good}"));
        rejects(&format!("{good}\nextra: true"));
    }

    #[test]
    fn rejects_ambiguous_mappings_missing_parameters_and_non_json_values() {
        for entry in [
            "{}",
            "{called: null}",
            "{called: [x]}",
            "{made_up: {}}",
            "{called: {tool: x}, success: {tool: x}}",
            "{called: {tool: x, tool: y}}",
            "{called: {tool: x, extra: true}}",
            "{no_failed_calls: {unused: 1}}",
            "{call_count: {tool: x}}",
            "{max_calls: {limit: -1}}",
            "{max_cost_micros: {limit: 1.5}}",
            "{max_tokens: {limit: 18446744073709551616}}",
            "{max_calls: {limit: '12'}}",
            "{success: {tool: true}}",
            "{argument: {tool: x, field: /id}}",
            "{argument: {tool: x, field: /id, expected: .nan}}",
            "{argument: {tool: x, field: /id, expected: {x: 1, x: 2}}}",
            "{argument: {tool: x, field: /id, expected: !include private.yaml}}",
            "{unique_by_fields: {tool: x, fields: [1, 2]}}",
            "{approved: {tool: x, <<: {}}}",
        ] {
            rejects(&format!("version: '1.0'\nrules:\n  - {entry}"));
        }
    }

    #[test]
    fn correlation_keys_come_in_pairs_and_comparisons_require_both() {
        let fields = "source: a, source_field: /x, target: b, target_field: /x";
        for (rule, suffix) in [
            ("argument_from", ", source_key: /x"),
            ("result_from", ", target_key: /x"),
            ("argument_from", ", source_key: null, target_key: null"),
            ("compare_result", ", op: le"),
            ("compare_argument", ", source_key: /a, target_key: /b"),
            (
                "compare_argument",
                ", source_key: /a, target_key: /b, op: custom",
            ),
            ("result_from", ", op: eq"),
        ] {
            rejects(&format!(
                "version: '1.0'\nrules:\n  - {rule}: {{{fields}{suffix}}}"
            ));
        }
    }

    #[test]
    fn named_and_symbolic_comparisons_match() {
        let rules = include_str!("../examples/rules.yaml");
        use Comparison::*;
        for (name, symbol, want) in [
            ("eq", "==", Eq),
            ("ne", "!=", Ne),
            ("lt", "<", Lt),
            ("le", "<=", Le),
            ("gt", ">", Gt),
            ("ge", ">=", Ge),
        ] {
            for op in [name, symbol] {
                let input = rules.replace("op: le", &format!("op: '{op}'"));
                let doc = parse(&input).unwrap();
                let specs = specs(&doc).unwrap();
                assert!(matches!(specs[17].rule(),Rule::CompareArgument(_,actual) if actual==want));
            }
        }
    }

    #[test]
    fn rule_positions_are_one_based_and_bad_values_stay_private() {
        let doc = parse(
            "version: '1.0'\nrules:\n - called: {tool: x}\n - max_tokens: {limit: sensitive}",
        )
        .unwrap();
        let err = specs(&doc).err().unwrap().to_string();
        assert!(err.contains("rule 2"));
        assert!(!err.contains("sensitive"));
    }
}
