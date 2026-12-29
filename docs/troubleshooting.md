# Troubleshooting

| Symptom | Next check |
|---|---|
| IntegerOutOfRange | Recover the original ID, use a quoted string consistently, and [review large measurements](migration-0.7.md). |
| Unknown command such as validate-rules | Check `agentstepcheck --version` and which executable the shell resolves. Build the current checkout's CLI. |
| Invalid policy | Validate the policy on its own. Quote the version, use one rule per entry and check one-based rule positions. |
| Exit 1 with no failed outcomes | Inspect insufficient_evidence. Missing usage counters or unrecorded outcomes can explain it. |
| Exit 2 with JSON Lines | Check stderr and the per-file errors. Check whether a final directory summary arrived. |
| Existing output file | Choose a new destination. The CLI refuses to overwrite an existing report or recording. |
| Unexpected duplicate key | Inspect original JSON text. A parsed dictionary may already have discarded a value. |
| Large integer rejected in JavaScript | Keep the original JSON string. Use evaluateJson or compareJson and an exact numeric decoder. |
| Browser module fails to start | Serve the module and pkg directory together over HTTP with application/wasm for the binary. |
| Python installation attempts a source build | Verify the wheel matches the operating system, CPU and interpreter. Source builds require Rust and a linker. |
| Cargo link error about disk space | Check free space on the build and temporary drives. Set CARGO_TARGET_DIR for that shell to a volume with enough room. |

When requesting help, share version numbers, the command and a minimal synthetic recording with the same shape. Keep customer data, secrets, raw results and private paths out of public issues.
