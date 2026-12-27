# Changelog

## 0.5.0 — 2026-12-27

[`agentstepcheck` 0.5.0](https://crates.io/crates/agentstepcheck/0.5.0) and [`agentstepcheck-cli` 0.5.0](https://crates.io/crates/agentstepcheck-cli/0.5.0) share the same policy decoder. The Python, JavaScript and TypeScript bindings are available as source builds only. This release does not include PyPI or npm packages.

- Added local Python bindings via PyO3 and an ES module backed by WebAssembly with TypeScript declarations. Both packages support validation, the 22 built-in checks, regression comparisons, JUnit XML and OpenTelemetry import.
- Moved the CLI's policy decoder into `agentstepcheck::policy`. The optional `yaml` feature lets Rust applications and the bindings reuse the CLI's YAML parsing and diagnostics. The default Rust library still builds without Python, WebAssembly or YAML dependencies.
- Kept trace schema 1.0, YAML policy version 1.0 and existing CLI commands compatible.

## 0.4.0 — 2026-12-26

[`agentstepcheck` 0.4.0](https://crates.io/crates/agentstepcheck/0.4.0) and [`agentstepcheck-cli` 0.4.0](https://crates.io/crates/agentstepcheck-cli/0.4.0) retain trace schema 1.0, YAML policy version 1.0 and all 22 built-in rules.

- Added `CustomRule`, `CustomOutcome` and `RuleSet` for application-specific Rust checks alongside the 22 built-in rules. Mixed reports use the existing redaction, JSON and JUnit support.
- Exposed `Trace::calls()` for iterating over attempted tool calls in recording order.
- Added offline conversion of OpenTelemetry GenAI tool spans from OTLP/JSON. Enable the library's `otlp` feature or use `import-otlp` in the default CLI. Use `--trace-id` to select one run from an export.
- Added opt-in `rig` support for Rig Core 0.47.2 in both crates. Import a completed `RecordBuffer`, typed effect records or a saved JSON array. The CLI's `import-rig` command writes a schema 1.0 trace for checking and regression testing.
- Both import commands require a new output file. They preserve recorded arguments and results, so protect the converted files as well as the originals.

## 0.3.1 — 2026-12-26

- Updated both crates.io READMEs with installation commands for 0.3.1 and working regression examples. The library and CLI behave the same as in 0.3.0.

## 0.3.0 — 2026-12-26

Published [`agentstepcheck` 0.3.0](https://crates.io/crates/agentstepcheck/0.3.0) and [`agentstepcheck-cli` 0.3.0](https://crates.io/crates/agentstepcheck-cli/0.3.0) on crates.io.

- Preserved trace schema 1.0 and all 22 existing behavioural rules.
- Added `Trace::compare`, `Trace::assert_no_regressions` and CLI `compare` with YAML policies, per-tool failures, tool changes and limits on increases in tokens, cost, duration and call count.
- Added JSON comparison reports and JUnit XML for comparisons and rule checks.
- Added selective JSON Pointer masks with `Redaction::HideFields` and repeatable CLI `--redact`. Arguments remain hidden by default. Rust types storing `Redaction` now need a lifetime, for example `Redaction<'static>` for static masks.
- Added synthetic parsing, evaluation and comparison benchmarks without new dependencies.

## CLI 0.1.0

- Added the `agentstepcheck` binary with `init`, `validate` and `check`.
- Exposed all 22 library rules through versioned YAML with text and JSON reports.
- Added deterministic directory checks, CI exit codes and opt-in argument visibility.
- Kept the Rust library at version 0.2.0 with its original dependencies.

## 0.2.0

- Added argument and result propagation checks with optional correlation keys.
- Added exact integer comparisons between related calls, including per-order refund limits.
- Added approval matching by call ID, tool and arguments, plus duplicate detection by multiple fields.
- Added configurable detection of consecutive repeated calls and sequences.
- Added a two-order audit example, synthetic fixtures and new diagnostic codes. The trace schema remains 1.0.

## 0.1.0

- Added local JSON trace loading, construction, validation and serialization for schema 1.0.
- Added 15 Rust assertions and corresponding non-panicking rules.
- Added ordered text and JSON reports with three outcomes and argument redaction.
- Included a refund example, five pairs of scenario fixtures and CI on three operating systems.
