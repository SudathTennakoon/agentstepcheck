# AgentStepCheck

**Test every step your AI agent takes.**

AgentStepCheck checks recorded AI agent behaviour against 22 deterministic rules and compares new recordings with a baseline. Catch duplicate refunds, missing approvals, new tool failures and budget increases. Evaluation runs locally without a model, API keys, network access, database or async runtime.

## Decimal evidence in 0.7.1

Version 0.7.1 fixes a JSON rounding error that could let a different amount pass an approval check in 0.7.0, even in strict mode. Replay original recordings containing decimals or exponents, especially approval amounts and correlation keys. See the [migration guide](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/migration-0.7.md).

Use integer minor units for exact amounts and strings for identifiers. Integer tokens from −2⁶³ through 2⁶⁴−1 remain exact. Floating-point evidence with magnitude at least 2⁵³ is rejected. See the [numeric contract](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/numeric-precision.md).

The registry commands below target 0.7.1. If your registry does not yet list this version, build the CLI from the repository root with `cargo build --locked -p agentstepcheck-cli` and use `target/debug/agentstepcheck`.

Use `agentstepcheck::catalog::capabilities()` in Rust or `agentstepcheck capabilities --format json` in the CLI to discover numeric limits and all eight schemas offline.

## Offline checks

You can explore all 22 rules offline, validate policies before running a trace and stream batch reports as JSON Lines. Version 1.0 traces and policies, existing CLI exit codes and report formats remain supported.

Install the CLI and try the discovery commands from any directory.

```sh
cargo install agentstepcheck-cli --version 0.7.1 --locked
agentstepcheck capabilities --format json
agentstepcheck rules --format json
agentstepcheck explain approved --format json
agentstepcheck schema trace
```

