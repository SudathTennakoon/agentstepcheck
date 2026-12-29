use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const PASS: &str = include_str!("../examples/pass.json");
const FAIL: &str = include_str!("../examples/fail.json");
const RULES: &str = include_str!("../examples/rules.yaml");
const EMPTY: &str = r#"{"version":"1.0","events":[]}"#;

struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "agentstepcheck test {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn put(&self, file: &str, content: &str) {
        fs::write(self.0.join(file), content).unwrap();
    }

    fn run(&self, args: &[&str], code: i32) -> Output {
        let output = Command::new(env!("CARGO_BIN_EXE_agentstepcheck"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
        output
    }

    fn check(&self, trace: &str, rules: &str, code: i32) -> Value {
        self.put("trace.json", trace);
        self.put("rules.yaml", rules);
        let result = self.run(&["check", "trace.json", "--format", "json"], code);
        assert!(result.stderr.is_empty());
        serde_json::from_slice(&result.stdout).unwrap()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn capabilities_are_offline_and_complete() {
    let dir = Sandbox::new();
    let output = dir.run(&["capabilities", "--format", "json"], 0);
    let caps: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(caps, agentstepcheck::catalog::capabilities().unwrap());
    assert_eq!(caps["version"], env!("CARGO_PKG_VERSION"));
    for name in caps["schemas"].as_array().unwrap() {
        let key = name.as_str().unwrap();
        let output = dir.run(&["schema", key], 0);
        assert_eq!(
            output.stdout,
            agentstepcheck::catalog::schema(key).unwrap().as_bytes()
        );
    }
}

#[test]
fn invalid_numbers_in_a_batch_take_precedence_and_stay_private() {
    let dir = Sandbox::new();
    dir.put(
        "rules.yaml",
        "version: '1.0'\nrules:\n  - called: {tool: read}\n",
    );
    dir.put("a.json", EMPTY);
    dir.put("b.json",r#"{"version":"1.0","events":[{"type":"tool_call","id":"e","tool":"read","args":{"private_key":18446744073709551617}}]}"#);
    for format in ["jsonl", "junit", "json", "text"] {
        let out = dir.run(&["check", ".", "--format", format], 2);
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(!text.contains("private_key") && !text.contains("18446744073709551617"));
        if format == "jsonl" {
            let last: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
            assert_eq!(last["invalid"], 1);
            assert_eq!(last["summary"]["failed"], 1);
        }
    }
}

#[test]
fn strict_otlp_rejects_embedded_duplicates_before_creating_output() {
    let dir = Sandbox::new();
    let mut doc: Value = serde_json::from_str(OTLP).unwrap();
    doc["resourceSpans"][0]["scopeSpans"][0]["spans"][0]["attributes"][2]["value"]["stringValue"] =
        json!(r#"{"private_key":0,"private_key":1}"#);
    dir.put("input", &doc.to_string());
    let result = dir.run(&["import-otlp", "input", "--strict", "-o", "out"], 2);
    assert!(!dir.0.join("out").exists());
    assert!(
        !String::from_utf8(result.stderr)
            .unwrap()
            .contains("private_key")
    );
}

#[test]
fn oversized_numbers_fail_as_input_errors_without_disclosing_evidence() {
    let dir = Sandbox::new();
    dir.put(
        "rules.yaml",
        "version: '1.0'\nrules:\n  - no_duplicate_calls: {}\n",
    );
    dir.put(
        "trace.json",
        r#"{"version":"1.0","events":[
        {"type":"tool_call","id":"a","tool":"lookup","args":{"private":18446744073709551616}},
        {"type":"tool_call","id":"b","tool":"lookup","args":{"private":18446744073709551617}}
    ]}"#,
    );
    for action in ["validate", "check"] {
        let output = dir.run(
            &[action, "trace.json", "--strict", "--error-format", "json"],
            2,
        );
        assert!(output.stdout.is_empty());
        let err: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(err["error"]["code"], "InvalidTrace");
        assert_eq!(err["error"]["reason"], "IntegerOutOfRange");
        let message = err["error"]["message"].as_str().unwrap();
        assert!(message.contains("integer range"));
        assert!(!message.contains("private") && !message.contains("1844674407370955161"));
    }
}

#[test]
fn command_help_version_and_usage_errors() {
    let dir = Sandbox::new();
    let help = dir.run(&["--help"], 0);
    let text = String::from_utf8(help.stdout).unwrap();
    for word in ["check", "validate", "init", "Exit codes"] {
        assert!(text.contains(word));
    }
    let version = dir.run(&["--version"], 0);
    assert!(
        String::from_utf8(version.stdout)
            .unwrap()
            .contains(env!("CARGO_PKG_VERSION"))
    );
    for args in [
        &[][..],
        &["check"],
        &["validate"],
        &["unknown"],
        &["check", "x", "--format", "xml"],
    ] {
        assert!(!dir.run(args, 2).stderr.is_empty());
    }
}

#[test]
fn init_generates_working_rules_and_cannot_overwrite() {
    let dir = Sandbox::new();
    dir.run(&["init"], 0);
    let path = dir.0.join("rules.yaml");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        include_str!("../rules.yaml")
    );
    dir.put("trace.json", PASS);
    let text = String::from_utf8(dir.run(&["check", "trace.json"], 0).stdout).unwrap();
    assert!(text.contains("Passed: 6"));
    dir.put("rules.yaml", "keep me");
    dir.run(&["init"], 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), "keep me");
}

#[test]
fn validate_only_checks_the_schema() {
    let dir = Sandbox::new();
    dir.put("trace.json", FAIL);
    let out = dir.run(&["validate", "trace.json", "--format", "json"], 0);
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        doc,
        json!({"path":"trace.json","version":"1.0","valid":true,"events":5})
    );
    let text = dir.run(&["validate", "trace.json"], 0);
    assert!(
        String::from_utf8(text.stdout)
            .unwrap()
            .contains("Valid trace")
    );
    for input in [
        "{".into(),
        EMPTY.replace("1.0", "9.0"),
        PASS.replace("\"id\": \"pay\"", "\"id\": \"lookup\""),
    ] {
        dir.put("broken.json", &input);
        let output = dir.run(&["validate", "broken.json"], 2);
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("broken.json")
        );
    }
    dir.run(&["validate", "absent.json"], 2);
}

