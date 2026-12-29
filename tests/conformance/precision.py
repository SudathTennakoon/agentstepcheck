"""Compare installed engines while preserving raw numeric evidence."""
import json
import math
import subprocess

import agentstepcheck as asc


POLICY = {"version": "1.0", "rules": [
    {"approved": {"tool": "lookup"}}, {"no_duplicate_calls": {}},
    {"unique_by": {"tool": "lookup", "field": "/id"}},
]}


def pairs():
    for boundary in (-(2**63), -(2**53), 2**53, 2**63, 2**64, 10**40):
        for x in range(boundary - 500, boundary + 500):
            yield x, x + 1, -2**63 <= x and x + 1 < 2**64

    # Generate adjacent binary64 values independently of the Rust decoder.
    for seed in (0.0, 2.0**-1022, 1e-100, 0.12345678901234567, 1.0, 1e15, 2.0**53):
        for sign in (-1, 1):
            x = sign * seed
            direction = 0.0 if seed == 2**53 else sign * math.inf
            for _ in range(500):
                y = math.nextafter(x, direction)
                yield x, y, abs(x) < 2**53
                x = y


def recording(a, b, *, second_call=True):
    def call(key, value):
        return {"type": "tool_call", "tool": "lookup", "id": key, "args": {"id": value}}

    approval = dict(call("review", a), type="approval", call_id="first", decision="approved")
    events = [approval, call("first", b)]
    if second_call:
        events.append(call("second", a))
    return json.dumps({"version": "1.0", "events": events}, separators=(",", ":"))


def verify_precision(js_dir):
    inputs = []
    for a, b, supported in pairs():
        raw = recording(a, b)
        expected = ["ApprovalMismatch", "Passed", "Passed"] if supported else None
        inputs.append([raw, expected])
        for strict in (False, True):
            try:
                report = asc.evaluate(raw, POLICY, limits={"strict": strict})
            except ValueError as exc:
                if expected is not None or "integer range" not in str(exc):
                    raise
            else:
                if [item["code"] for item in report["outcomes"]] != expected:
                    raise AssertionError((a, b, strict))

    # Preserve the original spelling, even if a native encoder would shorten it.
    examples = []
    for a, b, code in [
        ("9007199254740991.0", "9007199254740990.0", "ApprovalMismatch"),
        ("0.12345678901234567", "0.12345678901234568", "ApprovalMismatch"),
        ("0.1", "0.10000000000000001", "Passed"),
        ("-0.0", "0.0", "Passed"),
        ("1e0", "1.0", "Passed"),
    ]:
        raw = recording("A", "B", second_call=False).replace('"A"', a).replace('"B"', b)
        examples.append([raw, code])
        for strict in (False, True):
            for trace in (raw, json.loads(raw)):
                report = asc.evaluate(trace, POLICY, limits={"strict": strict})
                if report["outcomes"][0]["code"] != code:
                    raise AssertionError((a, b, strict))

    subprocess.run(["node", "--input-type=module", "-e", """
        import {evaluateJson} from 'agentstepcheck';
        import {strict as assert} from 'node:assert';
        let text = '';
        for await (const chunk of process.stdin) text += chunk;
        const [policy, inputs, examples] = JSON.parse(text);
        for (const [raw, code] of examples) {
            for (const strict of [false, true]) {
                for (const trace of [raw, JSON.parse(raw)]) {
                    const result = JSON.parse(evaluateJson(trace, policy, {strict}));
                    assert.equal(result.outcomes[0].code, code);
                }
            }
        }
        for (const [raw, expected] of inputs) {
            for (const strict of [false, true]) {
                const run = () => JSON.parse(evaluateJson(raw, policy, {strict}));
                if (expected === null) assert.throws(run, /integer range/);
                else assert.deepEqual(run().outcomes.map(item => item.code), expected);
            }
        }
    """], cwd=js_dir, input=json.dumps([POLICY, inputs, examples]), text=True, check=True)
    print(f"{len(inputs) * 4} numeric boundary evaluations passed across Python and JavaScript")
