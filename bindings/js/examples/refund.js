import { assertMatches, compare, evaluate } from "agentstepcheck";

const lookup = { type: "tool_call", id: "1", tool: "lookup", args: {}, success: true };
const refund = { type: "tool_call", id: "2", tool: "refund", args: {}, success: true };
const baseline = { version: "1.0", events: [lookup] };
const candidate = { version: "1.0", events: [lookup, refund] };
const policy = { version: "1.0", rules: [
  { called: { tool: "lookup" } },
  { approved: { tool: "refund" } },
] };

assertMatches(baseline, { version: "1.0", rules: [policy.rules[0]] });
const report = evaluate(candidate, policy);
if (report.passed) throw new Error("Expected an unapproved refund");
console.log("Refund check", report.outcomes[1].code);
console.log("New tools", compare(baseline, candidate).new_tools);
