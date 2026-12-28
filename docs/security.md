# Recording privacy and trust

## Trust boundaries

The evaluator processes supplied evidence offline. It cannot verify who recorded a trace, enforce authorization or detect every omitted call. Keep recording, policy approval and acceptance decisions under independent control. Treat tool output, agent labels, paths and custom messages as untrusted text when displaying them.

Use only reviewed custom Rust rules. They run in process with access to the full trace and may have side effects. Keep their static messages free of sensitive values. Use the structured argument evidence helpers for redaction.

## What appears in a report

By default, built-in diagnostics hide expected and actual argument values. Result-derived comparisons hide the result even when showing arguments. Names, valid event IDs, paths, counters, tool sets, JSON Pointers and agent labels can be visible. Avoid putting secrets in those fields. For Rust input errors use `Error::diagnostic()` at an untrusted logging boundary. The original typed error retains information for debugging.

`--show-arguments` reveals values. With that option, repeat `--redact /customer/email` for each protected pointer. Pointers are relative to each argument object. They do not automatically follow a value copied to a different path. Selective disclosure requires a trusted destination.

Trace serialization, imported recordings and observer examples contain raw data. Restrict access to both inputs and outputs. A new report file or import destination is created exclusively, with mode 0600 on Unix. On Windows choose a directory with appropriate access controls. Partial files can remain after an interrupted write. Keep outputs outside input directories.

## Resource controls

Use strict JSON parsing on original text and set byte, event, nesting and rule limits for untrusted inputs. The input byte bound applies separately to each file. A large number of files, large strings, repetition detection and deeply nested payloads may still consume considerable resources. Use process-level limits or isolation when handling untrusted workloads. See [production usage](production.md).

For reporting instructions see [SECURITY.md](../SECURITY.md).
