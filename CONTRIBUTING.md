# Contributing to AgentStepCheck

Use current stable Rust with rustfmt and Clippy. Run these commands from the workspace root.

The [language bindings](bindings/README.md) use a separate Cargo project and lockfile so normal Rust builds need no Python or Wasm tooling. When changing the evaluator, policies or reports, test the Python wheel and the JavaScript package against the CLI fixtures. Update the TypeScript declarations and compile the positive and negative type checks. Keep the two Cargo lockfiles, package versions and wasm-bindgen CLI pin in sync. Keep the licence copies under `bindings/` in sync with the root.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo fmt --manifest-path bindings/Cargo.toml -- --check
cargo test --workspace --all-features
cargo test --locked -p agentstepcheck --no-default-features
cargo test --locked -p agentstepcheck-cli --no-default-features
cargo test --locked -p agentstepcheck --features rig --test rig
cargo doc --workspace --all-features --no-deps
cargo run --example refund
cargo run --example audit
cargo run --example custom
cargo run --locked -p agentstepcheck --features rig --example rig
cargo bench --locked -p agentstepcheck --bench traces
cargo run --locked -p agentstepcheck-cli -- check crates/agentstepcheck-cli/examples/pass.json --rules crates/agentstepcheck-cli/examples/rules.yaml --format json
```

Keep assertions thin and implement behaviour in the non-panicking evaluator. For changes to a rule, cover success, failure and missing evidence where applicable. Document semantics and diagnostic codes in `docs/rules.md`.

With the Python package installed and the Wasm module built, run `cargo build --locked -p agentstepcheck-cli` and `python bindings/tests/parity.py target/debug/agentstepcheck`. On Windows use the `.exe` suffix. The parity check compares complete rule and regression reports, excluding the CLI's input file path.

Place synthetic recordings in `crates/agentstepcheck/tests/fixtures/` so packaged tests can load them. Never commit credentials or real customer data. Use paired passing and failing cases and include redaction checks for new report fields.

Keep tests independent of model providers and network services. Keep the root and both package copies of each licence in sync. Update the CLI rule mapping, command reference and executable tests when the core gains a rule.

Document changes to comparison policies, evidence handling and output in `docs/regression.md`. Cover threshold equality, missing data, privacy and CLI exit codes. Keep benchmark results separate from correctness checks.

For changes to custom rules or telemetry import, update `docs/extensions.md`. Exercise both feature configurations. Keep examples and fixtures local and synthetic. Test untrusted input without printing raw arguments or results.

For Rig changes, update [the Rig guide](docs/rig.md). Check that the local example still produces the JSON in `crates/agentstepcheck-cli/examples/rig/quote.json`. Keep Rig out of the default dependency graph.

## 0.7 verification

Use [AGENTS.md](AGENTS.md) for repository conventions and [the release checklist](docs/release-checklist.md) for packaging. With the local bindings installed, run `python examples/agents/verify.py target/debug/agentstepcheck`, `python tests/conformance/verify.py target/debug/agentstepcheck --schemas` and `python scripts/release_checks.py`. The optional schema check requires the development-only Python package jsonschema 4.18 or later. Run `python bindings/tests/browser.py` with a Chromium executable path to verify the local Wasm build. Keep examples and shared expected outcomes synchronized.

The conformance script checks capabilities, schema parity, directory JSON Lines, fatal JSON errors and 52,000 numeric boundary evaluations (24,000 integer and 28,000 binary64). Set `ASC_MUTATIONS=10000` and use `cargo test --locked -p agentstepcheck --features yaml,otlp --test robustness` for the extended deterministic mutation run. Each target can be run separately by name without external dependencies.
