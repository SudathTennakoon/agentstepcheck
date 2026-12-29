# Interpreting a rule result

## Common conventions

A trace is an ordered list. Every attempted tool invocation counts exactly once, including a failed call or a call with unknown outcome. Approval events never count, change ordering, or override a prohibition. Names are case-sensitive and compared exactly. Whitespace-only names are invalid.

Each rule produces one outcome in input order. When several calls violate a rule, the report identifies the first decisive violation. An earlier unknown value does not hide a later proven violation. A missing event has no event ID. Aggregate counts and budgets describe the trace as a whole.

The outcome status is `passed`, `failed` or `insufficient_evidence`. The latter two both fail a test assertion. Invalid rule configurations return `Error::InvalidRule` and an empty batch returns `Error::EmptyRules`. The evaluator does not return a partial report for invalid configuration.

## Counts and presence

- `Called(t)` fails with `NotCalled` when the count is zero.
- `NeverCalled(t)` fails with `ForbiddenCall` at the first matching call and reports the total count.
- `CallCount(t, n)`, `MinCalls(n)` and `MaxCalls(n)` use equality, an inclusive lower bound and an inclusive upper bound respectively. Only the first filters by tool. A violation has code `CallCount`.
- On an empty trace each count is zero. Absence and zero-count checks pass.

## Order and outcomes

- `Before(a, b)` requires the first a to precede the first b. `After(a, b)` reverses the comparison. Unrelated calls may intervene. An early b cannot be repaired by a later b. Repetitions after the initial pair do not change the result. Equal tool names are invalid. An absent tool gives `MissingTool`, and reversed order gives `WrongOrder`.
- `Success(t)` checks every call to t. No such call gives `MissingTool`. `NoFailedCalls` checks all calls and passes on an empty trace. A false flag gives `CallFailed`. A missing or null flag gives `MissingOutcome` if no explicit failure was observed.

## Arguments and duplicates

Use JSON Pointer syntax relative to the `args` object. An empty pointer selects the whole object. A slash separates segments. Escape a literal slash as `~1` and a tilde as `~0`. For example, `/a~1b/0/~0key` selects the property named `~key` in the first item of the array named `a/b`. URI fragments and malformed escapes are invalid.

- `Argument(t, pointer, value)` requires exact `serde_json::Value` equality on every matching call. An unequal value gives `ArgumentMismatch`.
- `UniqueBy(t, pointer)` compares the selected values on all matching calls, including nonadjacent ones. A repetition gives `DuplicateValue`. Use a pointer such as `/order_id` to distinguish orders even when other arguments differ.
- Both rules require at least one call to t. No calls give `MissingTool`. An unresolved pointer, including an out-of-range array index, gives `MissingArgument` when there is no definite violation. An explicit JSON null is a value. It equals null and two nulls are duplicates.
- `NoDuplicateCalls` compares the complete pair of tool name and argument object. A repeat gives `DuplicateCall`. IDs, success, result and timing do not distinguish retries. Different tools with identical inputs are distinct. An empty trace passes.

Object key order is immaterial. Array order matters. Strings and numbers are distinct. Use integer monetary amounts and strings for identifiers that could exceed the exact integer range of a JSON parser.

### Large identifiers and numeric evidence

Record large identifiers as strings at the source, including in approvals and policies. For example, use `"record_id": "18446744073709551617"`. Converting a rounded number to a string later cannot recover the original digits. In JavaScript, use strings for integer identifiers beyond `Number.MAX_SAFE_INTEGER`.

In 0.6.0, two different numeric arguments outside the native integer range can compare equal, even in strict mode. This can affect approvals, duplicate detection and cross-call matching.

The 0.7 series accepts exact integers from −2⁶³ through 2⁶⁴−1. It rejects floating-point values with magnitude at least 2⁵³ in arguments, results and argument expectations, including nested values. At that magnitude floating point cannot distinguish every adjacent integer. Decimal and exponent forms remain binary floating point below the cutoff. This also applies to scientific notation such as `1e20`. Both default and strict validation apply the check before evaluation. The CLI reports invalid input or policy with exit code 2.