#[test]
fn all_rules_match_the_yaml_order_and_the_core_outcomes() {
    let dir = Sandbox::new();
    let passed = dir.check(PASS, RULES, 0);
    let expected = [
        "called",
        "never_called",
        "call_count",
        "max_calls",
        "min_calls",
        "before",
        "after",
        "argument",
        "success",
        "no_failed_calls",
        "max_tokens",
        "max_cost_micros",
        "max_duration_ms",
        "no_duplicate_calls",
        "unique_by",
        "argument_from",
        "result_from",
        "compare_argument",
        "compare_result",
        "approved",
        "unique_by_fields",
        "no_loops",
    ];
    let outcomes = passed["outcomes"].as_array().unwrap();
    assert_eq!(
        outcomes
            .iter()
            .map(|o| o["rule"].as_str().unwrap())
            .collect::<Vec<_>>(),
        expected
    );
    assert!(outcomes.iter().all(|o| o["status"] == "passed"));
    assert_eq!(passed["passed"], true);
    assert_eq!(
        passed["summary"],
        json!({"passed":22,"failed":0,"insufficient_evidence":0})
    );
    let failed = dir.check(FAIL, RULES, 1);
    assert_eq!(failed["passed"], false);
    assert_eq!(
        failed["summary"],
        json!({"passed":6,"failed":16,"insufficient_evidence":0})
    );
    for (i, code) in [
        (2, "CallCount"),
        (3, "CallCount"),
        (7, "ArgumentMismatch"),
        (8, "CallFailed"),
        (9, "CallFailed"),
        (10, "BudgetExceeded"),
        (11, "BudgetExceeded"),
        (12, "BudgetExceeded"),
        (13, "DuplicateCall"),
        (14, "DuplicateValue"),
        (16, "PropagationMismatch"),
        (17, "ComparisonFailed"),
        (18, "ComparisonFailed"),
        (19, "ApprovalMismatch"),
        (20, "DuplicateAction"),
        (21, "LoopDetected"),
    ] {
        assert_eq!(failed["outcomes"][i]["code"], code);
    }
    assert_eq!(failed["outcomes"][21]["event_id"], "retry-2");
}

#[test]
fn presence_order_minimum_and_argument_propagation_failures() {
    let dir = Sandbox::new();
    let rules = r#"version: "1.0"
rules:
  - called: {tool: missing}
  - never_called: {tool: refund}
  - min_calls: {limit: 3}
  - before: {first: refund, second: get_order}
  - after: {first: get_order, second: refund}
  - argument_from: {source: get_order, source_field: /order_id, target: refund, target_field: /customer_id}
"#;
    let report = dir.check(PASS, rules, 1);
    assert_eq!(report["summary"]["failed"], 6);
    for (i, code) in [
        "NotCalled",
        "ForbiddenCall",
        "CallCount",
        "WrongOrder",
        "WrongOrder",
        "PropagationMismatch",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(report["outcomes"][i]["code"], code);
    }
}

