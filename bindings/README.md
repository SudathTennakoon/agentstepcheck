# AgentStepCheck for Python, JavaScript and TypeScript

**0.5.0 development preview.** Build from the repository. The Python wheel and npm package are local builds. Neither requires an installed AgentStepCheck CLI, a model, API keys or a network connection to evaluate recordings.

Python calls the Rust evaluator through PyO3. JavaScript and TypeScript share one WebAssembly module. All three accept version 1.0 trace documents and use the same policy decoder as the CLI. Keep existing YAML files or pass native objects with a string `version` and a `rules` or `regression` field.

## Python

Use CPython 3.10 or later, current stable Rust and a virtual environment. From the repository root, install the local package with maturin through pip.

```sh
python -m pip install ./bindings
python bindings/examples/refund.py
python -m unittest discover -s bindings/tests -v
```

The [refund example](examples/refund.py) detects `ApprovalRequired` and flags `refund` as a new tool. For a test with existing files, use the standard library to read the recording and policy.

```python
from pathlib import Path
from agentstepcheck import assert_matches, evaluate

examples = Path("crates/agentstepcheck-cli/examples")
trace = (examples / "pass.json").read_text(encoding="utf-8")
policy = (examples / "rules.yaml").read_text(encoding="utf-8")
assert_matches(trace, policy)
assert evaluate(trace, policy)["summary"]["passed"] == 22
```

On Windows, use the MSVC Rust toolchain or a complete MinGW toolchain. With a minimal Windows GNU installation that cannot run `dlltool`, an installed CPython import library can be used instead. In a fresh PowerShell session with an active virtual environment, set these variables before building.

```powershell
$env:PYO3_USE_RAW_DYLIB = '0'
$libs = python -c "import sys; print(sys.base_prefix + '/libs')"
$env:CARGO_ENCODED_RUSTFLAGS = "-Lnative=$libs"
```

## JavaScript and TypeScript

Use a current stable Rust toolchain, Node.js 24 or later for the examples and npm. From the repository root, install the build tools, generate the engine and run the local examples.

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

The wasm-bindgen CLI version must match the pinned Rust dependency. The [JavaScript example](js/examples/refund.js) uses native objects. The [TypeScript example](js/examples/budget.ts) catches a 101-token increase against a 100-token allowance. To try the package in another Node project, run `npm pack` in `bindings/js` and install the resulting local `.tgz` file in the other project.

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
| `from_otlp(export, trace_id=None)` | `fromOtlp(document, traceId?)` | Full trace, including private arguments and results |

- Supply a trace or OTLP export as JSON text or a JSON-compatible dictionary/object. Supply policies as dictionaries/objects, YAML text or JSON text. Strings are content, never file paths. See [rule parameters](../crates/agentstepcheck-cli/README.md#rule-file-version-10) and [regression policies](../docs/regression.md).
- A valid evaluation can return `passed: false`. Use the separate `failed` and `insufficient_evidence` counts to tell violations from missing observations. Invalid input raises a Python `ValueError` or JavaScript `Error`. Invalid native values can also cause type or serialization errors.
- With no regression policy, new tools and increased per-tool failures are checked. Include a versioned regression document to configure budgets. Approvals never count as tool calls.
- JavaScript objects must use safe integers. For larger counters, supply original JSON strings and use `evaluateJson`, `compareJson` or `fromOtlpJson` to get JSON text without rounding. Avoid parsing those results with a lossy number decoder. Wasm call counts and repetition limits use 32-bit unsigned integers.
- Reports hide argument values by default. Names, IDs, JSON Pointers and counters can remain visible. Protect source traces and imported OTLP data. See [the import mapping](../docs/extensions.md#opentelemetry-import).
- This preview covers built-in rules. Custom Rust callbacks, Rig imports and optional argument disclosure remain available through the existing Rust interfaces. Use the CLI to convert a Rig recording before evaluating it here.
