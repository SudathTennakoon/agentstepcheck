# AgentStepCheck for JavaScript and TypeScript

Local 0.5.0 development package. Import the ES module from Node.js 20 or later. The included WebAssembly engine evaluates recordings locally and the package ships TypeScript declarations.

```js
import { assertMatches, evaluate } from "agentstepcheck";

const trace = { version: "1.0", events: [] };
const policy = { version: "1.0", rules: [{ never_called: { tool: "charge" } }] };
assertMatches(trace, policy);
console.log(evaluate(trace, policy).summary);
```

Use a JSON-compatible object or JSON text for traces. Policies also accept YAML. See the [bindings guide](../README.md) for build instructions, local examples, regression checks, JUnit output and integer precision.
