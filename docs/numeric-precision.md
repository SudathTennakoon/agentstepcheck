# Numeric evidence in 0.7

The evaluator compares the values in a recording. In 0.6.0, an integer beyond the range of the native JSON decoder could become a rounded floating-point value. Two different accounts could then satisfy the same approval. Duplicate and cross-call checks could also conflate distinct values. Strict duplicate-key detection alone cannot address this.

## What the evaluator accepts

| Representation in arguments, results and argument expectations | Contract |
|---|---|
| Integer token without a decimal point or exponent | Exact from −9223372036854775808 through 18446744073709551615, inclusive |
| Decoded floating-point number | Finite with magnitude below 9007199254740992 (2⁵³) |
| String | Compared as text, including leading zeroes |
| Usage counter or budget | Existing unsigned 64-bit contract |

Both default and strict validation check nested values before evaluating any rule. An ambiguous value invalidates the recording even when no rule selects its field. The floating-point cutoff is deliberately conservative. At 2⁵³ a binary64 value and the next integer can share a representation. Overflowing integers can arrive at the Rust API already converted to floats.

For example, the raw integer `9007199254740993` is supported. The floating forms `9007199254740993.0` and `9007199254740993e0` are rejected. The integer endpoints remain valid. A measurement written as `1e20` also triggers the guard. Use an agreed smaller unit count or rescale measurements consistently, with the unit explicit in the field name. Use text if the exact digits must be retained without arithmetic.

## Remaining limits

Measurements still use floating-point arithmetic. Distinct decimal fractions can round to the same binary value even below the cutoff. The evaluator cannot restore digits discarded by a recorder or by an earlier parse. Use integer minor units for exact amounts. Cross-call numeric comparisons require integers. A string identifier works for equality, approval and correlation but cannot participate as an amount in a numeric comparison.

Use strings for identifiers in every language. Python can represent integers larger than the engine accepts. JavaScript objects reject unsafe integers and cannot preserve the distinction between `1` and `1.0`. Use the original JSON text for integer tokens beyond JavaScript's safe range and use `evaluateJson`, `compareJson` or `fromOtlpJson` when retaining exact JSON output. Avoid passing such output through an ordinary JavaScript number parser.

The packaged schemas describe structure. Enforce these representation rules with the evaluator. See [migration steps](migration-0.7.md).
