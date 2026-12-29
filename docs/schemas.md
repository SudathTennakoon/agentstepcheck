# Offline JSON contracts

Use `agentstepcheck schema NAME` to print a self-contained Draft 2020-12 JSON Schema. Each file has an independent 1.0 suffix. The package version is separate. The [bundled files](../crates/agentstepcheck/schemas) are part of the Rust library so source distributions include them.

| Name | Input or output |
|---|---|
| trace | Native JSON recording with tool calls, approvals and optional usage |
| rules | Decoded YAML or JSON rule policy |
| regression | Decoded comparison configuration |
| report | Individual Rust, binding or CLI report. Rust serialization omits the computed passed flag and the CLI adds path. |
| comparison | Baseline and candidate statistics, changes, outcomes and counts |
| batch-report | Complete JSON directory output, including file errors |
| execution-error | Fatal CLI error on stderr with optional rule index or trace reason |
| jsonl-record | One checked file, invalid file or final summary in a directory JSON Lines stream |

Use `agentstepcheck capabilities --format json` to discover schema names and decimal-string numeric bounds. The [numeric contract](numeric-precision.md) distinguishes integer and floating representations that structural JSON Schema validation cannot distinguish.

Use `catalog::schema` in Rust, `schema` in Python or `schemaJson` in JavaScript. JavaScript returns text to preserve large bounds. The catalog describes rule parameters using JSON Schema, including paired keys. The extension `x-maximum-decimal` preserves an upper bound as text for consumers with narrow integers. It is an annotation. The evaluator enforces numeric limits, including platform-sized counts, as well as distinct tool names, identity uniqueness and enabled regression checks. Validate policies with the evaluator after structural checks.

Run `agentstepcheck rules --format json` for the whole catalog or `agentstepcheck explain compare_result --format json` for one entry. Use its example as a starting point. The schemas describe complete documents. The [diagnostics guide](diagnostics.md) describes the smaller summary and JSON Lines records.