#[test]
fn insufficient_evidence_alone_is_exit_one() {
    let dir = Sandbox::new();
    let report = dir.check(
        EMPTY,
        "version: '1.0'\nrules:\n  - max_tokens: {limit: 1}",
        1,
    );
    assert_eq!(
        report["summary"],
        json!({"passed":0,"failed":0,"insufficient_evidence":1})
    );
    assert_eq!(report["outcomes"][0]["status"], "insufficient_evidence");
    assert_eq!(report["passed"], false);
}

#[test]
fn values_are_redacted_by_default_and_results_stay_hidden() {
    let dir = Sandbox::new();
    let redacted = dir.check(FAIL, RULES, 1);
    let text = String::from_utf8(dir.run(&["check", "trace.json"], 1).stdout).unwrap();
    for output in [redacted.to_string(), text] {
        assert!(output.contains("[REDACTED]"));
        for secret in ["C-42", "C-007", "ORD-123", "USD", "EUR", "7200"] {
            assert!(!output.contains(secret));
        }
    }
    let detailed = dir.run(
        &[
            "check",
            "trace.json",
            "--show-arguments",
            "--format",
            "json",
        ],
        1,
    );
    let value: Value = serde_json::from_slice(&detailed.stdout).unwrap();
    assert_eq!(value["outcomes"][7]["actual"], "EUR");
    assert_eq!(value["outcomes"][7]["expected"], "USD");
    assert_eq!(value["outcomes"][16]["expected"], "[REDACTED]");
    assert!(!value.to_string().contains("C-42"));
}

#[test]
fn batch_is_sorted_deterministic_nonrecursive_and_uses_error_precedence() {
    let dir = Sandbox::new();
    let folder = dir.0.join("traces");
    fs::create_dir(&folder).unwrap();
    fs::create_dir(folder.join("nested")).unwrap();
    dir.put("custom rules.yml", RULES);
    dir.put("traces/nested/ignored.json", "{");
    dir.put("traces/ignored.txt", "{");
    let args = [
        "check",
        "traces",
        "--rules",
        "custom rules.yml",
        "--format",
        "json",
    ];
    dir.run(&args, 2);
    dir.put("traces/z.JSON", PASS);
    dir.run(&args, 0);
    dir.put("traces/a.json", FAIL);
    let mixed = dir.run(&args, 1);
    assert_eq!(mixed.stdout, dir.run(&args, 1).stdout);
    let report: Value = serde_json::from_slice(&mixed.stdout).unwrap();
    assert_eq!(report["reports"].as_array().unwrap().len(), 2);
    assert_eq!(report["reports"][0]["passed"], false);
    assert!(
        report["reports"][0]["path"]
            .as_str()
            .unwrap()
            .ends_with("a.json")
    );
    assert_eq!(report["reports"][1]["passed"], true);
    assert_eq!(
        report["summary"],
        json!({"passed":28,"failed":16,"insufficient_evidence":0})
    );
    dir.put("traces/bad.json", "{");
    let output = dir.run(&args, 2);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["errors"].as_array().unwrap().len(), 1);
    assert_eq!(report["reports"].as_array().unwrap().len(), 2);
    assert!(
        report["errors"][0]["path"]
            .as_str()
            .unwrap()
            .ends_with("bad.json")
    );
    let text = dir.run(&["check", "traces", "-r", "custom rules.yml"], 2);
    assert!(
        String::from_utf8(text.stdout)
            .unwrap()
            .contains("Invalid files: 1")
    );
}

#[test]
fn yaml_keeps_json_types_pointers_and_large_integers() {
    let dir = Sandbox::new();
    let trace = r#"{"version":"1.0","events":[{"type":"tool_call","id":"a","tool":"a","args":{"x/y":[null,true,"001",42,{"v":99}],"enabled":"on"}}],"usage":{"cost_micros":18446744073709551615}}"#;
    let rules = r#"version: "1.0"
rules:
  - argument: {tool: a, field: /x~1y/0, expected: null}
  - argument: {tool: a, field: /x~1y/1, expected: true}
  - argument: {tool: a, field: /x~1y/2, expected: "001"}
  - argument: {tool: a, field: /x~1y/3, expected: 42}
  - argument: {tool: a, field: /x~1y/4, expected: {v: 99}}
  - argument: {tool: a, field: /enabled, expected: on}
  - max_cost_micros: {limit: 18446744073709551615}
"#;
    let report = dir.check(trace, rules, 0);
    assert_eq!(report["summary"]["passed"], 7);
}

