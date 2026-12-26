# Testing Rig tool calls

The 0.4.0 development checkout can test a finished Rig run in memory or from a saved recording. Conversion and evaluation run locally. Neither needs a provider, credentials, tool implementations or a running model.

The optional `rig` feature uses [Rig Core 0.47.2](https://docs.rs/rig-core/0.47.2/rig_core/) with its default features disabled. Both AgentStepCheck crates keep Rig out of their default builds. The adapter targets Rig's [effect records](https://docs.rs/rig-core/0.47.2/rig_core/effect/struct.EffectRecord.html). Chat histories, provider responses, JSON Lines and full session logs have different formats.

## Try a local tool

From the repository root, run the [working example](../crates/agentstepcheck/examples/rig.rs).

```sh
cargo run --locked -p agentstepcheck --features rig --example rig
```

The example implements Rig's `Tool` trait for a synthetic pricing tool. It dispatches `quote` through a `ToolAdapter` with a quantity of two. It checks the call count, success, quantity and the resulting 500 cents. Finally it prints the synthetic Rig JSON and verifies that importing it reproduces the in-memory trace. Only the recording step executes the pricing tool.

On Windows GNU, a minimal toolchain can fail while building `getrandom` if `dlltool.exe` or the GNU assembler is missing. Use a complete MinGW toolchain or set `$env:RUSTFLAGS = '--cfg getrandom_backend="windows_legacy"'` in a fresh PowerShell session for the checks. The latter selects the dependency's alternate Windows backend for that session only.

## Capture and test a run in Rust

For a neighbouring Rust project, adjust the checkout path and use a compatible Rig Core version. The lockfile in this repository uses 0.47.2. The example uses current stable Rust.

```toml
[dependencies]
agentstepcheck = { path = "../agentstepcheck/crates/agentstepcheck", features = ["rig"] }
rig-core = { version = "0.47.2", default-features = false }
serde_json = "1"
```

Use a fresh [`RecordBuffer`](https://docs.rs/rig-core/0.47.2/rig_core/serve/struct.RecordBuffer.html) for each run. When writing a dispatch driver, call `Recorder::begin` before dispatch, pass the same ID and buffer to `Dispatch::recorded_by`, and await the reply through completion. The example shows this wiring. If your host already records effects, use its existing records. Calling `begin` twice creates duplicate evidence.

Stop new dispatches and wait for every worker before reading the buffer. This function checks one recorded run and returns the native trace for later comparisons.

```rust
use agentstepcheck::{Rule, Trace};
use rig_core::serve::RecordBuffer;

fn check_quote(buffer: &RecordBuffer) -> Result<Trace, Box<dyn std::error::Error>> {
    let trace = Trace::from_rig_buffer(buffer)?.with_agent("checkout");
    let report = trace.evaluate(&[
        Rule::CallCount("quote", 1),
        Rule::NoFailedCalls,
        Rule::NeverCalled("charge"),
    ])?;
    assert!(report.passed(), "{report}");
    Ok(trace)
}
```

- `Trace::from_rig_buffer(&buffer)` checks for pending work and copies resolved records without draining them. This check cannot synchronize with new or concurrent writers.
- `Trace::from_rig_records(&records)` borrows a slice of `EffectRecord` values. Keep the order in which the dispatches began, even if they resolved in another order.
- `Trace::from_rig_json(&text)` reads the JSON array produced by `serde_json::to_string(&buffer.records())?`. A snapshot omits pending records. Check the finished buffer before saving. Neither a slice nor a file can reveal missing records.

Each method returns `Result<Trace, RigError>`. Run `trace.evaluate` or custom checks in a `RuleSet`, or compare two imported traces with `baseline.compare(&candidate, &policy)?`. A native trace saved with `trace.to_json()?` can be loaded by builds without Rig.

## Check a saved recording with the CLI

Use the [sample array](../crates/agentstepcheck-cli/examples/rig/quote.json) and [policy](../crates/agentstepcheck-cli/examples/rig/rules.yaml). Choose an unused file name for each import. These commands work from the repository root.

```sh
cargo run --locked -p agentstepcheck-cli --features rig -- import-rig crates/agentstepcheck-cli/examples/rig/quote.json -o target/quote-trace.json
cargo run --locked -p agentstepcheck-cli -- validate target/quote-trace.json
cargo run --locked -p agentstepcheck-cli -- check target/quote-trace.json -r crates/agentstepcheck-cli/examples/rig/rules.yaml --format junit
```

Expect one imported call and three passing checks. To test a regression, import a second run to another file and pass both native files to `compare` in baseline, candidate order. See [regression policies](regression.md) for thresholds. The importer returns 0 on success or 2 for invalid input or a file error. Rule failures and insufficient evidence return 1 from `check`.

**Protect the recordings.** Rig exports can contain prompts, context, provider data and credentials. Native traces can contain private tool names, arguments and results. The CLI writes a new file exclusively and requests owner-only permissions on Unix. Import diagnostics omit payloads. Normal report redaction does not sanitize either recording.

## How evidence maps to schema 1.0

| Rig evidence | AgentStepCheck interpretation |
| --- | --- |
| Effect ID and scope | Each ID must be unique across the recording. Event IDs use `effect:<number>`. All records must share one scope or all omit it. Separate runs before import. |
| Tool dispatch | One attempted call with the original case-sensitive name and JSON object arguments. Use `{}` for no arguments. Blank names, malformed JSON and scalar or array arguments are rejected. |
| `Ran` | Successful tool results set `success` to true. A handler error, tool error or refusal counts as an unsuccessful attempt. Schema 1.0 groups these outcomes together. |
| `AnsweredBeforeStart` or a skipped result | No call. A policy or replay response can exist without execution. A completion proposing a tool also supplies no execution evidence. |
| `AnsweredWhileRunning` | Record an attempt with unknown success and no result. A cancelled or superseded tool needs a start timestamp for the same treatment. Otherwise import fails. |
| Successful output | Keep one non-null JSON block as JSON or one plain text block as a string. JSON-looking text stays text. Null, multi-block, native and image output leave the result absent. |
| Reviewer, metadata and errors | Use the original handler outcome. Omit reviewer substitutions, published metadata, error text and provider payloads. No approvals are inferred. |
| Timing | Both timestamps give a per-call duration in milliseconds, including zero. A missing timestamp leaves duration unknown. Reversed tool timestamps fail import. |
| Completion usage | Count each recorded completion response once, including a folded stream. Sum input and output tokens independently. Missing counters stay unknown. Failed or interrupted completions and Rig aggregates marked incomplete invalidate both counters. Pre-start answers contribute nothing. Overflow fails import. |
| Other effects | Embedding, retrieval, reranking and custom effects produce no tool calls. The importer checks effect IDs, scopes and answer families across the recording. |

An empty array is rejected. A nonempty run can legitimately produce zero calls. Require `Rule::MinCalls(1)` or a named call if the workflow must use a tool. A missing outcome gives insufficient evidence for `NoFailedCalls`. A failed import identifies a record by zero-based position or a JSON decoding location where available.

Use `RecordBuffer::new().timed()` to collect timestamps. Per-call durations can overlap. Whole-run duration and integer cost in millionths remain unknown. If you measured them separately, copy the existing counters before using `with_usage`, which replaces all counters.

```rust
let mut usage = trace.usage().copied().unwrap_or_default();
usage.duration_ms = Some(measured_ms);
usage.cost_micros = Some(billed_micros);
let trace = trace.with_usage(usage);
```
