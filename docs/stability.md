# Compatibility targets for 1.0

Version 0.7 is a pre-release series. Its compatibility baseline is the published 0.6.0 API plus the [documented input changes](migration-0.7.md).

| Surface | Regression checks |
|---|---|
| Rust | Compile existing examples, all optional integrations, custom rules and default features. Keep the library independent of CLI and binding dependencies. |
| CLI | Preserve commands, exit codes, stdout and stderr separation, and default argument redaction. |
| Python and JS | Test installed archives, typed interfaces, strict validation, identical supported inputs and complete reports. |
| Documents | Keep trace and policy version 1.0. Test all bundled schemas and replay the shared rule corpus. |
| Results | Preserve ordered outcomes, stable codes, first decisive failure and explicit insufficient evidence. Human-readable messages may change. |

Consumers should tolerate additive fields in diagnostics and handle unknown variants of non-exhaustive Rust enums. Treat machine-readable numeric bounds as decimal strings. The evaluator remains local, synchronous and independent of credentials.

Before 1.0, compare exported Rust items and language signatures against the last release, confirm the platform matrix in [compatibility](compatibility.md), review downstream migration reports and resolve correctness regressions. The minimum-version CI job is a validation target. A long-term compiler support commitment requires review of optional dependencies as well as the default build.
