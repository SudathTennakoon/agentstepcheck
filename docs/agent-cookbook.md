# Testing an agent from a recording

Each folder under [examples/agents](../examples/agents) contains a policy and three traces. Run from the repository root with the 0.7 CLI. The example only reads files.

```sh
agentstepcheck check examples/agents/coding-assistant/fail.json --rules examples/agents/coding-assistant/rules.yaml --format json
```

The example exits 1. The tests failed at event 3. Investigate the implementation, then collect a new run. The matching `pass.json` exits 0. The `missing.json` recording also exits 1 because the test outcome is unknown.

| Folder | What the check establishes | Failure | Missing evidence |
|---|---|---|---|
| coding-assistant | First read before first edit and successful tests | CallFailed | MissingOutcome |
| deployment | Prior approval of the exact call | ApprovalDenied | MissingTool |
| package-publishing | Successful build and no publish attempts | ForbiddenCall | MissingOutcome |
| research | All observed lookups requested the primary collection | ArgumentMismatch | MissingArgument |
| customer-support | Each refund is within the latest recorded payment for that order | ComparisonFailed | MissingResult |
| budget-control | At most 100 tokens and no triple repetition | BudgetExceeded and LoopDetected | MissingUsage |
| large-identifiers | Exact string account matches its prior approval | ApprovalMismatch | MissingTool |
| retry-detection | Distinct order IDs across attempts | DuplicateValue | MissingArgument |
| ci-verification | Every verification attempt succeeded | CallFailed | MissingOutcome |
| region-policy | A nested region field matches the policy | ArgumentMismatch | MissingArgument |

The recorder determines what counts as an attempt. Capture the original invocation order even when calls complete concurrently. Keep distinct IDs and record explicit failures. [record.py](../examples/agents/record.py) converts sequential observations without executing a tool. Its output can contain private arguments. Use an independent observer for acceptance decisions. A payment cap per call cannot detect every combination of partial refunds.

## Run all examples

```sh
cargo build --locked -p agentstepcheck-cli
python examples/agents/verify.py target/debug/agentstepcheck
```

Use the path to the executable if using a custom Cargo target directory. The [manifest](../examples/agents/manifest.json) records expected exit codes and ordered problem codes.

## Use the same files from an application

Python, after installing the local bindings:

```python
from pathlib import Path
import agentstepcheck as asc
folder = Path("examples/agents/deployment")
report = asc.evaluate((folder / "fail.json").read_text(), (folder / "rules.yaml").read_text())
assert report["outcomes"][0]["code"] == "ApprovalDenied"
```

The same ES module works in JavaScript and TypeScript:

```js
import { readFileSync } from "node:fs";
import { evaluate } from "agentstepcheck";
const read = name => readFileSync("examples/agents/deployment/" + name, "utf8");
const report = evaluate(read("fail.json"), read("rules.yaml"));
console.log(report.outcomes[0].code);
```

Rust with the `yaml` feature, inside a function returning a compatible Result:

```rust
use agentstepcheck::{policy, Trace};
let folder = std::path::Path::new("examples/agents/deployment");
let doc = policy::parse_yaml(&std::fs::read_to_string(folder.join("rules.yaml"))?)?;
let specs = policy::validate_rules(&doc)?;
let checks: Vec<_> = specs.iter().map(policy::RuleSpec::rule).collect();
let report = Trace::from_file(folder.join("fail.json"))?.evaluate(&checks)?;
assert!(!report.passed());
```
