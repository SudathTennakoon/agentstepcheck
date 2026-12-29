//! Offline discovery. Rule metadata comes from the same schema shipped to consumers.
use serde::{Deserialize, Serialize};
use serde_json::Value;

const RULES: &str = include_str!("../schemas/rules-1.0.schema.json");

/// Look up a bundled, self-contained JSON Schema by its CLI name.
pub fn schema(name: &str) -> Option<&'static str> {
    Some(match name {
        "trace" => include_str!("../schemas/trace-1.0.schema.json"),
        "rules" => RULES,
        "regression" => include_str!("../schemas/regression-1.0.schema.json"),
        "report" => include_str!("../schemas/report-1.0.schema.json"),
        "comparison" => include_str!("../schemas/comparison-1.0.schema.json"),
        "batch-report" => include_str!("../schemas/batch-report-1.0.schema.json"),
        "jsonl-record" => include_str!("../schemas/jsonl-record-1.0.schema.json"),
        "execution-error" => include_str!("../schemas/execution-error-1.0.schema.json"),
        _ => return None,
    })
}

/// Metadata for one built-in rule.
#[derive(Debug, Serialize)]
pub struct RuleInfo {
    /// Stable rule identifier.
    pub name: String,
    /// Behaviour and applicable constraints.
    pub description: String,
    /// JSON Schema for the parameter mapping, including paired keys.
    pub parameters: Value,
    /// Mandatory parameter names.
    pub required: Vec<String>,
    /// Example complete rule entry.
    pub example: Value,
    /// Possible machine-readable outcomes.
    pub diagnostic_codes: Vec<String>,
}

#[derive(Deserialize)]
struct Entry {
    required: [String; 1],
    description: String,
    properties: Value,
    examples: [Value; 1],
    #[serde(rename = "x-diagnostic-codes")]
    codes: Vec<String>,
}

/// List all rules in the order used by the bundled examples.
pub fn rules() -> serde_json::Result<Vec<RuleInfo>> {
    let mut doc: Value = serde_json::from_str(RULES)?;
    let entries: Vec<Entry> =
        serde_json::from_value(doc["properties"]["rules"]["items"]["oneOf"].take())?;
    entries
        .into_iter()
        .map(|mut entry| {
            let [name] = entry.required;
            let [example] = entry.examples;
            let params = entry.properties[&name].take();
            Ok(RuleInfo {
                name,
                description: entry.description,
                required: serde_json::from_value(params["required"].clone())?,
                parameters: params,
                example,
                diagnostic_codes: entry.codes,
            })
        })
        .collect()
}

/// Machine-readable evaluator capabilities. Decimal strings preserve numeric
/// bounds for consumers whose default numeric type is binary64.
pub fn capabilities() -> Result<Value, serde_json::Error> {
    Ok(serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "trace_versions": [crate::VERSION],
        "policy_versions": ["1.0"],
        "builtin_rules": rules()?.len(),
        "strict_validation": true,
        "offline": true,
        "schemas": ["trace", "rules", "regression", "report", "comparison",
                    "batch-report", "execution-error", "jsonl-record"],
        "numeric_limits": {
            "minimum_integer": i64::MIN.to_string(),
            "maximum_integer": u64::MAX.to_string(),
            "maximum_safe_float_integer": crate::numbers::MAX_SAFE_FLOAT_INTEGER.to_string()
        }
    }))
}
