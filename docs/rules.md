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

## Usage

`MaxTokens`, `MaxCostMicros` and `MaxDurationMs` are inclusive. Exceeding a limit gives `BudgetExceeded`. Missing or null required counters give `MissingUsage`. All budgets use trace-level counters. Per-call durations cannot reconstruct elapsed time reliably.

Token checks require both input and output counts. The sum is computed in a wider integer. A total beyond the unsigned 64-bit range fails every supported limit and is reported as an exact decimal string. Other totals are JSON integers.

## Diagnostic codes

`Passed` indicates satisfaction. `MissingTool`, `MissingOutcome`, `MissingArgument` and `MissingUsage` mean insufficient evidence. All other codes above indicate violations. Compare structured codes and status in automation. The prose is intended for people.
