# Regression testing

Compare two schema 1.0 recordings of the same task under comparable conditions. Keep the approved baseline under version control after removing sensitive data. Use the same currency, workload and timing boundaries for both runs. Agent labels identify the recordings and may differ.

## Run a comparison

Install the CLI with `cargo install agentstepcheck-cli --version 0.3.1 --locked` and run these commands from `crates/agentstepcheck-cli` in the repository.

```sh
agentstepcheck compare examples/pass.json examples/pass.json -c examples/regression.yaml
agentstepcheck compare examples/pass.json examples/fail.json -c examples/regression.yaml --format json
```

The first command passes. The second exits with code 1 and reports these changes.

| Check | Baseline | Candidate | Allowed increase | Outcome |
| --- | ---: | ---: | ---: | --- |
| Tokens | 1,000 | 5,800 | 100 | Failed |
| Cost in micros | 20,000 | 20,001 | 500 | Passed |
| Duration in ms | 1,400 | 1,501 | 100 | Failed |
| Tool calls | 2 | 4 | 0 | Failed |
| New tools | get_order, refund | get_order, refund | None | Passed |
| Failed refunds | 0 | 3 | 0 | Failed |

## Policy

The CLI reads a single YAML document with version `"1.0"` and a non-empty `regression` mapping. See the [complete policy](../crates/agentstepcheck-cli/examples/regression.yaml). In Rust, pass a `RegressionPolicy` to `baseline.compare(&candidate, &policy)` or `baseline.assert_no_regressions(&candidate, &policy)`. The assertion panics on a violation, insufficient evidence or an invalid policy.

| YAML key and Rust field | Default | Evidence |
| --- | --- | --- |
| `max_tokens_increase` | Disabled | Sum of input and output tokens. Both counters must be present in both traces |
| `max_cost_micros_increase` | Disabled | Total cost in millionths of a currency unit |
| `max_duration_ms_increase` | Disabled | Whole-run duration recorded in usage. Individual call timings are ignored |
| `max_calls_increase` | Disabled | All tool attempts, including failed calls and retries. Approvals are excluded |
| `deny_new_tools` | True | Every candidate tool name must occur in the baseline |
| `deny_new_failures` | True | Each tool must have at most its baseline number of failed calls |

Each numeric allowance is an unsigned 64-bit integer. A signed change is the candidate total minus the baseline total. A decrease always passes. Equality with the allowance passes, including a zero allowance. A larger increase fails with `IncreaseExceeded`. Missing totals yield `MissingUsage` for enabled checks. A comparison needs at least one enabled check.

For absolute budgets, approvals, argument propagation or order checks, also run the [behavioural rules](rules.md) on the candidate. A comparison groups calls by exact tool name. It does not match individual events, inspect arguments, compare order, or flag a removed tool as a violation. If a tool must still be used, add a `called` rule.

## Failure evidence

Each tool has a minimum possible failure count equal to its explicit failures and a maximum equal to its explicit failures plus unknown outcomes. A tool absent from one run has zero calls and failures there.

- If the candidate minimum exceeds the baseline maximum for any tool, the check fails with `NewFailure`. A failure in a newly added tool counts too.
- Otherwise, if any candidate maximum exceeds its baseline minimum, the check returns `MissingOutcome` with insufficient evidence.
- Otherwise the check passes. For example, one unknown candidate outcome cannot exceed one confirmed baseline failure for that tool.

A newly observed tool fails `deny_new_tools` with `NewTool`. The two behavioural checks are independent. If the total number of failures stays constant but a failure moves from one tool to another, the increase is still detected. Replacing a failed call with a different failed call to the same tool leaves that tool's count unchanged.

## Reports and CI

Use `--format json` for structured data or `--format junit` for test runners. Rust reports have `to_json()` and `to_junit_xml()` methods. No arguments, results or event IDs are included in comparison reports. Agent labels and tool names remain visible.

- `tokens`, `cost_micros`, `duration_ms` and `calls` each contain `baseline`, `candidate` and `delta`. Unknown measurements are JSON null. Integers outside the range from i64 minimum through u64 maximum use exact decimal strings.
- `baseline_tools` and `candidate_tools` map each tool to `calls`, `failures` and `unknown`. Tool lists are sorted and unique. `new_failures` and `uncertain_failures` list names of affected tools. All measurements and lists remain available even for disabled checks.
- `outcomes` follows the policy table order and omits disabled checks. For numeric checks, `expected` is the allowance and `actual` is the signed change. For tool checks, `actual` lists the tools responsible for the outcome. Use `status` and `code` in automation.
- `summary` counts passed, failed and insufficient outcomes. `passed` requires all enabled checks to pass. JUnit represents each non-passing outcome as a failure.

The CLI exits with 0 for success, 1 for a violation or insufficient evidence and 2 for invalid inputs or execution errors. Redirect output to a file outside any trace directory and preserve the exit code in CI.

## Benchmarking

Run `cargo bench --locked -p agentstepcheck --bench traces` from the workspace root. The harness warms up once per case and prints mean wall time per iteration for 100, 1,000 and 10,000 successful calls across 16 tools. Parsing includes trace validation. Evaluation uses four rules covering call counts, success, duplicates and tokens. Comparison uses two equivalent in-memory recordings, a zero token allowance and the default behavioural checks. The timed loops exclude fixture generation, file I/O and report formatting. These local measurements vary by machine and load.
