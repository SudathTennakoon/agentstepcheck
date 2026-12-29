# Migrating to AgentStepCheck 0.7

## Retesting 0.7.0 recordings with 0.7.1

The published 0.7.0 packages can incorrectly approve a call for `9007199254740990.0` after approval of `9007199254740991.0`. Strict mode is also affected. Version 0.7.1 corrects JSON parsing. The trace and policy versions remain `"1.0"`.

Keep the original JSON and policies. Build 0.7.1 from this checkout and run the batch below against copies. Compare outcome codes and event IDs with the previous reports. Review approvals, argument expectations, duplicates, uniqueness, loops, propagation and correlation keys, including keys used for integer comparisons. Reimport original OpenTelemetry and Rig exports if their arguments contain decimals. Previously rounded exports may have lost digits. Recover those values from the authoritative source.

For the published 0.7.0 CLI use `cargo install agentstepcheck-cli --version 0.7.0 --locked` in a separate environment. Use the local executable below for 0.7.1.

## Check a representative batch

```sh
cargo build --locked -p agentstepcheck-cli
target/debug/agentstepcheck capabilities --format json
target/debug/agentstepcheck validate-rules rules.yaml --format json --error-format json
target/debug/agentstepcheck check traces/ --rules rules.yaml --strict --recursive --format jsonl --error-format json
```

Adapt the paths to your project. The final JSON Lines record gives the number of checked and invalid files. Inspect each invalid recording separately with `validate FILE --strict --error-format json`. A numeric range failure can include `error.reason` equal to `IntegerOutOfRange` with the existing `InvalidTrace` code and exit 2. A decoder can also reject a malformed or excessively large number earlier. Keep the original data for investigation.

## Migrating producers from 0.6.0

1. Recover the authoritative identifier from the upstream system. Do not stringify a previously rounded value.
2. Record `{"account":"18446744073709551617"}` in both the call and its approval. Use the same representation for results, correlation keys, baselines and policy expectations. Quote YAML identifiers explicitly.
3. Keep numeric counters and exact comparison amounts as integers. Review decimal or exponent measurements at or beyond ±2⁵³ using the [numeric contract](numeric-precision.md).
4. With strict imports, remove duplicate object keys at the recording source, including JSON inside encoded tool arguments. Check byte and nesting limits on the export and the embedded documents separately.
5. Capture a fresh recording, run the reviewed rules and compare it with a compatible baseline. Preserve previous approvals as historical evidence. A failed validation does not grant permission to retry a side effect.

Run the [large identifier workflow](../examples/agents/large-identifiers) for an example in which changing one digit produces `ApprovalMismatch`.
