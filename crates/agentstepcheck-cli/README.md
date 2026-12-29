# AgentStepCheck CLI

**Test every step your AI agent takes.**

AgentStepCheck checks recorded AI agent behaviour against YAML rules. Use it in a terminal or CI to catch unapproved refunds, repeated actions and budget overruns. Checks run locally and never execute the recorded tools.

## Decimal evidence in 0.7.1

Version 0.7.1 fixes a JSON rounding error that could let a different amount pass an approval check in 0.7.0, even in strict mode. Replay original recordings containing decimals or exponents, especially approval amounts and correlation keys. See the [migration guide](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/migration-0.7.md).

Use integer minor units for exact amounts and strings for identifiers. Integer tokens from −2⁶³ through 2⁶⁴−1 remain exact. Floating-point evidence with magnitude at least 2⁵³ is rejected. See the [numeric contract](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/numeric-precision.md).

The registry commands below target 0.7.1. If your registry does not yet list this version, build from the repository root with `cargo build --locked -p agentstepcheck-cli` and use `target/debug/agentstepcheck`.

Use `agentstepcheck capabilities --format json` to discover limits and schemas. For a trace with an out-of-range number, `validate --error-format json` exits with code 2 and reports `InvalidTrace`. The error can include the reason `IntegerOutOfRange`.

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

### Batch and output options

- `check --recursive` includes nested directories. Directory entries that are symlinks are skipped. The explicit input path can itself resolve to a link.
- `--fail-fast` on check stops after the first unsuccessful file. Counts and exit precedence cover only visited files.
- `--format jsonl` emits one JSON object per checked or invalid file in sorted path order, then a summary for directory runs. A single check or comparison emits one object.
- `check` and `compare` accept `--output PATH` for a new file, `--quiet` to suppress the report, and `--summary-only` for counts in text or JSON. Quiet conflicts with output and summary-only.
- `--strict` checks JSON object keys before decoding. `--max-input-bytes`, `--max-depth`, `--max-events` and `--max-rules` set per-document bounds. These options are independent.
- `--error-format json` reports fatal execution errors on stderr. CLI syntax errors still use the argument parser's text. Batch file errors stay in the batch.

## Choose a package

