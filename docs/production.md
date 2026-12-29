# Running checks in CI

Use the 0.7 CLI built from this checkout. Keep policies in a reviewed location, separate from recordings. Use an unused report path outside the input directory.

```sh
agentstepcheck validate-rules rules.yaml --format json --error-format json
agentstepcheck check traces/ --rules rules.yaml --strict --max-input-bytes 50000000 --max-events 100000 --max-depth 48 --max-rules 1000 --format jsonl --output run.jsonl --error-format json
```

These example bounds are starting points. Measure representative recordings before adopting a limit. With no flags the existing parser defaults apply.

| Control | Scope |
|---|---|
| strict | Detect duplicate keys in raw JSON objects, including escaped duplicates. YAML policy duplicate keys are already rejected. |
| max-input-bytes | Bound each file read to the limit plus one byte. String APIs check UTF-8 length after receiving input. |
| max-depth | Limit nested JSON containers, root counted as one. For policies this tightens the YAML parser's nesting budget. Existing parser ceilings remain. |
| max-events | Check the native trace's event array during a preliminary scan. Approvals count. Imports count selected calls during conversion. |
| max-rules | Check the decoded rules array before constructing rule specifications. |

Imports scan the outer document and separately check JSON encoded inside tool arguments. Byte and nesting limits apply independently to each document. Fields named `events` inside tool arguments do not count as trace events. Native objects may have lost duplicate fields before reaching the evaluator. For native Rust use `Trace::from_json_with`, `Trace::from_file_with` and `policy::parse_yaml_with` with `Limits`. Call `policy::validate_rules` or `policy::validate_config` on decoded policy documents.

## Directories and reports

Directory checks visit regular JSON files at the top level, or nested files with `--recursive`. Traversal skips symlink entries and sorts paths before evaluation. Keep explicit input paths trusted. Output paths are opened exclusively. Do not pipe a report back into the same directory.

For large runs, JSON Lines retains paths and aggregate counters and releases individual reports after writing them. Ordinary JSON and JUnit retain reports for the complete batch. `--summary-only` skips individual reports. `--quiet` preserves exit status and suppresses normal output. In either mode, use a detailed run to investigate invalid files. `--fail-fast` stops after the first unsuccessful recording. Counts cover only files visited.

Treat interrupted files, missing final directory summaries and exit 2 as incomplete results. Never accept a report solely because it contains some passing checks. See [diagnostics](diagnostics.md), [schemas](schemas.md), [security](security.md), [performance](performance.md) and [troubleshooting](troubleshooting.md).
