# AgentStepCheck CLI

**Test every step your AI agent takes.**

The `agentstepcheck-cli` package builds the `agentstepcheck` executable. CLI 0.1.0 uses the AgentStepCheck 0.2.0 library and supports all 22 rules. Checking a recording is entirely local. No tools, models or scripts are executed.

## Quick start

From the repository root, build the binary and try the bundled examples.

```sh
cargo build --locked --release -p agentstepcheck-cli
cd crates/agentstepcheck-cli
cargo run --locked -- validate examples/pass.json
cargo run --locked -- check examples/pass.json --rules examples/rules.yaml
cargo run --locked -- check examples/fail.json --rules examples/rules.yaml --format json
```

The first check passes 22 rules. The last command deliberately returns 1 for an over-limit refund with mismatched approval and retries. The binary is in the workspace’s `target/release` directory. From this package directory, use `cargo install --locked --path .` to install it in Cargo’s bin directory.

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
- **check** takes a file or directory. `--rules` (short `-r`) defaults to `rules.yaml` in the current directory. `--format` accepts `text` (default) or `json`. Use `--show-arguments` only with trusted output.
- **Directory checks** process top-level regular `.json` files, case-insensitively, in sorted path order. Subdirectories and symbolic links in the directory are skipped. Invalid traces are reported alongside valid results. Each file is evaluated independently. An empty directory is an error.

## Rule file version 1.0

Provide one YAML document with a quoted version string and a non-empty list. Each list item contains exactly one rule and a mapping of parameters. Write `{}` for parameterless rules. Unknown names, duplicate keys, extra parameters and YAML merge keys are rejected.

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

The comparison above requires each refund’s cents to be at most the amount paid on the same order. Only earlier successful lookups can supply results. See [the complete example](examples/rules.yaml) and its [passing](examples/pass.json) and [failing](examples/fail.json) traces.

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
| 0 | All rules passed, the trace validated or initialization succeeded |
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
- name: Check recorded traces
  run: agentstepcheck check traces/ --rules rules.yaml --format json > report.json
```

Reports hide argument values by default. File paths, agent labels, event IDs, tool names, field pointers and counters remain visible. Explicitly showing arguments can expose sensitive data. Source results remain hidden. Approval checks describe recorded decisions and cannot authorize live actions.

Licensed under MIT OR Apache-2.0.
