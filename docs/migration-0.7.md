# Migrating from 0.6.0 to 0.7.0

Build the candidate from this checkout. Keep the 0.6.0 installation and the original recordings available for comparison. Trace and policy documents retain version `"1.0"`.

## Check a representative batch

```sh
cargo build --locked -p agentstepcheck-cli
target/debug/agentstepcheck capabilities --format json
target/debug/agentstepcheck validate-rules rules.yaml --format json --error-format json
target/debug/agentstepcheck check traces/ --rules rules.yaml --strict --recursive --format jsonl --error-format json
```

Adapt the paths to your project. The final JSON Lines record gives the number of checked and invalid files. Inspect each invalid recording separately with `validate FILE --strict --error-format json`. A numeric range failure can include `error.reason` equal to `IntegerOutOfRange` with the existing `InvalidTrace` code and exit 2. A decoder can also reject a malformed or excessively large number earlier. Keep the original data for investigation.

## Fix the producer

1. Recover the authoritative identifier from the upstream system. Do not stringify a previously rounded value.
2. Record `{"account":"18446744073709551617"}` in both the call and its approval. Use the same representation for results, correlation keys, baselines and policy expectations. Quote YAML identifiers explicitly.
3. Keep numeric counters and exact comparison amounts as integers. Review decimal or exponent measurements at or beyond ±2⁵³ using the [numeric contract](numeric-precision.md).
4. With strict imports, remove duplicate object keys at the recording source, including JSON inside encoded tool arguments. Check byte and nesting limits on the export and the embedded documents separately.
5. Capture a fresh recording, run the reviewed rules and compare it with a compatible baseline. Preserve previous approvals as historical evidence. A failed validation does not grant permission to retry a side effect.

Run the [large identifier workflow](../examples/agents/large-identifiers) for an example in which changing one digit produces `ApprovalMismatch`.
