# Compatibility

For the current checkout read [0.6 to 0.7 migration](migration-0.7.md) and [stability targets](stability.md).

## Migration from 0.5.0 to 0.6.0

Existing trace and policy files keep the string version `"1.0"`. No conversion is needed. The 22 built-in checks, custom Rust interfaces, public binding names, CLI exit codes and default report shapes are unchanged. Existing JSON parsing remains the default. Strict mode is opt-in. The CLI now omits raw duplicate IDs and unsupported version strings from invalid-trace diagnostics. Use status and code fields instead of matching messages.

## Try 0.7 from source

1. Build with `cargo build --locked -p agentstepcheck-cli`. Use the resulting executable under `target/debug`. For Rig add `--features rig`.
2. Run `validate-rules` or `validate-config` on your reviewed policies. Correct invalid pointers, identical ordered tools, invalid loop bounds or completely disabled comparisons.
3. Validate original JSON strings with `--strict`. Fix ambiguous records at the producer. Do not silently normalize duplicate fields.
4. Start with existing output modes. Adopt JSON Lines separately, updating the consumer to check the final summary and process exit code.
5. For Python use a new virtual environment and `python -m pip install ./bindings`. For JavaScript follow [the binding build instructions](../bindings/README.md). Keep the generated Wasm module and its wrapper from the same package version.

## Platform targets

| Interface | Target |
|---|---|
| Rust library and CLI | Current stable Rust on Windows, Linux and macOS. CI includes a proposed Rust 1.90 floor for default features. |
| Rig feature | Rig Core 0.47.2 requires Rust 1.97.1 or later. |
| Python | CPython 3.10+ using abi3. The manual wheel matrix targets Windows x64, Linux x64 and ARM64, and both Intel and Apple Silicon macOS. |
| JavaScript | Node.js 20+ ES modules. Node.js 24+ for running the TypeScript example directly. Browser initialization loads a sibling Wasm file. |
| TypeScript | NodeNext declarations, tested in this repository using TypeScript 5.9.3. |

Wheel targets are build goals, not a list of published artifacts. Check the release files before assuming a prebuilt wheel exists. Wasm counts and limits use 32-bit unsigned sizes. For larger exact counters use JSON text and the JSON result APIs. See [production settings](production.md) and [the changelog](../CHANGELOG.md).
