"""Compare installed engines without ever parsing the input IDs as JS Numbers."""
import json
import subprocess

import agentstepcheck as asc


POLICY = {"version": "1.0", "rules": [
    {"approved": {"tool": "lookup"}}, {"no_duplicate_calls": {}},
    {"unique_by": {"tool": "lookup", "field": "/id"}},
]}


def pairs():
    for boundary in (-(2**63), -(2**53), 2**53, 2**63, 2**64, 10**40):
        for x in range(boundary - 500, boundary + 500):
            yield x, x + 1


def recording(a, b):
    def call(key, value):
        return {"type": "tool_call", "tool": "lookup", "id": key, "args": {"id": value}}

    approval = dict(call("review", a), type="approval", call_id="first", decision="approved")
    return json.dumps({"version": "1.0", "events": [
        approval, call("first", b), call("second", a),
    ]}, separators=(",", ":"))


def verify_precision(js_dir):
    inputs = []
    for a, b in pairs():
        raw = recording(a, b)
        expected = ["ApprovalMismatch", "Passed", "Passed"] if -2**63 <= a and b < 2**64 else None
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

    subprocess.run(["node", "--input-type=module", "-e", """
        import {evaluateJson} from 'agentstepcheck';
        import {strict as assert} from 'node:assert';
        let text = '';
        for await (const chunk of process.stdin) text += chunk;
        const [policy, inputs] = JSON.parse(text);
        for (const [raw, expected] of inputs) {
            for (const strict of [false, true]) {
                const run = () => JSON.parse(evaluateJson(raw, policy, {strict}));
                if (expected === null) assert.throws(run, /integer range/);
                else assert.deepEqual(run().outcomes.map(item => item.code), expected);
            }
        }
    """], cwd=js_dir, input=json.dumps([POLICY, inputs]), text=True, check=True)
    print(f"{len(inputs) * 4} numeric boundary evaluations passed across Python and JavaScript")
