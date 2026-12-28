import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  assertMatches, compare, compareJson, compareJunit,
  evaluate, evaluateJson, evaluateJunit, fromOtlp, fromOtlpJson, validate,
} from "agentstepcheck";

const fixture = name => readFileSync(new URL(
  "../../../crates/agentstepcheck-cli/examples/" + name, import.meta.url,
), "utf8");
const good = fixture("pass.json");
const bad = fixture("fail.json");
const rules = fixture("rules.yaml");
const empty = { version: "1.0", events: [] };
const policy = (...rules) => ({ version: "1.0", rules });

test("validates text and objects and runs the 22 CLI checks in order", () => {
  assert.deepEqual(validate(good), { agent: "support", version: "1.0", events: 3, calls: 2 });
  const result = evaluate(JSON.parse(good), rules);
  assert.equal(result.passed, true);
  assert.equal(result.summary.passed, 22);
  assert.equal(result.outcomes[0].rule, "called");
  assert.deepEqual(result, JSON.parse(evaluateJson(good, rules)));
  assertMatches(good, rules);
});

test("violations are returned and can be asserted without exposing arguments", () => {
  const result = evaluate(bad, rules);
  assert.equal(result.passed, false);
  assert.deepEqual(result.summary, { passed: 6, failed: 16, insufficient_evidence: 0 });
  assert.equal(result.outcomes[19].code, "ApprovalMismatch");
  assert.throws(() => assertMatches(bad, rules), /ApprovalMismatch/);
  const xml = evaluateJunit(bad, rules);
  assert.match(xml, /failures="16"/);
  assert.doesNotMatch(JSON.stringify(result) + xml, /C-007|7200/);
});

test("uses object policies and keeps missing evidence separate", () => {
  const checks = policy({ max_tokens: { limit: 1 } });
  const result = evaluate(empty, checks);
  assert.equal(result.passed, false);
  assert.equal(result.outcomes[0].status, "insufficient_evidence");
  assert.throws(() => assertMatches(empty, checks), /MissingUsage/);
});

test("redacts expected and actual argument values, including Unicode", () => {
  const trace = { ...JSON.parse(good), agent: "顧客 🦀" };
  const checks = policy({ argument: { tool: "refund", field: "/customer_id", expected: "secret" } });
  const result = evaluate(trace, checks);
  assert.equal(result.agent, trace.agent);
  assert.equal(result.outcomes[0].actual, "[REDACTED]");
  assert.doesNotMatch(JSON.stringify(result), /secret|C-42/);
});

test("reports regressions, deltas and new tools", () => {
  assert.equal(compare(good, good).passed, true);
  assert.deepEqual(compare(empty, good).new_tools, ["get_order", "refund"]);
  const config = fixture("regression.yaml");
  const result = compare(good, bad, config);
  assert.equal(result.tokens.delta, 4800);
  assert.equal(result.summary.failed, 4);
  assert.deepEqual(result.new_failures, ["refund"]);
  assert.match(compareJunit(good, bad, config), /failures="4"/);
});

test("invalid inputs throw and parser errors omit snippets", () => {
  const safe = error => error instanceof Error && !error.message.includes("secret");
  for (const input of ["{", { ...empty, events: "secret" }, { ...empty, version: "secret" }]) {
    assert.throws(() => validate(input), safe);
  }
  for (const input of [
    policy(), policy({ secret: {} }), policy({ max_calls: { limit: "secret" } }),
    "version: '1.0'\nversion: '1.0'\nrules: [{called: {tool: x}}]",
  ]) {
    assert.throws(() => evaluate(good, input), safe);
  }
  assert.throws(() => compare(good, bad, { version: "1.0", regression: { max_calls_increase: null } }));
  assert.throws(() => validate({ ...empty, usage: { input_tokens: undefined } }), TypeError);
});

test("never silently rounds large integers in the JavaScript API", () => {
  for (const value of [Infinity, NaN, 2 ** 53]) {
    assert.throws(() => validate({ ...empty, usage: { cost_micros: value } }), RangeError);
  }
  const exact = '{"version":"1.0","events":[],"usage":{"cost_micros":18446744073709551615}}';
  assert.throws(() => compare(exact, exact), RangeError);
  assert.match(compareJson(exact, exact), /"baseline":18446744073709551615/);
  assert.match(evaluateJson(exact, policy({ max_cost_micros: { limit: 1 } })), /18446744073709551615/);
});

test("converts OTLP recordings and checks the resulting trace", () => {
  const data = fixture("otlp/refund.json");
  const trace = fromOtlp(data);
  assert.deepEqual(trace, JSON.parse(fromOtlpJson(JSON.parse(data), "1234567890abcdef1234567890abcdef")));
  assert.equal(evaluate(trace, fixture("otlp/rules.yaml")).summary.passed, 3);
  assert.throws(() => fromOtlp(data, "bad"));
});

import { listRules, explain, schemaJson, validateConfig, validateRules } from "agentstepcheck";

const catalog = listRules();
assert.equal(catalog.length, 22);
for (const rule of catalog) {
  test("catalog and evaluator agree on " + rule.name, () => {
    const doc = policy(rule.example);
    assert.deepEqual(explain(rule.name), rule);
    assert.equal(validateRules(doc).rules, 1);
    const outcome = evaluate(empty, doc).outcomes[0];
    assert.equal(outcome.rule, rule.name);
    assert.ok(rule.diagnostic_codes.includes(outcome.code));
  });
}

test("all six schemas are readable offline", () => {
  for (const name of ["trace", "rules", "regression", "report", "comparison", "batch-report"]) {
    assert.equal(JSON.parse(schemaJson(name)).type, "object");
  }
  assert.throws(() => schemaJson("invalid"));
  assert.throws(() => explain("unknown"));
});

test("strict and bounded validation", () => {
  const ambiguous = '{"version":"1.0","events":[{"type":"tool_call","tool":"a","id":"a","args":{"x":1,"x":2}}]}';
  assert.equal(validate(ambiguous).calls, 1);
  assert.throws(() => validate(ambiguous, {strict:true}), /duplicate/);
  assert.throws(() => evaluate(good, rules, {max_rules: 21}));
  assert.throws(() => compare(good, bad, undefined, {max_events: 2}));
  assert.throws(() => validate(good, {unknown: true}));
  assert.throws(() => validate(good, {max_input_bytes: 5}));
  assert.equal(validateRules(rules, {max_rules: 22}).rules, 22);
});

test("independent policy validation rejects semantic errors", () => {
  assert.throws(() => validateRules(policy({unique_by: {tool:"a",field:"bad"}})), /rule 1/);
  assert.equal(validateConfig(fixture("regression.yaml")).valid, true);
  assert.throws(() => validateConfig({version:"1.0",regression:{deny_new_tools:false,deny_new_failures:false}}));
});
