import { compare, evaluate, validate, type Policy, type Rule, type Trace } from "agentstepcheck";

const trace: Trace = { version: "1.0", events: [] };
const policy: Policy = { version: "1.0", rules: [
  { argument: { tool: "search", field: "/ids", expected: [1, 2] } },
  { no_failed_calls: {} },
  { compare_result: {
    source: "lookup", source_field: "/paid", target: "refund", target_field: "/amount",
    source_key: "/id", target_key: "/id", op: "le",
  } },
] };
const passed: boolean = evaluate(trace, policy).passed;
const calls: number = validate(trace).calls;
const delta: number | string | null = compare(trace, trace).tokens.delta;

// @ts-expect-error the schema version is a string
validate({ version: 1, events: [] });
// @ts-expect-error exactly one rule per entry
const ambiguous: Rule = { max_calls: { limit: 1 }, min_calls: { limit: 1 } };
// @ts-expect-error correlation keys must appear as a pair
const partial: Rule = { argument_from: { source: "a", source_field: "/x", target: "b", target_field: "/x", source_key: "/id" } };
// @ts-expect-error a numeric limit cannot be a string
compare(trace, trace, { version: "1.0", regression: { max_tokens_increase: "5" } });
// @ts-expect-error tool name is mandatory
evaluate(trace, { version: "1.0", rules: [{ called: {} }] });

import { capabilities, fromOtlpJson, validateRules, validateConfig, listRules, schemaJson, explain } from "agentstepcheck";
const count: number = validateRules(policy, { max_rules: 10 }).rules;
const valid: true = validateConfig({version: "1.0", regression: {deny_new_tools: true}}).valid;
const entry: Rule = explain(listRules()[0].name).example;
const schema: string = schemaJson("rules");
const maximum: string = capabilities().numeric_limits.maximum_integer;
capabilities().schemas.map(schemaJson);
fromOtlpJson("{}", undefined, { strict: true });
// @ts-expect-error numeric bounds are strings to preserve all digits
const lossy: number = capabilities().numeric_limits.maximum_integer;
// @ts-expect-error depth must be a number
fromOtlpJson("{}", undefined, { max_depth: "10" });
evaluate(trace, policy, {strict: true, max_events: 5});
// @ts-expect-error strict is a boolean
validate(trace, {strict: "on"});
// @ts-expect-error only documented schemas are accepted
schemaJson("other");
