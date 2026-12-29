# AgentStepCheck for Python

**Test every step your AI agent takes.**

Check recorded tool calls against 22 built-in rules and compare new runs with a baseline. AgentStepCheck runs the Rust evaluator locally through PyO3. Evaluation requires no model, API keys, network access or separate CLI.

## Decimal evidence in 0.7.1

Version 0.7.1 fixes a JSON rounding error that could let a different amount pass an approval check in 0.7.0, even in strict mode. Replay original recordings containing decimals or exponents, especially approval amounts and correlation keys. See the [migration guide](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/migration-0.7.md).

Use integer minor units for exact amounts and strings for identifiers. Integer tokens from −2⁶³ through 2⁶⁴−1 remain exact. Floating-point evidence with magnitude at least 2⁵³ is rejected. See the [numeric contract](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/numeric-precision.md).

The registry commands below target 0.7.1. If your registry does not yet list this version, run `python -m pip install ./bindings` from the repository root with Rust installed.

Call `agentstepcheck.capabilities()` to discover numeric bounds and schemas. Pass `limits={"strict": True}` to `from_otlp` to check encoded arguments.

## Install

Install [AgentStepCheck 0.7.1 from PyPI](https://pypi.org/project/agentstepcheck/) with CPython 3.10 or later. The wheel targets are Windows x64, Linux x86-64 and ARM64, and both Intel and Apple Silicon Macs. Building from source requires stable Rust and a native linker.

```sh
python -m pip install agentstepcheck==0.7.1
```

## Offline checks

AgentStepCheck includes offline rule discovery, policy validation, eight JSON schemas and optional strict input checks. See the [agent guide](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/ai-agents.md) for a complete workflow.

Pass the original JSON string to detect duplicate keys. Parsing it into an object first can discard duplicates. Limits apply per document and are opt-in.

```python
import agentstepcheck as asc
policy = {"version": "1.0", "rules": [asc.explain("called")["example"]]}
assert len(asc.capabilities()["schemas"]) == 8
assert len(asc.list_rules()) == 22
assert asc.validate_rules(policy)["rules"] == 1
assert asc.schema("trace")["type"] == "object"
result = asc.evaluate('{"version":"1.0","events":[]}', policy, limits={"strict": True})
assert result["outcomes"][0]["code"] == "NotCalled"
```

Use `validate_config(policy)` for regression settings. Pass `limits=` to validation, evaluation, assertions or comparison with optional keys `strict`, `max_input_bytes`, `max_events`, `max_depth` and `max_rules`. See the [JavaScript guide](https://github.com/SudathTennakoon/agentstepcheck/blob/main/bindings/js/README.md) for equivalent APIs.

## Catch an unapproved refund

```python
from agentstepcheck import assert_matches, compare, evaluate

lookup = {"type": "tool_call", "id": "1", "tool": "lookup", "args": {}, "success": True}
refund = {"type": "tool_call", "id": "2", "tool": "refund", "args": {}, "success": True}
baseline = {"version": "1.0", "events": [lookup]}
candidate = {"version": "1.0", "events": [lookup, refund]}
policy = {"version": "1.0", "rules": [{"approved": {"tool": "refund"}}]}

report = evaluate(candidate, policy)
assert not report["passed"]
assert report["outcomes"][0]["code"] == "ApprovalRequired"
assert compare(baseline, candidate)["new_tools"] == ["refund"]
assert_matches(candidate, {"version": "1.0", "rules": [{"no_failed_calls": {}}]})
```

The recorded refund succeeded, but the trace contains no approval. Use `assert_matches` in a test to raise an exception on a violation or missing evidence. Use `evaluate` when you need the full report.

## Share a policy with the CLI

Pass JSON traces and YAML policies as strings. With the [example files](https://github.com/SudathTennakoon/agentstepcheck/tree/main/crates/agentstepcheck-cli/examples) available in the repository, run this from the repository root.

```python
from pathlib import Path
from agentstepcheck import assert_matches, evaluate

examples = Path("crates/agentstepcheck-cli/examples")
trace = (examples / "pass.json").read_text(encoding="utf-8")
policy = (examples / "rules.yaml").read_text(encoding="utf-8")
assert_matches(trace, policy)
assert evaluate(trace, policy)["summary"]["passed"] == 22
```

## Build Python from source

From the repository root, use a virtual environment and a current stable Rust toolchain.

```sh
python -m pip install ./bindings
python bindings/examples/refund.py
python -m unittest discover -s bindings/tests -v
```

On Windows, use the MSVC Rust toolchain or a complete MinGW toolchain. With a minimal Windows GNU installation that cannot run `dlltool`, an installed CPython import library can be used instead. In a fresh PowerShell session with an active virtual environment, set these variables before building.

```powershell
$env:PYO3_USE_RAW_DYLIB = '0'
$libs = python -c "import sys; print(sys.base_prefix + '/libs')"
$env:CARGO_ENCODED_RUSTFLAGS = "-Lnative=$libs"
```

## JavaScript and TypeScript

Install the [npm package](https://www.npmjs.com/package/agentstepcheck) with `npm install agentstepcheck@0.7.1`. It includes the WebAssembly engine and TypeScript declarations. All three languages share the same trace and policy formats.

To build from source, use a current stable Rust toolchain, Node.js 24 or later for the examples and npm. From the repository root, install the build tools, generate the engine and run the local examples.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131 --locked
cd bindings/js
npm ci
npm run build
npm test
npm run typecheck
node examples/refund.js
node examples/budget.ts
```

The wasm-bindgen CLI version must match the pinned Rust dependency. The [JavaScript example](https://github.com/SudathTennakoon/agentstepcheck/blob/main/bindings/js/examples/refund.js) uses native objects. The [TypeScript example](https://github.com/SudathTennakoon/agentstepcheck/blob/main/bindings/js/examples/budget.ts) catches a 101-token increase against a 100-token allowance. To try the package in another Node project, run `npm pack` in `bindings/js` and install the resulting local `.tgz` file in the other project.

```ts
import { assertMatches, evaluate, type Trace, type Policy } from "agentstepcheck";

const trace: Trace = {
  version: "1.0",
  events: [{ type: "tool_call", id: "1", tool: "lookup", args: {}, success: true }],
};
const policy: Policy = { version: "1.0", rules: [
  { called: { tool: "lookup" } }, { no_failed_calls: {} },
] };
assertMatches(trace, policy);
console.log(evaluate(trace, policy).summary);
```

TypeScript uses the same ES module as JavaScript. Node loads the packaged Wasm file from disk at import time. For a browser, serve `index.js` and its sibling `pkg/` directory together over HTTP with `application/wasm` for the binary. Import `index.js` as an ES module. Its one-time initialization loads the adjacent Wasm file. Each evaluation is synchronous and local.

## API

| Python | JavaScript / TypeScript | Result |
| --- | --- | --- |
| `validate(trace)` | `validate(trace)` | Metadata with version, agent, event count and tool call count |
| `evaluate(trace, policy)` | `evaluate(trace, policy)` | Redacted rule report with `passed`, ordered `outcomes` and `summary` |
| `assert_matches(trace, policy)` | `assertMatches(trace, policy)` | Raises on failure or insufficient evidence |
| `compare(baseline, candidate, policy=None)` | `compare(baseline, candidate, policy?)` | Regression report including deltas, tool changes and outcomes |
| `evaluate_junit(trace, policy)` | `evaluateJunit(trace, policy)` | Rule results as JUnit XML |
| `compare_junit(baseline, candidate, policy=None)` | `compareJunit(baseline, candidate, policy?)` | Regression results as JUnit XML |
| `capabilities()` | `capabilities()` | Supported versions, numeric limits and schema names |
| `from_otlp(export, trace_id=None, *, limits=None)` | `fromOtlp(document, traceId?, limits?)` | Full trace, including private arguments and results |

- Supply a trace or OTLP export as JSON text or a JSON-compatible dictionary/object. Supply policies as dictionaries/objects, YAML text or JSON text. Strings are content, never file paths. See [rule parameters](https://github.com/SudathTennakoon/agentstepcheck/blob/main/crates/agentstepcheck-cli/README.md#rule-file-version-10) and [regression policies](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/regression.md).
- A valid evaluation can return `passed: false`. Use the separate `failed` and `insufficient_evidence` counts to tell violations from missing observations. Invalid input raises a Python `ValueError` or JavaScript `Error`. Invalid native values can also cause type or serialization errors.
- With no regression policy, new tools and increased per-tool failures are checked. Include a versioned regression document to configure budgets. Approvals never count as tool calls.
- JavaScript objects must use safe integers. For larger counters, supply original JSON strings and use `evaluateJson`, `compareJson` or `fromOtlpJson` to get JSON text without rounding. Avoid parsing those results with a lossy number decoder. Wasm call counts and repetition limits use 32-bit unsigned integers.
- Reports hide argument values by default. Names, IDs, JSON Pointers and counters can remain visible. Protect source traces and imported OTLP data. See [the import mapping](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/extensions.md#opentelemetry-import).
- The language bindings support built-in rules. Custom Rust callbacks, Rig imports and optional argument disclosure remain available through the existing Rust interfaces. Use the CLI to convert a Rig recording before evaluating it here.
