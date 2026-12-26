# Contributing to AgentStepCheck

Use current stable Rust with rustfmt and Clippy. Run these commands from the workspace root.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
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

Place synthetic recordings in `crates/agentstepcheck/tests/fixtures/` so packaged tests can load them. Never commit credentials or real customer data. Use paired passing and failing cases and include redaction checks for new report fields.

Keep tests independent of model providers and network services. Keep the root and both package copies of each licence in sync. Update the CLI rule mapping, command reference and executable tests when the core gains a rule.

Document changes to comparison policies, evidence handling and output in `docs/regression.md`. Cover threshold equality, missing data, privacy and CLI exit codes. Keep benchmark results separate from correctness checks.

For changes to custom rules or telemetry import, update `docs/extensions.md`. Exercise both feature configurations. Keep examples and fixtures local and synthetic. Test untrusted input without printing raw arguments or results.

For Rig changes, update [the Rig guide](docs/rig.md). Check that the local example still produces the JSON in `crates/agentstepcheck-cli/examples/rig/quote.json`. Keep Rig out of the default dependency graph.
