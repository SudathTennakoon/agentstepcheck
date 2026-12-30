# Changelog

## 0.7.1 — 2026-12-29

The [GitHub release](https://github.com/SudathTennakoon/agentstepcheck/releases/tag/v0.7.1) includes all nine distribution files and their [SHA-256 checksums](https://github.com/SudathTennakoon/agentstepcheck/releases/download/v0.7.1/SHA256SUMS). The [Rust library](https://crates.io/crates/agentstepcheck/0.7.1), [CLI](https://crates.io/crates/agentstepcheck-cli/0.7.1), [Python package](https://pypi.org/project/agentstepcheck/0.7.1/) and [JavaScript and TypeScript package](https://www.npmjs.com/package/agentstepcheck/v/0.7.1) reached their registries on 2026-12-30 UTC.

- Correct JSON decimal and exponent parsing in the Rust library, CLI, Python and JavaScript/Wasm, including embedded OpenTelemetry and Rig arguments. Distinct supported binary64 values could previously compare equal, and matching YAML expectations could fail.
- Replay original decimal recordings, especially approvals, duplicate checks, loops and cross-call flows. See the [migration guide](docs/migration-0.7.md). Integer limits, the floating-point cutoff, redaction and document versions are unchanged.

## 0.7.0 — 2026-12-29

Published the [Rust library](https://crates.io/crates/agentstepcheck/0.7.0), [CLI](https://crates.io/crates/agentstepcheck-cli/0.7.0), [Python package](https://pypi.org/project/agentstepcheck/0.7.0/) and [JavaScript and TypeScript package](https://www.npmjs.com/package/agentstepcheck/v/0.7.0). The [GitHub release](https://github.com/SudathTennakoon/agentstepcheck/releases/tag/v0.7.0) includes all nine distribution files and their [SHA-256 checksums](https://github.com/SudathTennakoon/agentstepcheck/releases/download/v0.7.0/SHA256SUMS).

- **Some recordings need migration.** Fixed a precision issue that could make distinct large integers match during approval checks, duplicate detection and comparisons across calls. Exact `i64` and `u64` integer tokens remain supported. Floating-point evidence with a magnitude of 2⁵³ or more is now invalid. Record large IDs as strings at the source. See the [migration guide](docs/migration-0.7.md).
- Added offline capability discovery in Rust, the CLI, Python, JavaScript and TypeScript. Two new schemas cover fatal execution errors and directory JSON Lines records, bringing the total to eight.
- Added optional strict validation and input limits for encoded OpenTelemetry and Rig arguments. Python and JavaScript callers can now set limits on OpenTelemetry imports.
- Added an optional `IntegerOutOfRange` reason to CLI JSON errors. Trace and policy documents retain version `1.0`.
- Expanded the shared test suite to 139 cases, added deterministic mutations and adjacent-integer checks, and included 30 recordings across ten agent workflows.

## 0.6.0 — 2026-12-28

Published the [Rust library](https://crates.io/crates/agentstepcheck/0.6.0), [CLI](https://crates.io/crates/agentstepcheck-cli/0.6.0), [Python package](https://pypi.org/project/agentstepcheck/0.6.0/) and [JavaScript and TypeScript package](https://www.npmjs.com/package/agentstepcheck/v/0.6.0). The [GitHub release](https://github.com/SudathTennakoon/agentstepcheck/releases/tag/v0.6.0) includes all nine distribution files and their SHA-256 checksums.

- Added CPython 3.10+ wheels for Linux (x86-64 and ARM64) and macOS (Intel and Apple Silicon). The Windows x64 wheel and source distribution remain available.
- Added optional strict JSON parsing, per-document limits and redacted validation diagnostics. Existing parser defaults and trace and policy version 1.0 remain available.
- Added independent rules and regression policy validation, local rule discovery, explanations and six bundled JSON schemas in Rust, the CLI, Python and JavaScript with TypeScript declarations.
- Added JSON Lines batch reports, optional directory recursion, fail-fast processing, new-file report output, summary and quiet modes, and JSON execution errors.
- Added AI agent guidance, six executable workflow examples, a shared conformance corpus and benchmarks up to 100,000 calls by default.
- Added browser checks and a manual build-only workflow for packaging, coverage and dependency review.

## 0.5.0 — 2026-12-27

Published the [Rust library](https://crates.io/crates/agentstepcheck/0.5.0), [CLI](https://crates.io/crates/agentstepcheck-cli/0.5.0), [Python package on PyPI](https://pypi.org/project/agentstepcheck/0.5.0/) and [JavaScript and TypeScript package on npm](https://www.npmjs.com/package/agentstepcheck/v/0.5.0) at version 0.5.0.

- Released PyO3 bindings for CPython 3.10 or later as a Windows x64 wheel and a source distribution. Install with `python -m pip install agentstepcheck==0.5.0`.
- Released a JavaScript ES module with a compiled WebAssembly engine and TypeScript declarations. Install with `npm install agentstepcheck@0.5.0`.
- Both packages support validation, all 22 built-in checks, regression comparisons, JUnit XML and OpenTelemetry import without a separate CLI installation.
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
