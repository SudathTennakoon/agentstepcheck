# AgentStepCheck

**Test every step your AI agent takes.**

AgentStepCheck 0.2.0 is a Rust library for deterministic tests of recorded agent behaviour. Use it to catch a double refund, a booking made before a search, a failed test run, or an unexpected increase in token usage.

Evaluation runs locally with no model, API keys, network access, database, or async runtime. The core depends on `serde`, `serde_json` and `thiserror`.

## Command line

The [AgentStepCheck CLI](crates/agentstepcheck-cli/README.md) runs all 22 rules from a YAML file. From the repository root, try the [complete rule set](crates/agentstepcheck-cli/examples/rules.yaml) and the bundled passing trace.

```sh
cargo run --locked -p agentstepcheck-cli -- check crates/agentstepcheck-cli/examples/pass.json --rules crates/agentstepcheck-cli/examples/rules.yaml --format json
```

Install the local binary with `cargo install --locked --path crates/agentstepcheck-cli`. With Cargo’s bin directory on PATH, run the following in a directory containing your trace.

```sh
agentstepcheck init
agentstepcheck validate trace.json
agentstepcheck check trace.json --rules rules.yaml
agentstepcheck check traces/ --rules rules.yaml --format json
```

`init` creates a starter file without overwriting existing rules. Edit its tool names and limits to fit the agent. A minimal file looks like this.

```yaml
version: "1.0"
rules:
  - called: { tool: get_order }
  - approved: { tool: refund }
  - no_failed_calls: {}
  - max_tokens: { limit: 5000 }
```

Exit code 0 means success, 1 means violations or insufficient evidence, and 2 means invalid input, configuration or execution errors. The CLI’s Clap and YAML dependencies are separate from the core library.

## Run the Rust examples

From the repository root with current stable Rust and Cargo installed, run

```sh
cargo build --workspace
cargo test --workspace --all-features
cargo run --example refund
cargo run --example audit
cargo doc --workspace --no-deps --open
```

The `refund` example reads a customer support trace. The `audit` example compares two orders and shows why a refund can exceed its own order total even with approval. Its second trace intentionally reports one violation. The six scenarios in `crates/agentstepcheck/tests/fixtures/` each have a passing and a failing recording.

## Use it in another crate

For local development, point a dev dependency at the library. Adjust this relative path to match your directory layout.

```toml
[dev-dependencies]
agentstepcheck = { path = "../agentstepcheck/crates/agentstepcheck" }
```

Use a regular dependency for a reporting application. This checkout does not require a published crate.

### Test a trace

```rust
use agentstepcheck::Trace;

#[test]
fn refund_is_checked_once() -> Result<(), agentstepcheck::Error> {
    let trace = Trace::from_json(r#"{
        "version": "1.0",
        "agent": "support",
        "events": [
            {"type":"tool_call","id":"a","tool":"get_order","args":{"order_id":"42"},"success":true},
            {"type":"tool_call","id":"b","tool":"refund","args":{"order_id":"42"},"success":true}
        ],
        "usage": {"input_tokens":500,"output_tokens":200}
    }"#)?;
    trace.assert_before("get_order", "refund");
    trace.assert_call_count("refund", 1);
    trace.assert_argument("refund", "/order_id", "42");
    trace.assert_unique_by("refund", "/order_id");
    trace.assert_no_failed_calls();
    trace.assert_max_tokens(1000);
    Ok(())
}
```

Use `Trace::from_file(path)` for a UTF-8 JSON recording, or build a trace with `Trace::new(vec![Event::ToolCall(call)])`. All three paths validate the events. Use `trace.to_json()?` to export the full recording, including sensitive data.

### Check a refund against its own order

The limit for one order must never come from a different order. Use `Flow::by` to identify related calls, even if several lookups happen before the first refund.

```rust
use agentstepcheck::{Comparison, Flow, Rule, Trace};

fn audit(trace: &Trace) -> Result<bool, agentstepcheck::Error> {
    let amount = Flow::new("get_order", "/amount_cents", "refund", "/amount_cents")
        .by("/order_id", "/order_id");

    let report = trace.evaluate(&[
        Rule::CompareResult(amount, Comparison::Le),
        Rule::Approved("refund"),
        Rule::UniqueByFields("refund", &["/order_id", "/reason"]),
        Rule::NoLoops { repetitions: 3, max_period: 4 },
    ])?;
    Ok(report.passed())
}
```

Here, `Le` means the target refund amount must be less than or equal to the latest successful lookup’s result for that order. To check a value copied between calls, use `trace.assert_result_from(Flow::new("search_customer", "/customer_id", "send_email", "/customer_id"))`. Use `assert_argument_from` when both values are arguments.

### Collect every outcome

