# Changelog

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