See [decimal equality](numeric-precision.md#decimal-equality-in-071) for the 0.7.1 parsing correction and examples of equivalent values.

## Usage

`MaxTokens`, `MaxCostMicros` and `MaxDurationMs` are inclusive. Exceeding a limit gives `BudgetExceeded`. Missing or null required counters give `MissingUsage`. All budgets use trace-level counters. Per-call durations cannot reconstruct elapsed time reliably.

Token checks require both input and output counts. The sum is computed in a wider integer. A total beyond the unsigned 64-bit range fails every supported limit and is reported as an exact decimal string. Other totals are JSON integers.

## Cross-call rules

`Flow::new(source, source_field, target, target_field)` specifies two distinct tool names and two JSON Pointers. The target pointer always reads the target arguments. Every target attempt is checked against only the preceding calls. Intervening tools and approval records are ignored. Missing targets give `MissingTool`. A target without an eligible earlier source gives `NoMatchingSource`, including a target that occurs before the first eligible source.

- `ArgumentFrom(flow)` checks whether a target argument appears among prior source arguments. An argument is observable even if the source invocation failed. Use `Success` as a separate rule when the source must succeed.
- `ResultFrom(flow)` reads the corresponding field of a successful source result. Only explicit `success: true` contributes a result. A failed call is skipped. Unknown success cannot supply a value.
- Without a correlation key, any eligible earlier value can match. For example, two searches may precede two emails sent in reverse order. A value may be reused. Pair the flow with a uniqueness check for one-time actions.
- `flow.by(source_key, target_key)` restricts the comparison to the latest eligible source with the same non-null key. Both key pointers read **arguments**, even in result rules. A later successful result with a missing field supersedes an older complete result for that key. An unknown or failed outcome never replaces a successful result.
- Unequal values give `PropagationMismatch`. An absent or null required value gives `MissingArgument` or `MissingResult`. If a source has unknown success and no successful source can establish the relation, the outcome can be `MissingOutcome`. In an unkeyed search, a known match suffices. If no value matches and an incomplete source could supply it, the evidence is insufficient. A missing source key similarly leaves an otherwise unmatched target inconclusive.

## Business comparisons

`CompareArgument(flow, op)` and `CompareResult(flow, op)` require `Flow::by` to prevent accidentally comparing unrelated transactions. They use the same source eligibility and missing-value rules as the corresponding propagation checks. The expression is always **target op source**. For example,

```rust
let limit = Flow::new("get_order", "/amount_cents", "refund", "/amount_cents")
    .by("/order_id", "/order_id");
trace.assert_compare_result(limit, Comparison::Le);
```

The six operators are `Eq`, `Ne`, `Lt`, `Le`, `Gt` and `Ge`. Comparisons widen signed and unsigned 64-bit JSON integers to `i128`. There is no floating-point conversion, string parsing or script execution. A false relation gives `ComparisonFailed`. Non-integer operands, including decimal numbers, give `NonInteger`. These rules compare individual calls and never sum amounts across targets.

## Approvals and duplicate actions

`Approved(tool)` requires the latest earlier decision referencing each invocation ID to be approved and to match the tool and complete argument object. This checks all attempts, including failures. A later denial revokes an earlier grant for that ID. A new matching grant can supersede a denial. No prior decision gives `ApprovalRequired`, a denial gives `ApprovalDenied` and a different tool or arguments give `ApprovalMismatch`. An approval cannot be reused for a retry with a different ID. Approval checks inspect a recording and cannot enforce runtime permissions or verify who wrote it.

`UniqueByFields(tool, fields)` compares tuples of selected argument values across the trace. For example, two refunds with the same order and reason give `DuplicateAction` even if their retry counters differ. Each tuple member uses structural JSON equality, including explicit nulls. Missing fields give `MissingArgument` unless a duplicate is proven. Empty lists, repeated pointers and malformed pointers are invalid. Both action rules require at least one target call or return `MissingTool`.

## Loops

`NoLoops { repetitions, max_period }` examines contiguous blocks of tool invocations. Each invocation is identified by its tool name and full arguments, regardless of success, result, ID or duration. Approval events are skipped. The threshold is inclusive, so three repetitions with a maximum period of two reject both `A A A` and `A B A B A B`. An intervening different call breaks the sequence.

The first completing event gives `LoopDetected`. The report includes the shortest matching period at that event and the repetition count. Thresholds below two and periods below one are invalid. An empty trace passes. For a trace of n calls the detector uses O(n) auxiliary space and examines at most O(n × max_period) pairs. Use a small period for long traces.

## Diagnostic codes

`Passed` indicates satisfaction. `MissingTool`, `MissingOutcome`, `MissingArgument`, `MissingResult` and `MissingUsage` mean insufficient evidence. All other codes above indicate violations. Compare structured codes and status in automation. The prose is intended for people.

## Application-defined rules

[Custom Rust rules](extensions.md#custom-rules) use names beginning with `custom.` and produce `Passed`, `CustomViolation` or `CustomInsufficientEvidence`. Each custom rule contributes one outcome in insertion order. Invalid configuration or diagnostics return `Error::InvalidRule`. The YAML loader accepts only the 22 built-in rule names.