#[test]
fn missing_and_malformed_inputs_are_execution_errors() {
    let dir = Sandbox::new();
    dir.put("trace.json", PASS);
    dir.run(&["check", "trace.json"], 2);
    dir.put("rules.yaml", RULES);
    dir.run(&["check", "missing.json"], 2);
    dir.put("trace.json",r#"{"version":"1.0","events":[{"type":"tool_call","id":"a","tool":"a","success":"private-value","args":{}}]}"#);
    let bad = dir.run(&["check", "trace.json"], 2);
    assert!(
        !String::from_utf8(bad.stderr)
            .unwrap()
            .contains("private-value")
    );
    for invalid in [
        "version: 1.0\nrules: [{called: {tool: x}}]",
        "version: '1.0'\nrules: []",
        "version: '1.0'\nrules: [{unknown: {}}]",
        "version: '1.0'\nrules: [{called: {tool: a, tool: b}}]",
        "version: '1.0'\nrules: [{max_calls: {limit: private-value}}]",
        "version: '1.0'\nrules: [{no_loops: {repetitions: 1, max_period: 2}}]",
        "version: '1.0'\nrules: [{unique_by: {tool: x, field: nope}}]",
        "version: '1.0'\nrules: [{argument: {tool: x, field: /a, expected: private-value}",
    ] {
        dir.put("trace.json", PASS);
        dir.put("rules.yaml", invalid);
        let result = dir.run(&["check", "trace.json"], 2);
        let error = String::from_utf8(result.stderr).unwrap();
        assert!(
            !error.is_empty() && !error.contains("private-value"),
            "{error}"
        );
    }
}

#[test]
fn compare_examples_yield_consistent_reports_and_exit_codes() {
    let dir = Sandbox::new();
    dir.put("a.json", PASS);
    dir.put("b.json", FAIL);
    dir.put(
        "regression.yaml",
        include_str!("../examples/regression.yaml"),
    );
    let run = |candidate, format, exit| {
        dir.run(
            &[
                "compare",
                "a.json",
                candidate,
                "--config",
                "regression.yaml",
                "--format",
                format,
            ],
            exit,
        )
    };
    let pass: Value = serde_json::from_slice(&run("a.json", "json", 0).stdout).unwrap();
    assert_eq!(pass["passed"], true);
    assert_eq!(pass["summary"]["passed"], 6);
    let result = run("b.json", "json", 1);
    let json: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(result.stderr.is_empty());
    assert_eq!(
        json["summary"],
        json!({"passed":2, "failed":4, "insufficient_evidence":0})
    );
    assert_eq!(json["new_failures"], json!(["refund"]));
    assert_eq!(json["tokens"]["delta"], 4800);
    assert_eq!(json["calls"]["delta"], 2);
    let xml = String::from_utf8(run("b.json", "junit", 1).stdout).unwrap();
    assert!(xml.contains(r#"<testsuites tests="6" failures="4" errors="0">"#));
    let text = String::from_utf8(run("b.json", "text", 1).stdout).unwrap();
    assert!(text.contains("delta 4800"));
    for s in [xml, text, json.to_string()] {
        assert!(!s.contains("ORD-123") && !s.contains("C-007"));
        assert!(s.contains("NewFailure"));
    }
}

#[test]
fn compare_defaults_and_partial_policies_do_not_silently_drop_checks() {
    let dir = Sandbox::new();
    dir.put("a", EMPTY);
    dir.put("b", PASS);
    dir.run(&["compare", "a", "a"], 0);
    let result = dir.run(&["compare", "a", "b"], 1);
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .contains("NewTool")
    );
    dir.put("p", "version: '1.0'\nregression: {max_tokens_increase: 0}");
    let result = dir.run(&["compare", "a", "b", "-c", "p", "--format", "json"], 1);
    let doc: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        doc["summary"],
        json!({"passed":1,"failed":1,"insufficient_evidence":1})
    );
    dir.put("p", "version: '1.0'\nregression: {deny_new_tools: false}");
    dir.run(&["compare", "a", "b", "-c", "p"], 0);
}

#[test]
fn compare_rejects_bad_inputs_and_strictly_validates_policies() {
    let dir = Sandbox::new();
    dir.put("a", PASS);
    dir.put("b", "{");
    for args in [
        &["compare", "a", "b"][..],
        &["compare", "b", "a"],
        &["compare", "a", "missing"],
        &["compare", "a", "a", "-c", "missing"],
    ] {
        assert!(dir.run(args, 2).stdout.is_empty());
    }
    for source in [
        "version: 1.0\nregression: {max_calls_increase: 1}",
        "version: '2.0'\nregression: {max_calls_increase: 1}",
        "version: '1.0'\nregression: {}",
        "version: '1.0'\nregression: {deny_new_tools: true}\nextra: true",
        "version: '1.0'\nregression: {max_calls_increase: 1, max_calls_increase: 2}",
        "version: '1.0'\nregression: {max_calls_increase: null}",
        "version: '1.0'\nregression: {max_calls_increase: -1}",
        "version: '1.0'\nregression: {max_tokens_increase: 2.5}",
        "version: '1.0'\nregression: {max_calls_increase: '42'}",
        "version: '1.0'\nregression: {max_calls_increase: private-value}",
        "version: '1.0'\nregression: {private-value: 1}",
        "version: '1.0'\nregression: {deny_new_tools: 'false'}",
        "version: '1.0'\nregression: {deny_new_tools: false, deny_new_failures: false}",
        RULES,
    ] {
        dir.put("p", source);
        let result = dir.run(&["compare", "a", "a", "-c", "p"], 2);
        assert!(result.stdout.is_empty());
        assert!(
            !String::from_utf8(result.stderr)
                .unwrap()
                .contains("private-value")
        );
    }
}

#[test]
fn check_junit_handles_invalid_files_and_distinct_duplicate_rules() {
    let dir = Sandbox::new();
    dir.put("a&b.json", EMPTY);
    dir.put("bad.json", "{");
    dir.put("rules.yaml", "version: '1.0'\nrules:\n - max_calls: {limit: 0}\n - max_calls: {limit: 1}\n - max_tokens: {limit: 10}");
    let xml = String::from_utf8(dir.run(&["check", ".", "--format", "junit"], 2).stdout).unwrap();
    assert!(xml.contains(r#"<testsuites tests="4" failures="1" errors="1">"#));
    for part in [
        "a&amp;b.json",
        "bad.json",
        "1 max_calls",
        "2 max_calls",
        "MissingUsage",
        "InvalidTrace",
    ] {
        assert!(xml.contains(part), "{xml}");
    }
    dir.run(&["validate", "a&b.json", "--format", "junit"], 2);
}

#[test]
fn check_redaction_requires_explicit_visibility_and_supports_multiple_paths() {
    let dir = Sandbox::new();
    dir.put("t", FAIL);
    dir.put(
        "rules.yaml",
        "version: '1.0'\nrules: [{no_duplicate_calls: {}}]",
    );
    dir.run(&["check", "t", "--redact", "/customer_id"], 2);
    dir.run(&["check", "t", "--show-arguments", "--redact", "bad"], 2);
    for format in ["text", "json", "junit"] {
        let r = dir.run(
            &[
                "check",
                "t",
                "--show-arguments",
                "--redact",
                "/customer_id",
                "--redact",
                "/payment",
                "--format",
                format,
            ],
            1,
        );
        let text = String::from_utf8(r.stdout).unwrap();
        assert!(text.contains("[REDACTED]") && text.contains("ORD-123"));
        assert!(!text.contains("C-007") && !text.contains("7200") && !text.contains("EUR"));
    }
}

const OTLP: &str = include_str!("../examples/otlp/refund.json");
const OTLP_RULES: &str = include_str!("../examples/otlp/rules.yaml");

#[test]
fn import_otlp_creates_a_native_recording_for_check_and_compare() {
    let dir = Sandbox::new();
    dir.put("export.json", OTLP);
    dir.put("rules.yaml", OTLP_RULES);
    let result = dir.run(&["import-otlp", "export.json", "--output", "run.json"], 0);
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(text.contains("2 tool calls"));
    assert!(!text.contains("A-42"));
    assert!(result.stderr.is_empty());
    let file = dir.0.join("run.json");
    let trace = agentstepcheck::Trace::from_file(&file).unwrap();
    assert_eq!(trace.calls().next().unwrap().tool, "get_order");
    dir.run(&["validate", "run.json"], 0);
    let checked = dir.run(&["check", "run.json", "--format", "json"], 0);
    let report: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(report["summary"]["passed"], 3);
    dir.run(&["compare", "run.json", "run.json"], 0);
    dir.put("bad.json", &OTLP.replace("500", "700"));
    dir.run(
        &[
            "import-otlp",
            "bad.json",
            "-o",
            "other.json",
            "--trace-id",
            "1234567890ABCDEF1234567890ABCDEF",
        ],
        0,
    );
    let failed = dir.run(&["check", "other.json", "--format", "junit"], 1);
    let xml = String::from_utf8(failed.stdout).unwrap();
    assert!(xml.contains("ComparisonFailed"));
    assert!(!xml.contains("A-42") && !xml.contains("700"));
}

#[test]
fn import_otlp_never_overwrites_or_echoes_bad_payloads() {
    let dir = Sandbox::new();
    dir.put("in", OTLP);
    dir.put("out", "keep");
    dir.run(&["import-otlp", "in", "-o", "out"], 2);
    assert_eq!(fs::read_to_string(dir.0.join("out")).unwrap(), "keep");
    dir.run(&["import-otlp", "in", "-o", "in"], 2);
    assert_eq!(fs::read_to_string(dir.0.join("in")).unwrap(), OTLP);
    dir.run(
        &["import-otlp", "in", "-o", "missing", "--trace-id", "bad"],
        2,
    );
    for invalid in [
        OTLP.replace("stringValue", "private-value"),
        OTLP.replace("\"code\": 1", "\"code\": \"private-value\""),
        EMPTY.to_owned(),
    ] {
        dir.put("in", &invalid);
        let result = dir.run(&["import-otlp", "in", "-o", "missing"], 2);
        assert!(result.stdout.is_empty());
        let err = String::from_utf8(result.stderr).unwrap();
        assert!(!err.contains("private-value") && !err.contains("A-42"));
        assert!(!dir.0.join("missing").exists());
    }
}

#[cfg(feature = "rig")]
const RIG: &str = include_str!("../examples/rig/quote.json");

#[cfg(feature = "rig")]
#[test]
fn rig_recording_round_trips_through_the_native_cli_commands() {
    let dir = Sandbox::new();
    dir.put("quote.json", RIG);
    dir.put("rules.yaml", include_str!("../examples/rig/rules.yaml"));
    let result = dir.run(&["import-rig", "quote.json", "--output", "run.json"], 0);
    assert!(result.stderr.is_empty());
    let summary = String::from_utf8(result.stdout).unwrap();
    assert!(summary.contains("Imported 1 tool call into run.json"));
    assert!(!summary.contains("quantity") && !summary.contains("total_cents"));
    let file = dir.0.join("run.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o077, 0);
    }
    let trace = agentstepcheck::Trace::from_file(file).unwrap();
    let call = trace.calls().next().unwrap();
    assert_eq!(call.args, json!({"quantity": 2}));
    assert_eq!(call.result, Some(json!({"total_cents":500})));
    dir.run(&["validate", "run.json"], 0);
    let output = dir.run(&["check", "run.json", "--format", "json"], 0);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["passed"], 3);

    let mut changed: Value = serde_json::from_str(RIG).unwrap();
    changed[0]["kind"]["name"] = json!("new_tool");
    changed[0]["kind"]["args"] = json!(r#"{"key":"private-arg"}"#);
    dir.put("candidate", &changed.to_string());
    dir.run(&["import-rig", "candidate", "-o", "other.json"], 0);
    let output = dir.run(
        &["compare", "run.json", "other.json", "--format", "junit"],
        1,
    );
    let xml = String::from_utf8(output.stdout).unwrap();
    assert!(xml.contains("<failure"));
    assert!(!xml.contains("private-arg") && !xml.contains("total_cents"));
}

#[cfg(feature = "rig")]
#[test]
fn rig_import_requires_new_output_and_omits_raw_values_on_error() {
    let dir = Sandbox::new();
    dir.put("in", RIG);
    dir.put("out", "original");
    dir.run(&["import-rig", "in"], 2);
    dir.run(&["import-rig", "in", "-o", "out"], 2);
    dir.run(&["import-rig", "in", "-o", "in"], 2);
    assert_eq!(fs::read_to_string(dir.0.join("out")).unwrap(), "original");
    assert_eq!(fs::read_to_string(dir.0.join("in")).unwrap(), RIG);
    for invalid in [
        RIG.replace("success", "private-value"),
        RIG.replace(r#"{\"quantity\":2}"#, "private-value"),
        EMPTY.into(),
        "[]".into(),
    ] {
        dir.put("in", &invalid);
        let output = dir.run(&["import-rig", "in", "-o", "new"], 2);
        assert!(output.stdout.is_empty());
        let message = String::from_utf8(output.stderr).unwrap();
        assert!(!message.contains("private-value") && !message.contains("total_cents"));
        assert!(!dir.0.join("new").exists());
    }
}

#[cfg(not(feature = "rig"))]
#[test]
fn default_cli_omits_rig_command() {
    let dir = Sandbox::new();
    let output = dir.run(&["--help"], 0);
    assert!(
        !String::from_utf8(output.stdout)
            .unwrap()
            .contains("import-rig")
    );
    dir.run(&["import-rig", "in", "-o", "out"], 2);
}

#[test]
fn validate_rules_without_trace() {
    let dir = Sandbox::new();
    dir.put("rules", RULES);
    let output = dir.run(
        &[
            "validate-rules",
            "rules",
            "--format",
            "json",
            "--max-rules",
            "22",
        ],
        0,
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["rules"],
        22
    );
    dir.run(&["validate-rules", "rules", "--max-rules", "21"], 2);
    dir.run(&["validate-rules", "rules", "--max-depth", "1"], 2);
}
#[test]
fn semantic_validation_includes_position() {
    let dir = Sandbox::new();
    for spec in [
        "unique_by: {tool: x, field: bad}",
        "before: {first: a, second: a}",
        "no_loops: {repetitions: 1, max_period: 2}",
        "called: {tool: '  '}",
    ] {
        dir.put(
            "rules",
            &format!("version: '1.0'\nrules:\n - no_failed_calls: {{}}\n - {spec}"),
        );
        let output = dir.run(&["validate-rules", "rules"], 2);
        assert!(String::from_utf8_lossy(&output.stderr).contains("rule 2"));
    }
}
#[test]
fn validate_regression_without_traces() {
    let dir = Sandbox::new();
    dir.put("config", include_str!("../examples/regression.yaml"));
    dir.run(&["validate-config", "config", "--format", "json"], 0);
    dir.put(
        "config",
        "version: '1.0'\nregression: {deny_new_tools: false, deny_new_failures: false}",
    );
    dir.run(&["validate-config", "config"], 2);
}
#[test]
fn limited_validation() {
    let dir = Sandbox::new();
    dir.put("trace", PASS);
    for (option, n) in [
        ("--max-events", "2"),
        ("--max-depth", "1"),
        ("--max-input-bytes", "8"),
    ] {
        dir.run(&["validate", "trace", option, n], 2);
    }
    dir.run(&["validate", "trace", "--max-events", "3", "--strict"], 0);
}
#[test]
fn strict_applies_to_both_comparison_inputs() {
    let dir = Sandbox::new();
    dir.put("good", EMPTY);
    dir.put("bad",r#"{"version":"1.0","events":[{"type":"tool_call","id":"a","tool":"a","args":{"x":1,"x":2}}]}"#);
    dir.run(&["validate", "bad"], 0);
    dir.run(&["compare", "good", "bad", "--strict"], 2);
    dir.run(&["compare", "bad", "good", "--strict"], 2);
}

#[test]
fn discovery_works_offline() {
    let dir = Sandbox::new();
    let list = dir.run(&["rules", "--format", "json"], 0);
    let list: Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 22);
    let entry = dir.run(&["explain", "called", "--format", "json"], 0);
    assert_eq!(
        list[0],
        serde_json::from_slice::<Value>(&entry.stdout).unwrap()
    );
    dir.run(&["schema", "trace"], 0);
    dir.run(&["schema", "other"], 2);
    dir.run(&["explain", "other"], 2);
}
#[test]
fn structured_policy_error_on_stderr() {
    let dir = Sandbox::new();
    dir.put("bad", "version: '1.0'\nrules: [{called: {tool: ' '}}]");
    let output = dir.run(&["validate-rules", "bad", "--error-format", "json"], 2);
    assert!(output.stdout.is_empty());
    let value: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(value["error"]["rule_index"], 1);
    assert_eq!(value["error"]["code"], "InvalidPolicy");
}

#[test]
fn json_lines_keeps_sorted_files_and_invalid_precedence() {
    let dir = Sandbox::new();
    dir.put("rules.yaml", RULES);
    dir.put("a.json", FAIL);
    dir.put("b.json", "bad");
    dir.put("c.json", PASS);
    let output = dir.run(&["check", ".", "--format", "jsonl"], 2);
    let lines: Vec<Value> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0]["passed"], false);
    assert!(lines[1]["error"].is_string());
    assert_eq!(lines[2]["passed"], true);
    assert_eq!(lines[3]["checked"], 2);
    assert_eq!(lines[3]["invalid"], 1);
    assert_eq!(lines[3]["summary"]["failed"], 16);
}
#[test]
fn fail_fast_reports_only_processed_files() {
    let dir = Sandbox::new();
    dir.put("rules.yaml", RULES);
    dir.put("a.json", FAIL);
    dir.put("b.json", "bad");
    let output = dir.run(
        &[
            "check",
            ".",
            "--format",
            "json",
            "--fail-fast",
            "--summary-only",
        ],
        1,
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["checked"], 1);
    assert_eq!(result["invalid"], 0);
    assert!(result.get("reports").is_none());
}
#[test]
fn quiet_preserves_exit_codes() {
    let dir = Sandbox::new();
    dir.put("rules.yaml", RULES);
    dir.put("a.json", FAIL);
    for input in ["a.json", "."] {
        assert!(dir.run(&["check", input, "--quiet"], 1).stdout.is_empty());
    }
    assert!(
        dir.run(&["compare", "a.json", "a.json", "--quiet"], 0)
            .stdout
            .is_empty()
    );
}
#[test]
fn output_is_exclusive_and_not_an_extra_input() {
    let dir = Sandbox::new();
    dir.put("rules.yaml", RULES);
    dir.put("a.json", PASS);
    let output = dir.run(&["check", ".", "--format", "json", "-o", "out.json"], 0);
    assert!(output.stdout.is_empty());
    let saved = fs::read(dir.0.join("out.json")).unwrap();
    let result: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(result["reports"].as_array().unwrap().len(), 1);
    dir.run(&["compare", "a.json", "a.json", "-o", "out.json"], 2);
    assert_eq!(fs::read(dir.0.join("out.json")).unwrap(), saved);
}
#[test]
fn recursive_is_explicit() {
    let dir = Sandbox::new();
    dir.put("rules.yaml", RULES);
    dir.put("a.json", PASS);
    fs::create_dir(dir.0.join("nested")).unwrap();
    dir.put("nested/b.json", FAIL);
    dir.run(&["check", "."], 0);
    dir.run(&["check", ".", "--recursive"], 1);
}
#[test]
fn summary_junit_is_rejected() {
    let dir = Sandbox::new();
    dir.put("rules.yaml", RULES);
    dir.put("a.json", PASS);
    dir.run(
        &["check", "a.json", "--format", "junit", "--summary-only"],
        2,
    );
}
#[test]
fn invalid_identifiers_and_versions_never_echo() {
    let dir = Sandbox::new();
    dir.put("rules.yaml", RULES);
    dir.put("v.json", r#"{"version":"secret","events":[]}"#);
    dir.put("d.json",r#"{"version":"1.0","events":[{"type":"tool_call","id":"secret","tool":"a","args":{}},{"type":"tool_call","id":"secret","tool":"b","args":{}}]}"#);
    for format in ["text", "json", "jsonl", "junit"] {
        let output = dir.run(&["check", ".", "--format", format], 2);
        assert!(!String::from_utf8_lossy(&output.stdout).contains("secret"));
    }
    let error = dir.run(&["validate", "v.json", "--error-format", "json"], 2);
    assert!(!String::from_utf8_lossy(&error.stderr).contains("secret"));
}

#[test]
fn adjacent_decimals_fail_approval_but_match_their_yaml_expectation() {
    let dir = Sandbox::new();
    dir.put("rules.yaml", "version: '1.0'\nrules:\n  - approved: {tool: pay}\n  - argument: {tool: pay, field: /n, expected: 9007199254740991.0}\n");
    dir.put("trace.json",r#"{"version":"1.0","events":[
        {"type":"approval","id":"a","call_id":"b","decision":"approved","tool":"pay","args":{"n":9007199254740990.0}},
        {"type":"tool_call","id":"b","tool":"pay","args":{"n":9007199254740991.0}}
    ]}"#);
    for strict in [false, true] {
        let mut args = vec!["check", "trace.json", "--format", "json"];
        if strict {
            args.push("--strict");
        }
        let output = dir.run(&args, 1);
        assert!(output.stderr.is_empty());
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["outcomes"][0]["code"], "ApprovalMismatch");
        assert_eq!(report["outcomes"][1]["code"], "Passed");
        assert!(!report.to_string().contains("900719925474099"));
    }
}
