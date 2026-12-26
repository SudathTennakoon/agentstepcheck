# Contributing to AgentStepCheck

Use current stable Rust with rustfmt and Clippy. Run these commands from the workspace root.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo doc --workspace --no-deps
cargo run --example refund
cargo run --example audit
cargo bench --locked -p agentstepcheck --bench traces
cargo run --locked -p agentstepcheck-cli -- check crates/agentstepcheck-cli/examples/pass.json --rules crates/agentstepcheck-cli/examples/rules.yaml --format json
```

Keep assertions thin and implement behaviour in the non-panicking evaluator. For changes to a rule, cover success, failure and missing evidence where applicable. Document semantics and diagnostic codes in `docs/rules.md`.

Place synthetic recordings in `crates/agentstepcheck/tests/fixtures/` so packaged tests can load them. Never commit credentials or real customer data. Use paired passing and failing cases and include redaction checks for new report fields.

Keep tests independent of model providers and network services. Keep the root and both package copies of each licence in sync. Update the CLI rule mapping, command reference and executable tests when the core gains a rule.

Document changes to comparison policies, evidence handling and output in `docs/regression.md`. Cover threshold equality, missing data, privacy and CLI exit codes. Keep benchmark results separate from correctness checks.