Run these checks from the [repository root](https://github.com/SudathTennakoon/agentstepcheck) to use the example files.

```sh
agentstepcheck validate-rules examples/agents/deployment/rules.yaml
agentstepcheck validate-config crates/agentstepcheck-cli/examples/regression.yaml
agentstepcheck check examples/agents/deployment/pass.json --rules examples/agents/deployment/rules.yaml --strict --format json --error-format json
```

For coding agents, start with [the workflow guide](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/ai-agents.md), [tested examples](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/agent-cookbook.md) or [llms.txt](https://github.com/SudathTennakoon/agentstepcheck/blob/main/llms.txt). See [production usage](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/production.md), [schemas](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/schemas.md) and [benchmarks](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/performance.md).

The Python and npm packages accept the same YAML policies as the CLI. JavaScript and TypeScript share one npm package with a WebAssembly engine and TypeScript declarations.

## Choose a package

| If you want to… | Package | Version | Quick start |
| --- | --- | --- | --- |
| Write assertions in Rust tests or build a reporting app | [`agentstepcheck`](https://crates.io/crates/agentstepcheck) | **0.7.1** | [Rust library](#rust-library) |
| Check and compare JSON traces from a terminal or CI | [`agentstepcheck-cli`](https://crates.io/crates/agentstepcheck-cli) | **0.7.1** | [Command line](#command-line) |
| Test agent behaviour in Python | [`agentstepcheck` on PyPI](https://pypi.org/project/agentstepcheck/) | **0.7.1** | [Python example](https://github.com/SudathTennakoon/agentstepcheck/blob/main/bindings/README.md#catch-an-unapproved-refund) |
| Check traces in JavaScript or TypeScript | [`agentstepcheck` on npm](https://www.npmjs.com/package/agentstepcheck) | **0.7.1** | [JavaScript and TypeScript examples](https://github.com/SudathTennakoon/agentstepcheck/blob/main/bindings/js/README.md) |

Install only the package you need. The CLI includes the Rust library. The Python and npm packages work independently of the CLI.

## Installation

### Python

Use CPython 3.10 or later. The wheel targets are Windows x64, Linux x86-64 and ARM64, and both Intel and Apple Silicon Macs. Building from source requires stable Rust and a native linker.

```sh
python -m pip install agentstepcheck==0.7.1
```

### JavaScript and TypeScript

For Node.js 20 or later, use ES modules. The npm package includes the compiled engine.

```sh
npm install agentstepcheck@0.7.1
```

### Rust and CLI

With stable Rust and Cargo installed, choose the command for your workflow.

**Rust tests** — run this in the project that will use the library.

```sh
cargo add agentstepcheck@0.7.1 --dev
```

This adds the following entry to `Cargo.toml`. For an application that evaluates traces at runtime, omit `--dev` and use `[dependencies]`.

```toml
[dev-dependencies]
agentstepcheck = "0.7.1"
```

**Command line** — run this from any directory. Make sure Cargo’s bin directory is on your `PATH`.

```sh
cargo install agentstepcheck-cli --version 0.7.1 --locked
agentstepcheck --version
```

The version command prints `agentstepcheck 0.7.1`. The CLI includes OpenTelemetry import. For Rig recordings, add `--features rig` to the install command.

## Example trace

Save this as `trace.json` in your working directory. For the Rust example, use the directory containing your project’s `Cargo.toml`. The agent looks up an order, gets approval and issues one refund.

```json
{
  "version": "1.0",
  "agent": "support",
  "events": [
    {
      "type": "tool_call", "id": "lookup", "tool": "get_order",
      "args": { "order_id": "42" },
      "result": { "amount_cents": 10000 },
      "success": true
    },
    {
      "type": "approval", "id": "approval-1", "call_id": "pay",
      "tool": "refund", "decision": "approved",
      "args": { "order_id": "42", "amount_cents": 5000, "reason": "return" }
    },
    {
      "type": "tool_call", "id": "pay", "tool": "refund",
      "args": { "order_id": "42", "amount_cents": 5000, "reason": "return" },
      "success": true
    }
  ],
  "usage": { "input_tokens": 500, "output_tokens": 200, "cost_micros": 12000 }
}
```

The `"1.0"` in the trace and rule file identifies the data format. It is independent of both crate versions.

## Command line

From the directory containing the [example trace](#example-trace), create a starter rule file, validate the trace structure and check the recorded behaviour.

```sh
agentstepcheck init
agentstepcheck validate trace.json
agentstepcheck check trace.json --rules rules.yaml
```

`init` creates `rules.yaml` and refuses to overwrite an existing file. The starter rules pass all six checks on this trace. To require approval as well, save this separate policy as `refund.yaml`.

```yaml
version: "1.0"
rules:
  - before: { first: get_order, second: refund }
  - call_count: { tool: refund, expected: 1 }
  - approved: { tool: refund }
  - max_tokens: { limit: 1000 }
```

```sh
agentstepcheck check trace.json --rules refund.yaml --format json
```

The JSON summary reports 4 passed, 0 failed and 0 with insufficient evidence. Change only the refund call’s `amount_cents` to `6000` and rerun. The approval still covers `5000`, so the report identifies event `pay` with code `ApprovalMismatch`.

For a directory of recordings, run `agentstepcheck check traces/ --rules refund.yaml --format json`. The CLI checks top-level JSON files in sorted order and reports invalid files alongside the results.

| Exit code | Meaning |
| --- | --- |
| `0` | All checks passed, the trace validated or the file was created |
| `1` | A rule failed or had insufficient evidence |
| `2` | Invalid input, configuration or execution error |

See the [CLI reference](https://crates.io/crates/agentstepcheck-cli) and [YAML example covering all 22 rules](https://github.com/SudathTennakoon/agentstepcheck/blob/main/crates/agentstepcheck-cli/examples/rules.yaml).

## Regression testing

Save [pass.json](https://raw.githubusercontent.com/SudathTennakoon/agentstepcheck/main/crates/agentstepcheck-cli/examples/pass.json), [fail.json](https://raw.githubusercontent.com/SudathTennakoon/agentstepcheck/main/crates/agentstepcheck-cli/examples/fail.json) and [regression.yaml](https://raw.githubusercontent.com/SudathTennakoon/agentstepcheck/main/crates/agentstepcheck-cli/examples/regression.yaml) in the same directory. Run the installed CLI there.

```sh
agentstepcheck compare pass.json fail.json --config regression.yaml --format json
```

The first recording is the baseline. This example deliberately exits with code 1. The candidate uses 4,800 additional tokens, takes 101 ms longer, makes two extra calls and records three failed refunds. The policy allows 100 additional tokens, 100 ms and zero extra calls. The cost increase of one micro and the unchanged tool set pass.

To use the same policy in a Rust test, [add the library](#installation) and place your own `baseline.json` and `candidate.json` in the project root. Both recordings need input and output token counts, cost and duration.

```rust
use agentstepcheck::{RegressionPolicy, Trace};

#[test]
fn refund_regression() -> Result<(), agentstepcheck::Error> {
    let baseline = Trace::from_file("baseline.json")?;
    let candidate = Trace::from_file("candidate.json")?;
    let policy = RegressionPolicy {
        max_tokens_increase: Some(100),
        max_cost_micros_increase: Some(500),
        max_duration_ms_increase: Some(100),
        max_calls_increase: Some(0),
        ..Default::default()
    };
    baseline.assert_no_regressions(&candidate, &policy);
    Ok(())
}
```

For a non-panicking check use `let report = baseline.compare(&candidate, &policy)?;`. Inspect `report.passed()`, `report.tokens.delta`, `report.new_tools` and `report.new_failures`. Both report types support `to_json()`, `to_junit_xml()` and text display.

The default policy rejects new tools and increased failures per tool. Usage thresholds are opt-in. A missing counter needed for a limit gives insufficient evidence. [Comparison semantics](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/regression.md) cover failure counts, missing outcomes and exact integer reporting.

## Rust library

Use the original [example trace](#example-trace) with the approved amount of `5000`. After adding the dev dependency, save this test as `tests/refund.rs`.

```rust
use agentstepcheck::Trace;

#[test]
fn refund_matches_approval() -> Result<(), agentstepcheck::Error> {
    let trace = Trace::from_file("trace.json")?;
    trace.assert_before("get_order", "refund");
    trace.assert_call_count("refund", 1);
    trace.assert_approved("refund");
    trace.assert_max_tokens(1000);
    Ok(())
}
```

```sh
cargo test --test refund
```

These assertions check the same four conditions as `refund.yaml`. For an in-memory recording, use `Trace::from_json(json)` or construct events with `Trace::new(vec![Event::ToolCall(call)])`. All three paths validate the events. Use `trace.to_json()?` to export the full recording, including sensitive data.

See the [Rust API documentation](https://docs.rs/agentstepcheck/latest/agentstepcheck/) for types and method signatures.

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

Use `trace.evaluate_with(&rules, Redaction::HideFields(&["/customer_id", "/payment/card"]))?` to show other arguments while hiding selected fields. Paths are JSON Pointers relative to each argument object. This also masks expected values and nested fields in larger objects. Include every path where sensitive data can appear. Comparison reports never include arguments or results.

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

All attempts count, even failed ones. Pointers are relative to the argument object, for example `/items/0/sku`. See the [rule reference](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/rules.md) for precise missing-data, null and ordering semantics.

## Share a YAML policy

To run the same checks in CI and a Rust test, enable YAML support in your test project.

```sh
cargo add agentstepcheck@0.7.1 --dev --features yaml
```

Save the original `trace.json` and `refund.yaml` from the [command line example](#command-line) in the project root. Add this test to `tests/policy.rs` and run `cargo test`.

```rust
use agentstepcheck::{policy, Trace};

#[test]
fn check_policy() -> Result<(), Box<dyn std::error::Error>> {
    let trace = Trace::from_file("trace.json")?;
    let document = policy::parse_yaml(&std::fs::read_to_string("refund.yaml")?)?;
    let specs = policy::rules(&document)?;
    let rules: Vec<_> = specs.iter().map(policy::RuleSpec::rule).collect();
    let report = trace.evaluate(&rules)?;
    assert!(report.passed(), "{report}");
    Ok(())
}
```

Use `policy::regression` for comparison thresholds. If your application already has a `serde_json::Value`, pass it directly to `policy::rules` or `policy::regression`. Only `policy::parse_yaml` needs the optional `yaml` feature.

## Custom rules and integrations

Implement [`CustomRule`](https://docs.rs/agentstepcheck/latest/agentstepcheck/trait.CustomRule.html) in Rust and combine your checks with built-in rules in a `RuleSet`. Use `Trace::calls()` to inspect attempted calls in order. The [refund example](https://github.com/SudathTennakoon/agentstepcheck/blob/main/crates/agentstepcheck/examples/custom.rs) checks a combined spending cap that two individually approved refunds can exceed. Custom checks share the existing redaction, JSON and JUnit reports.

| Recording | Rust library | Installed CLI |
| --- | --- | --- |
| [OpenTelemetry GenAI spans](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/extensions.md#opentelemetry-import) | Enable `otlp` and call `Trace::from_otlp_json` | `import-otlp` is included by default |
| [Rig Core 0.47.2](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/rig.md) | Enable `rig` and call `Trace::from_rig_buffer`, `Trace::from_rig_records` or `Trace::from_rig_json` | Install with `--features rig` to use `import-rig` |

For example, save the [OpenTelemetry export](https://raw.githubusercontent.com/SudathTennakoon/agentstepcheck/main/crates/agentstepcheck-cli/examples/otlp/refund.json) as `refund.json` and its [policy](https://raw.githubusercontent.com/SudathTennakoon/agentstepcheck/main/crates/agentstepcheck-cli/examples/otlp/rules.yaml) as `refund-rules.yaml`. Run the following in the same directory.

```sh
agentstepcheck import-otlp refund.json --output refund-trace.json
agentstepcheck check refund-trace.json --rules refund-rules.yaml
```

All three checks should pass. Both importers write a new schema 1.0 file that works with `validate`, `check` and `compare`. Choose an unused destination and protect the file because it can contain sensitive arguments and results.

## Build from source

From the repository root, build both crates, run the tests and try the bundled examples.

```sh
cargo build --locked --workspace
cargo test --locked --workspace --all-features
cargo run --locked --example refund
cargo run --locked --example audit
cargo run --locked --example custom
cargo run --locked -p agentstepcheck --features rig --example rig
cargo bench --locked -p agentstepcheck --bench traces
cargo run --locked -p agentstepcheck-cli -- check crates/agentstepcheck-cli/examples/pass.json --rules crates/agentstepcheck-cli/examples/rules.yaml --format json
cargo doc --locked --workspace --all-features --no-deps
```

The `refund` example reads a customer support trace. The `audit` example compares two orders and deliberately flags an approved refund that exceeds its own order total. The CLI example passes all 22 rules.

The benchmark measures parsing, rule evaluation and comparison at 100, 1,000, 10,000 and 100,000 calls by default. Run it on an idle machine and compare repeated runs under the same conditions.

To install the CLI from this checkout, use `cargo install --locked --path crates/agentstepcheck-cli`. To test local library changes in a neighbouring Rust project, use a path dependency and adjust the path to your directory layout.

```toml
[dev-dependencies]
agentstepcheck = { path = "../agentstepcheck/crates/agentstepcheck" }
```

## CI

Commit a regression trace and a Rust test that loads it. On a runner with the source checked out and stable Rust installed, add this step to a GitHub Actions job.

```yaml
- name: Test recorded agent behaviour
  run: cargo test --workspace --all-features
```

For a project that stores traces under `traces/` and a policy at `refund.yaml`, use the CLI directly.

```yaml
- name: Install AgentStepCheck CLI
  run: cargo install agentstepcheck-cli --version 0.7.1 --locked
- name: Check recorded traces
  run: agentstepcheck check traces/ --rules refund.yaml --format json > report.json
```

This repository’s [workflow](https://github.com/SudathTennakoon/agentstepcheck/blob/main/.github/workflows/ci.yml) runs formatting, Clippy, tests, documentation builds and examples on Linux, macOS and Windows.

## Scope and roadmap

Version 0.7.1 corrects decimal parsing. A stable API is planned for 1.0.0.

A recording can only show observed behaviour. AgentStepCheck cannot authorize actions, block tool execution or prove that a trace is complete. Traces are held in memory. Ordering checks do not correlate independent transactions.

Cross-call integer comparisons require an explicit correlation key and operate per target. To catch multiple partial refunds, apply an additional uniqueness rule if appropriate. For a combined cap, implement a custom Rust rule. The CLI’s versioned YAML format supports the 22 built-in rules.

## Contributing and licence

See [CONTRIBUTING.md](https://github.com/SudathTennakoon/agentstepcheck/blob/main/CONTRIBUTING.md) for local checks and fixture guidelines. Licensed under MIT OR Apache-2.0 at your option. Both licence texts are included.
