//! Read versioned YAML policies using the same schema as the bindings.
use agentstepcheck::{RegressionPolicy, policy};
pub use policy::PolicyError as ConfigError;
#[cfg(test)]
use policy::parse_yaml as parse;

pub fn regression(
    input: &str,
    limits: agentstepcheck::Limits,
) -> Result<RegressionPolicy, ConfigError> {
    policy::validate_config(&policy::parse_yaml_with(input, limits)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentstepcheck::Rule;

    fn rejects(input: &str) {
        if let Ok(doc) = parse(input) {
            assert!(
                policy::rules(&doc).is_err(),
                "unexpectedly accepted {input}"
            );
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
        use agentstepcheck::Comparison::*;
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
                let specs = policy::rules(&doc).unwrap();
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
        let err = policy::rules(&doc).err().unwrap().to_string();
        assert!(err.contains("rule 2"));
        assert!(!err.contains("sensitive"));
    }
}
