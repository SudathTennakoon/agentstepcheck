# Extending AgentStepCheck

The current checkout supports application-defined Rust rules and local imports from OpenTelemetry and [Rig](rig.md). All work with the same validated schema 1.0 trace. Use a path dependency while working from a neighbouring project and adjust the path to match your checkout.

```toml
[dev-dependencies]
agentstepcheck = { path = "../agentstepcheck/crates/agentstepcheck", features = ["otlp"] }
```

Omit `features = ["otlp"]` for custom rules alone. The CLI enables OpenTelemetry by default. Neither option adds a runtime dependency. The separate `rig` feature enables Rig Core in the library or CLI. All evaluation runs locally.

## Custom rules

The [refund example](../crates/agentstepcheck/examples/custom.rs) checks that each refund has approval and that the combined amount stays within a cap. Run `cargo run --locked --example custom` from the workspace root. The baseline passes. The second recording exceeds the cap at event `pay_a`, even though both approvals match.

For a smaller example, this rule enforces a duration limit on individual calls. It continues after a missing duration so that a later confirmed violation takes precedence.

```rust
use agentstepcheck::{CustomOutcome, CustomRule, Event, Rule, RuleSet, Trace};

struct CallTimeout(u64);

impl CustomRule for CallTimeout {
    fn name(&self) -> &'static str { "custom.call_timeout" }

    fn evaluate(&self, trace: &Trace) -> CustomOutcome {
        let mut unknown = None;
        for (index, event) in trace.events().iter().enumerate() {
            let Event::ToolCall(call) = event else { continue };
            match call.duration_ms {
                Some(ms) if ms > self.0 => {
                    return CustomOutcome::failed("call exceeded timeout").at(index);
                }
                None => { unknown.get_or_insert(index); }
                Some(_) => {}
            }
        }
        match unknown {
            Some(i) => CustomOutcome::insufficient("call duration missing").at(i),
            None => CustomOutcome::passed("all calls within timeout"),
        }
    }
}

fn check(trace: &Trace) -> Result<agentstepcheck::Report, agentstepcheck::Error> {
    let timeout = CallTimeout(250);
    RuleSet::new()
        .with_rule(Rule::MinCalls(1))
        .with_custom(&timeout)
        .with_rule(Rule::NoFailedCalls)
        .evaluate(trace)
}
```

A `RuleSet` owns its built-in rules and borrows custom implementations. It validates every rule before evaluation. Override `CustomRule::validate` to return a static explanation of invalid parameters. Use a stable `custom.` name followed by one or more ASCII letters, digits or underscores. Repeating a rule with different parameters is allowed.

| Decision | Report code | Effect on a test |
| --- | --- | --- |
| `CustomOutcome::passed(message)` | `Passed` | Pass |
| `CustomOutcome::failed(message)` | `CustomViolation` | Fail |
| `CustomOutcome::insufficient(message)` | `CustomInsufficientEvidence` | Fail |

Use `checks.evaluate(&trace)?` to get an ordered report or `checks.assert_matches(&trace)` to fail a Rust test. Invalid names, parameters, blank messages, out-of-bounds event indices and malformed pointers return `Error::InvalidRule` from evaluation. Empty sets return `Error::EmptyRules`.

### Evidence and privacy

- Use `trace.calls()` for tool attempts. Use `trace.events().iter().enumerate()` when attaching evidence. Indices include approvals.
- `.at(index)` attaches the event ID. `.at_argument(index, "/account/region", "EU")` also attaches a constraint and reads the actual value from that event's arguments. A missing pointer produces a null observation. The rule decides whether this means a violation or missing evidence.
- The evaluator hides both values by default. Use `evaluate_with` with the same `Redaction` options as built-in rules. Rule names, messages, validation errors and event IDs are public. Keep sensitive data out of them.
- Use only trusted Rust implementations. They access raw traces and run in the caller's process. Keep them deterministic, local and free of side effects. A panic in application code propagates to the caller. The CLI does not load executable code or custom rules from YAML.

## OpenTelemetry import

This adapter reads one local JSON export using the [OTLP JSON encoding](https://opentelemetry.io/docs/specs/otlp/#json-protobuf-encoding), [span fields and status codes](https://github.com/open-telemetry/opentelemetry-proto/blob/main/opentelemetry/proto/trace/v1/trace.proto) and [GenAI execute_tool attributes](https://github.com/open-telemetry/semantic-conventions-genai/blob/main/docs/gen-ai/registry/spans/gen_ai.execute_tool.md). It implements a subset for recorded tool calls. It does not collect spans, decode binary protobuf, retrieve external payloads or run tools.

From the repository root, choose an unused output path.

```sh
cargo run --locked -p agentstepcheck-cli -- import-otlp crates/agentstepcheck-cli/examples/otlp/refund.json -o target/imported.json
cargo run --locked -p agentstepcheck-cli -- check target/imported.json -r crates/agentstepcheck-cli/examples/otlp/rules.yaml --format json
```

The example imports two calls. Its three rules check order, success and the refund against the amount paid on the same order. For a batch containing multiple tool traces, append `--trace-id 1234567890abcdef1234567890abcdef` to the import command, replacing the example ID with your own.

In Rust, use `Trace::from_otlp_json(&text)?` or `Trace::from_otlp_json_for(&text, trace_id)?`. Both return `Result<Trace, OtlpError>`. Import errors omit payloads. Treat the full trace and any file written by the CLI as sensitive. The CLI opens a new file exclusively and requests owner-only permissions on Unix.

| Recorded field | Mapping |
| --- | --- |
| `resourceSpans[].scopeSpans[].spans[]` | Flatten resources and scopes in export order. Select `gen_ai.operation.name = execute_tool` |
| `traceId` | Nonzero 32-digit hexadecimal ID. Case-insensitive grouping prevents combining different runs |
| `spanId` | Nonzero 16-digit hexadecimal ID, lowercased for the event ID. Duplicate event IDs fail validation |
| `gen_ai.tool.name` | Required nonblank string, kept case-sensitive |
| `gen_ai.tool.call.arguments` | Required `kvlistValue` or `stringValue` containing a JSON object. Record an explicit empty object for a tool without arguments |
| `gen_ai.tool.call.result` | Optional structured or scalar value. String results remain strings |
| `status.code` | 1 means success, 2 means failure. 0 or omitted means unknown unless `error.type` records a failure. Explicit success with an error is rejected |
| `startTimeUnixNano`, `endTimeUnixNano` | Required start, optional end. Unsigned integers or decimal strings. Elapsed time is truncated to milliseconds. A negative duration is invalid |

Structured values support nested key-value lists, arrays, strings, booleans, signed 64-bit integers and finite doubles. Unsupported mapped values, duplicate attribute keys and malformed tool spans fail import. An empty selection produces `NoToolSpans`. Without a selector, multiple traces containing tool calls produce `MultipleTraces`.

Calls are ordered by start time, preserving export order for ties. Concurrent spans can overlap. Their order alone cannot establish that one operation completed before another started. A single span may represent several internal attempts. The importer records one call per matching span.

The importer leaves agent labels, approvals and run-wide usage absent. It does not sum individual span durations or infer budget counters. Rules requiring missing usage return insufficient evidence. Record approvals separately in native traces when testing approval policies.

### Bounded imports

Use `Trace::from_otlp_json_with(input, selected_id, limits)` with an optional trace ID. Strict mode checks both the envelope and JSON encoded in tool arguments. For Rig use `Trace::from_rig_json_with` or `Trace::from_rig_records_with`. Depth starts at one for each embedded document. Limits cannot reconstruct keys lost by an earlier decoder.