| Workflow | Package | Version | Install |
| --- | --- | --- | --- |
| Check and compare JSON traces from a shell or CI | [`agentstepcheck-cli`](https://crates.io/crates/agentstepcheck-cli) | **0.7.1** | `cargo install agentstepcheck-cli --version 0.7.1 --locked` |
| Write assertions in Rust tests | [`agentstepcheck`](https://crates.io/crates/agentstepcheck) | **0.7.1** | `cargo add agentstepcheck@0.7.1 --dev` |
| [Check a policy in Python](#python) | [`agentstepcheck` on PyPI](https://pypi.org/project/agentstepcheck/) | **0.7.1** | `python -m pip install agentstepcheck==0.7.1` |
| [Check a policy in JavaScript or TypeScript](#javascript-and-typescript) | [`agentstepcheck` on npm](https://www.npmjs.com/package/agentstepcheck) | **0.7.1** | `npm install agentstepcheck@0.7.1` |

The CLI includes the Rust library and supports all 22 rules. You only need one installation. For Rust examples, see the [library guide](https://github.com/SudathTennakoon/agentstepcheck#rust-library).

## Install the CLI

With stable Rust and Cargo installed, run the following from any directory. Make sure Cargo’s bin directory is on your `PATH`.

```sh
cargo install agentstepcheck-cli --version 0.7.1 --locked
agentstepcheck --version
```

The package is named `agentstepcheck-cli`. The installed command prints `agentstepcheck 0.7.1`. OpenTelemetry import is included by default. To include Rig import, use the following install command.

```sh
cargo install agentstepcheck-cli --version 0.7.1 --locked --features rig
```

## Check a refund

Save this recording as `trace.json` in an empty directory. The agent looked up an order worth 6000 cents and issued an approved refund of 5000 cents.

```json
{
  "version": "1.0",
  "agent": "support",
  "events": [
    {
      "type": "tool_call", "id": "lookup", "tool": "get_order",
      "args": { "order_id": "42" },
      "result": { "paid_cents": 6000 },
      "success": true
    },
    {
      "type": "approval", "id": "approved", "call_id": "pay",
      "tool": "refund", "decision": "approved",
      "args": { "order_id": "42", "payment": { "cents": 5000 } }
    },
    {
      "type": "tool_call", "id": "pay", "tool": "refund",
      "args": { "order_id": "42", "payment": { "cents": 5000 } },
      "success": true
    }
  ],
  "usage": { "input_tokens": 400, "output_tokens": 600, "cost_micros": 20000, "duration_ms": 1400 }
}
```

Create a starter policy, validate the trace and run the six starter checks.

```sh
agentstepcheck init
agentstepcheck validate trace.json
agentstepcheck check trace.json --rules rules.yaml
```

All six checks should pass. To check the approval and refund amount, save the following as `refund.yaml`. The quoted `"1.0"` identifies the data format in both files.

```yaml
version: "1.0"
rules:
  - called: { tool: get_order }
  - approved: { tool: refund }
  - no_failed_calls: {}
  - compare_result:
      source: get_order
      source_field: /paid_cents
      target: refund
      target_field: /payment/cents
      source_key: /order_id
      target_key: /order_id
      op: le
```

```sh
agentstepcheck check trace.json --rules refund.yaml --format json
```

The JSON summary should show 4 passed, 0 failed and 0 with insufficient evidence. Change only the last event’s `cents` to `5500` and rerun. The refund is still below the order total, but the approval covers only 5000 cents. The CLI reports `ApprovalMismatch` for event `pay` and exits with code 1.

## Reuse a CLI policy

The CLI includes YAML support. Rust projects can load the same files with [the library’s `yaml` feature](https://crates.io/crates/agentstepcheck). The [PyPI and npm packages](#choose-a-package) evaluate policies directly in your application without a separate CLI installation.

Run either example with the original `trace.json` and `refund.yaml` from [Check a refund](#check-a-refund). Each assertion raises an error if a check fails or lacks evidence.

### Python

Use CPython 3.10 or later. The wheel targets are Windows x64, Linux x86-64 and ARM64, and both Intel and Apple Silicon Macs. A source distribution is also available. See the [Python guide](https://github.com/SudathTennakoon/agentstepcheck/blob/main/bindings/README.md) for build requirements.

```python
from pathlib import Path
from agentstepcheck import assert_matches

assert_matches(
    Path("trace.json").read_text(encoding="utf-8"),
    Path("refund.yaml").read_text(encoding="utf-8"),
)
```

### JavaScript and TypeScript

Run this example as an ES module in Node.js 20 or later. The [npm package](https://www.npmjs.com/package/agentstepcheck) includes the WebAssembly engine and TypeScript declarations.

```js
import { readFileSync } from "node:fs";
import { assertMatches } from "agentstepcheck";

assertMatches(
  readFileSync("trace.json", "utf8"),
  readFileSync("refund.yaml", "utf8"),
);
```

## Commands

With the binary on PATH, run the following in a directory containing your trace.

```sh
agentstepcheck init
agentstepcheck validate trace.json
agentstepcheck check trace.json --rules rules.yaml
agentstepcheck check traces/ --rules rules.yaml --format json
```

- **init** writes a customer-support starter file named `rules.yaml` in the current directory. It refuses to overwrite an existing file. Adapt the tool names and limits to your recording.
- **validate** checks one trace’s schema, field types and unique IDs. It does not evaluate rules. Use `--format json` for metadata without event contents.
- **check** takes a file or directory. `--rules` (short `-r`) defaults to `rules.yaml` in the current directory. `--format` accepts `text` (default), `json` or `junit`.
- **compare** takes the baseline file first and the candidate file second. Use `--config` (short `-c`) for an optional regression policy and the same output formats as `check`.
- **import-otlp** converts a local GenAI span export. Use `--trace-id` to select one run.
- **import-rig** converts an array of recorded Rig effects. This command requires the `rig` feature.
- **Directory checks** process top-level regular `.json` files, case-insensitively, in sorted path order. Subdirectories and symbolic links in the directory are skipped. Invalid traces are reported alongside valid results. Each file is evaluated independently. An empty directory is an error.

## Compare two runs

Copy the original [refund recording](#check-a-refund) to both `baseline.json` and `candidate.json`. In `candidate.json`, change `output_tokens` from `600` to `701`. Save this policy as `regression.yaml`.

```yaml
version: "1.0"
regression:
  max_tokens_increase: 100
  max_cost_micros_increase: 500
  max_duration_ms_increase: 100
  max_calls_increase: 0
  deny_new_tools: true
  deny_new_failures: true
```

```sh
agentstepcheck compare baseline.json candidate.json
agentstepcheck compare baseline.json candidate.json -c regression.yaml --format json
agentstepcheck compare baseline.json candidate.json -c regression.yaml --format junit > regression.xml
```

The first command passes because the default policy checks only for new tools and increased failures. The two commands using `regression.yaml` exit with code 1. The candidate used 101 extra tokens, exceeding the allowance of 100. Change `701` to `700` and all six checks pass.

Each limit specifies the largest permitted increase over the baseline in the indicated units. Omit unused limits. Explicit nulls, unknown keys, invalid types, empty mappings and policies disabling every check are errors.

New tools are case-sensitive. Failure counts are compared separately for each tool. A missing success flag leads to insufficient evidence if it could change the decision. Missing trace-wide totals have the same effect for enabled limits. See the [regression reference](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/regression.md).

JSON includes baseline and candidate agent labels, per-tool counts, `new_tools`, `removed_tools`, `new_failures`, `uncertain_failures`, `outcomes`, `summary` and `passed`. Each metric has `baseline`, `candidate` and signed `delta` fields. The comparison never includes arguments or results.

## Import OpenTelemetry spans

Save the [sample OTLP/JSON export](https://raw.githubusercontent.com/SudathTennakoon/agentstepcheck/main/crates/agentstepcheck-cli/examples/otlp/refund.json) as `refund.json` and its [policy](https://raw.githubusercontent.com/SudathTennakoon/agentstepcheck/main/crates/agentstepcheck-cli/examples/otlp/rules.yaml) as `refund-rules.yaml`. Run the installed CLI in that directory. Import sorts the two calls by start time. All three checks should pass.

```sh
agentstepcheck import-otlp refund.json --output refund-trace.json
agentstepcheck check refund-trace.json --rules refund-rules.yaml
```

Use `--trace-id` with a 32-digit hexadecimal ID when the export contains tool spans from several traces. Each `execute_tool` span needs a tool name, recorded arguments, trace and span IDs, and a start timestamp. Missing status remains unknown unless an error is recorded. The importer leaves approvals and whole-run usage absent.

**Protect the output file.** `--output` (short `-o`) writes the complete tool arguments and results. The command refuses to overwrite a file and returns exit code 2 for an invalid export or destination. Report redaction applies when checking the converted file. See [the import mapping](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/extensions.md#opentelemetry-import) for details.

Custom rules run inside Rust applications. YAML continues to accept only built-in checks.

## Import Rig recordings

[Install the CLI](#install-the-cli) with `--features rig` to import one JSON array from a completed Rig Core 0.47.2 `RecordBuffer`. Save the [sample recording](https://raw.githubusercontent.com/SudathTennakoon/agentstepcheck/main/crates/agentstepcheck-cli/examples/rig/quote.json) as `quote.json` and its [policy](https://raw.githubusercontent.com/SudathTennakoon/agentstepcheck/main/crates/agentstepcheck-cli/examples/rig/rules.yaml) as `quote-rules.yaml`. Run these commands in the same directory.

```sh
agentstepcheck import-rig quote.json --output quote-trace.json
agentstepcheck check quote-trace.json --rules quote-rules.yaml --format json
```

The sample passes three checks. The converted schema 1.0 trace works with `validate`, `check` and `compare` in a default build. The importer refuses to overwrite a file and exits with code 2 on invalid input. Keep both files private. They may contain full arguments and results. See [the Rig guide](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/rig.md) for capture, ordering, skipped calls and incomplete usage.

## Rule file version 1.0

Provide one YAML document with a quoted version string and a non-empty list. Each list item contains exactly one rule and a mapping of parameters. Write `{}` for parameterless rules. Unknown names, duplicate keys, extra parameters and YAML merge keys are rejected.

The comparison in `refund.yaml` requires each refund’s cents to be at most the amount paid on the same order. Only earlier successful lookups can supply results. See [the complete example](https://github.com/SudathTennakoon/agentstepcheck/blob/main/crates/agentstepcheck-cli/examples/rules.yaml) and its [passing](https://github.com/SudathTennakoon/agentstepcheck/blob/main/crates/agentstepcheck-cli/examples/pass.json) and [failing](https://github.com/SudathTennakoon/agentstepcheck/blob/main/crates/agentstepcheck-cli/examples/fail.json) traces.

| Rule | Parameters | Behaviour |
| --- | --- | --- |
| `called` | `tool` | At least one invocation |
| `never_called` | `tool` | No invocation |
| `call_count` | `tool`, `expected` | Exact call count |
| `max_calls`, `min_calls` | `limit` | Inclusive total count bounds |
| `before`, `after` | `first`, `second` | Compare first invocations of distinct tools |
| `argument` | `tool`, `field`, `expected` | Exact JSON value on every matching call |
| `success` | `tool` | At least one call, all successful |
| `no_failed_calls` | `{}` | Every attempted call succeeded |
| `max_tokens` | `limit` | Input plus output tokens |
| `max_cost_micros` | `limit` | Total cost in millionths of a currency unit |
| `max_duration_ms` | `limit` | Whole-run elapsed milliseconds |
| `no_duplicate_calls` | `{}` | Distinct tool and argument combinations |
| `unique_by` | `tool`, `field` | Distinct selected argument values |
| `argument_from`, `result_from` | Flow fields, optional key pair | Match an earlier argument or successful result |
| `compare_argument`, `compare_result` | Flow fields, required key pair, `op` | Compare related integers |
| `approved` | `tool` | Latest prior decision for each call ID approves the exact tool and arguments |
| `unique_by_fields` | `tool`, `fields` | Distinct tuples for a non-empty array of different pointers |
| `no_loops` | `repetitions`, `max_period` | Reject consecutive identical blocks at or above the threshold |

Tool names are case-sensitive. All attempts count. Use unsigned integers for counts and limits. For loops, `repetitions` must be at least 2 and `max_period` at least 1. A maximum period of 1 tests single-call repetitions.

Fields use JSON Pointer syntax. For example, `/items/0/id` selects the first item’s ID. An empty pointer selects the whole object. Quote identifiers such as `"001"` to preserve their type. The `argument` rule accepts nulls, booleans, numbers, strings, arrays and objects as expected values.

**Flow fields** are `source`, `source_field`, `target` and `target_field`. Both key pointers (`source_key`, `target_key`) read arguments. With keys, use the latest eligible source with the same key. Without keys, any eligible prior value can satisfy a propagation rule. The target always reads arguments.

**Operators** compare target to source. Choose `eq`, `ne`, `lt`, `le`, `gt` or `ge`. Quoted symbols `"=="`, `"!="`, `"<"`, `"<="`, `">"` and `">="` are also accepted. Comparison operands must be exact integers. No expression language is evaluated.

## Output and CI

| Exit | Meaning |
| --- | --- |
| 0 | All rules passed, the trace validated or the file was created |
| 1 | At least one violation or insufficient evidence |
| 2 | Invalid input, invalid configuration, command usage or execution error |

Exit 2 takes precedence over exit 1. A completed JSON check writes one document to standard output, including when a rule fails. Fatal errors such as a malformed rules file go to standard error. Each single-file report contains `path`, `passed`, `agent`, `events`, ordered `outcomes` and a `summary`. For example, a single passing check on an empty trace produces the following data.

```json
{
  "path": "trace.json",
  "passed": true,
  "agent": null,
  "events": 0,
  "outcomes": [{
    "rule": "max_calls",
    "status": "passed",
    "code": "Passed",
    "message": "make at most 2 calls",
    "event_id": null,
    "expected": null,
    "actual": null
  }],
  "summary": {"passed": 1, "failed": 0, "insufficient_evidence": 0}
}
```

Directory reports contain `reports` (one single-file report per valid trace), `errors` (path and diagnostic for each invalid trace) and `summary` (rule counts summed across valid traces). Use the stable `code` and `status` fields in CI. Save reports outside the input directory so they cannot become trace inputs.

```yaml
- name: Install AgentStepCheck CLI
  run: cargo install agentstepcheck-cli --version 0.7.1 --locked
- name: Check recorded traces
  run: agentstepcheck check traces/ --rules rules.yaml --format json > report.json
```

Reports hide argument values by default. File paths, agent labels, event IDs, tool names, field pointers and counters remain visible. Explicitly showing arguments can expose sensitive data. Source results remain hidden. Approval checks describe recorded decisions and cannot authorize live actions.

### JUnit and selective redaction

Use `--format junit` with `check` or `compare` to write one JUnit XML document to standard output. Each outcome is a test case. Violations and insufficient evidence produce failures. An invalid trace in a directory produces an errored test case and exit code 2. A fatal single-file or configuration error goes to standard error.

```sh
agentstepcheck check traces/ --rules rules.yaml --format junit > checks.xml
agentstepcheck check trace.json --rules rules.yaml --show-arguments --redact /customer_id --redact /payment/card
```

Use `--show-arguments` only with trusted output. Repeat `--redact` with JSON Pointers relative to each argument object. Each pointer masks that subtree in diagnostics, including expected values. Other fields remain visible. For arrays, use explicit indices such as `/items/0/id`. Wildcards have no special meaning. Protect every path that carries sensitive data. This leaves input files unchanged.

## Build from source

From the [repository](https://github.com/SudathTennakoon/agentstepcheck) root, install the local CLI and try the bundled examples.

```sh
cargo install --locked --path crates/agentstepcheck-cli
cd crates/agentstepcheck-cli
agentstepcheck validate examples/pass.json
agentstepcheck check examples/pass.json --rules examples/rules.yaml
agentstepcheck compare examples/pass.json examples/pass.json -c examples/regression.yaml --format junit
agentstepcheck check examples/fail.json --rules examples/rules.yaml --format json
```

The first check passes all 22 rules. The last command deliberately exits with code 1 for an over-limit refund with mismatched approval and retries.

Licensed under MIT OR Apache-2.0.