```rust
use agentstepcheck::{Rule, Trace};

fn check_recording(trace: &Trace) -> Result<bool, Box<dyn std::error::Error>> {
    let report = trace.evaluate(&[
        Rule::Called("get_order"),
        Rule::NeverCalled("delete_customer"),
        Rule::MaxCostMicros(20_000),
    ])?;
    println!("{}", report.to_json()?);
    Ok(report.passed())
}
```

Use `trace.check(&rule)` for one outcome. Invalid input or configuration returns an error. Valid rules yield `Passed`, `Failed` or `InsufficientEvidence`. Both failures and insufficient evidence block a passing report. Assertions panic at the test call site on either outcome or a configuration error.

Reports include the agent, event count, ordered outcomes and summary counts. Each outcome has a rule name, status, stable code, message, event ID when applicable, expected value and actual value. Use `println!("{report}")` for text. JSON statuses use snake case and codes use the Rust `Code` variant spelling.

**Privacy.** Reports and assertion messages hide expected and observed argument values by default. Tool names, pointers, agent labels, event IDs and usage counters remain visible. Keep secrets out of those fields. Only use `trace.evaluate_with(&rules, Redaction::ShowArguments)` for trusted output. This can reveal matching argument values. Source results remain hidden. Protect raw traces, parser errors and debug representations of traces and rules separately.

## JSON schema 1.0

| Field | Meaning |
| --- | --- |
| `version` | Required string `"1.0"`, independent of the crate version |
| `agent` | Optional agent label |
| `events` | Required ordered array, which may be empty |
| `usage` | Optional object containing any of `input_tokens`, `output_tokens`, `cost_micros`, `duration_ms` |

Every event requires a unique nonblank string `id`, a nonblank `tool`, an `args` object and a `type`. Record no arguments as `{}`. A `tool_call` may include a JSON `result`, a boolean `success` and an integer `duration_ms`. An `approval` also requires a nonblank `call_id` and a `decision` of `approved` or `denied`. Only the approval rule interprets these decisions. Approval events never count as tool calls.

All counters are unsigned 64-bit integers. Costs are millionths of a consistent currency unit. Optional metadata may be omitted or null. Unknown schema fields are rejected. The contents of argument and result objects are tool-specific.

## Assertions

| Assertion | Checks |
| --- | --- |
| `assert_called(tool)` | At least one call |
| `assert_never_called(tool)` | No calls to the named tool |
| `assert_call_count(tool, n)` | Exactly n calls to that tool |
| `assert_min_calls(n)`, `assert_max_calls(n)` | Inclusive bounds across all tools |
| `assert_before(a, b)`, `assert_after(a, b)` | Order of first invocations |
| `assert_argument(tool, pointer, value)` | Exact JSON value on every matching call |
| `assert_success(tool)` | At least one matching call, all successful |
| `assert_no_failed_calls()` | Every recorded call succeeded |
| `assert_max_tokens(n)` | Total input and output tokens |
| `assert_max_cost_micros(n)` | Whole-run cost |
| `assert_max_duration_ms(n)` | Whole-run elapsed time |
| `assert_no_duplicate_calls()` | Distinct tool and argument combinations |
| `assert_unique_by(tool, pointer)` | Distinct selected values across matching calls |
| `assert_argument_from(flow)` | Each target argument matches a preceding source argument |
| `assert_result_from(flow)` | Each target argument matches a preceding successful result |
| `assert_compare_argument(flow, op)` | Compare integers from related calls’ arguments |
| `assert_compare_result(flow, op)` | Compare each target integer against a related successful result |
| `assert_approved(tool)` | Exact approval before each attempt |
| `assert_unique_by_fields(tool, fields)` | Distinct tuples of selected arguments |
| `assert_no_loops(repetitions, max_period)` | No consecutive identical blocks reaching the specified repetition count |

All attempts count, even failed ones. Pointers are relative to the argument object, for example `/items/0/sku`. See `docs/rules.md` in the repository for precise missing-data, null and ordering semantics.

## CI

Commit a regression trace and a Rust test that loads it. On a runner with the source checked out and stable Rust installed, add this step to a GitHub Actions job.

```yaml
- name: Test recorded agent behaviour
  run: cargo test --workspace --all-features
```

The included workflow also runs formatting, Clippy, doctests, both examples and documentation builds on Linux, macOS and Windows.

## Scope and roadmap

A recording can only show observed behaviour. AgentStepCheck cannot authorize actions, block tool execution or prove that a trace is complete. Traces are held in memory. Ordering checks do not correlate independent transactions.

Cross-call integer comparisons require an explicit correlation key and operate per target. To catch multiple partial refunds, apply an additional uniqueness rule if appropriate. Aggregating amounts across transactions is outside this version. Rules can be configured through Rust or the CLI’s versioned YAML format.

## Contributing and licence

See `CONTRIBUTING.md` for local checks and fixture guidelines. Licensed under MIT OR Apache-2.0 at your option. Both licence texts are included.
