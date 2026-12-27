"""Run with the locally installed AgentStepCheck wheel."""

from agentstepcheck import assert_matches, compare, evaluate

lookup = {"type": "tool_call", "id": "1", "tool": "lookup", "args": {}, "success": True}
refund = {"type": "tool_call", "id": "2", "tool": "refund", "args": {}, "success": True}
baseline = {"version": "1.0", "events": [lookup]}
candidate = {"version": "1.0", "events": [lookup, refund]}
policy = {"version": "1.0", "rules": [
    {"called": {"tool": "lookup"}},
    {"approved": {"tool": "refund"}},
]}

assert_matches(baseline, {"version": "1.0", "rules": [{"called": {"tool": "lookup"}}]})
report = evaluate(candidate, policy)
assert not report["passed"]
print("Refund check", report["outcomes"][1]["code"])
print("New tools", compare(baseline, candidate)["new_tools"])
