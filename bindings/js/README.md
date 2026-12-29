# AgentStepCheck for JavaScript and TypeScript

**Test every step your AI agent takes.**

Check recorded tool calls against 22 built-in rules and compare new runs with a baseline. The package includes a WebAssembly build of the Rust evaluator and TypeScript declarations. Evaluation runs locally without a model, API keys or a separate CLI.

## New in 0.7.0

AgentStepCheck now rejects numeric evidence that could make two distinct IDs match the same approval after rounding. Record large IDs as strings and use the same strings in approvals and policies. Exact integer tokens from −2⁶³ through 2⁶⁴−1 remain supported. Floating-point evidence with magnitude at least 2⁵³ is rejected, including measurements such as `1e20`. Strict imports check duplicate keys in encoded tool arguments. See the [migration guide](https://github.com/SudathTennakoon/agentstepcheck/blob/v0.7.0/docs/migration-0.7.md).

Import `capabilities` to discover numeric bounds and schemas. Use `fromOtlp(exportText, undefined, {strict: true})` to check encoded arguments. For integers beyond the safe JavaScript range, keep the original JSON and use the JSON result APIs.

## Install

Install [AgentStepCheck 0.7.0 from npm](https://www.npmjs.com/package/agentstepcheck/v/0.7.0) with Node.js 20 or later. Use ES modules. No Rust toolchain is required.

```sh
npm install agentstepcheck@0.7.0
```

## Offline checks

[Version 0.7.0](https://github.com/SudathTennakoon/agentstepcheck/releases/tag/v0.7.0) includes offline rule discovery, policy validation, eight JSON schemas and optional strict input checks. See the [agent guide](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/ai-agents.md) for a complete workflow.

Pass the original JSON string to detect duplicate keys. Parsing it into an object first can discard duplicates. Limits apply per document and are opt-in.

```js
import { capabilities, listRules, explain, schemaJson, validateRules, evaluate } from "agentstepcheck";
console.log(capabilities().numeric_limits);
const policy = { version: "1.0", rules: [explain("called").example] };
console.log(listRules().length, validateRules(policy).rules);
console.log(schemaJson("trace"));
const run = '{"version":"1.0","events":[]}';
console.log(evaluate(run, policy, { strict: true, max_events: 1000 }).outcomes[0].code);
```

Use `validateConfig(policy)` to check a regression configuration. The optional final limits object accepts `strict`, `max_input_bytes`, `max_events`, `max_depth` and `max_rules` on validation, evaluation, assertions and comparisons. For default regression settings pass `undefined` before the limits. `schemaJson` returns the full JSON text to preserve large integer bounds.

## JavaScript

Save this example as `check.mjs` and run `node check.mjs`. The policy requires a lookup before a refund and checks for failed calls.

```js
import { assertMatches, evaluate } from "agentstepcheck";

const trace = {
  version: "1.0",
  events: [
    { type: "tool_call", id: "1", tool: "lookup", args: {}, success: true },
    { type: "tool_call", id: "2", tool: "refund", args: {}, success: true },
  ],
};
const policy = {
  version: "1.0",
  rules: [
    { before: { first: "lookup", second: "refund" } },
    { no_failed_calls: {} },
  ],
};

assertMatches(trace, policy);
console.log(evaluate(trace, policy).summary.passed); // 2
```

`assertMatches` throws if a check fails or lacks evidence. Use `evaluate` to inspect individual outcomes and `evaluateJunit` for JUnit XML.

## TypeScript

Save this example as `budget.mts`. A 101-token increase exceeds the allowed increase of 100 tokens.

```ts
import { compare, type Trace, type RegressionPolicy } from "agentstepcheck";

const baseline: Trace = {
  version: "1.0", events: [], usage: { input_tokens: 120, output_tokens: 80 },
};
const candidate: Trace = {
  ...baseline, usage: { input_tokens: 120, output_tokens: 181 },
};
const policy: RegressionPolicy = {
  version: "1.0", regression: { max_tokens_increase: 100 },
};

const report = compare(baseline, candidate, policy);
if (report.passed || report.tokens.delta !== 101) {
  throw new Error("Expected a 101-token increase");
}
console.log("Token increase", report.tokens.delta);
```

Use a TypeScript compiler with NodeNext module resolution to type-check the example. Node.js 24 or later can also run it directly with `node budget.mts`.

## Inputs and reports

- Pass traces as JSON-compatible objects or JSON strings. Policies also accept YAML strings. Read files into strings before calling the API.
- Use `compare` or `compareJunit` to track budget changes, new tools and increased failures.
- Use safe integers in objects. For larger counters, pass original JSON text to `evaluateJson` or `compareJson` and preserve the returned JSON text.
- For browsers, serve `index.js` and its sibling `pkg/` directory together over HTTP with the Wasm file served as `application/wasm`.

See the [API guide](https://github.com/SudathTennakoon/agentstepcheck/blob/main/bindings/README.md#api), [rule reference](https://github.com/SudathTennakoon/agentstepcheck/blob/main/crates/agentstepcheck-cli/README.md#rule-file-version-10) and [regression policies](https://github.com/SudathTennakoon/agentstepcheck/blob/main/docs/regression.md).
