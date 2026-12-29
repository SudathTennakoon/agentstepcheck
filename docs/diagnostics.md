# Diagnostics and exit codes

| Exit | Interpretation |
|---|---|
| 0 | Evaluation passed, or the requested command completed successfully. |
| 1 | At least one violation or insufficient evidence. |
| 2 | Invalid input, policy, usage, file or execution error. |

For a complete directory run, invalid files take precedence over failed checks. Read each outcome's `status`, `code` and `event_id`. Human messages can change. See [the rule reference](rules.md) and [regression guide](regression.md) for individual codes.

The optional `--error-format json` writes a fatal execution error to stderr as an object containing `error.category`, `error.code`, `error.message` and, for individual policy errors, a one-based `error.rule_index`. For a native trace error, an optional `error.reason` can identify `IntegerOutOfRange`, `DuplicateKey` or `LimitExceeded`. Use `error.code` as the primary classification. Some malformed numeric tokens fail decoding before a reason is available. Argument parsing errors remain text. A directory can contain invalid recordings. Those errors are reported in the batch itself.

Directory JSON Lines emits a checked report or a `path` and `error` object for each visited file, followed by one object with `checked`, `invalid` and `summary`. The latter contains counts for passed, failed and insufficient_evidence outcomes across valid files. A single-file check or comparison emits one JSON object. The summary-only form counts a comparison as one check operation. The ordinary JSON and JUnit contracts remain unchanged.
