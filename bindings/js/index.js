import init, * as engine from "./pkg/engine.js";

// Load once at import time. Node uses the packaged file without a server.
if (typeof process !== "undefined" && process.versions?.node && import.meta.url.startsWith("file:")) {
  const { readFile } = await import("node:fs/promises");
  const bytes = await readFile(new URL("./pkg/engine_bg.wasm", import.meta.url));
  await init({ module_or_path: bytes });
} else {
  await init();
}

function checkNumber(value) {
  if (!Number.isFinite(value) || (Number.isInteger(value) && !Number.isSafeInteger(value))) {
    throw new RangeError("Expected a finite number within JavaScript's safe integer range. Use JSON text and the JSON result API for large integers.");
  }
}

function encode(input) {
  if (typeof input === "string") return input;
  if (!input || typeof input !== "object" || Array.isArray(input)) {
    throw new TypeError("Expected an object or JSON text");
  }
  // JSON.stringify normally drops undefined settings and turns NaN into null.
  return JSON.stringify(input, (_, value) => {
    if (typeof value === "number") checkNumber(value);
    if (["undefined", "function", "symbol", "bigint"].includes(typeof value)) {
      throw new TypeError("Expected JSON-compatible values");
    }
    return value;
  });
}

function decode(json) {
  return JSON.parse(json, (_, value) => {
    if (typeof value === "number") checkNumber(value);
    return value;
  });
}

function settings(limits = {}) {
  if (!limits || typeof limits !== "object" || Array.isArray(limits)) {
    throw new TypeError("Expected a limits object");
  }
  return encode(limits);
}

export function validateRules(policy, limits) {
  return decode(engine.validate_rules(encode(policy), settings(limits)));
}

export function validateConfig(policy, limits) {
  return decode(engine.validate_config(encode(policy), settings(limits)));
}

export function capabilities() {
  return decode(engine.capabilities());
}

export function listRules() {
  return decode(engine.list_rules());
}

export function explain(name) {
  const entry = listRules().find(rule => rule.name === name);
  if (!entry) throw new RangeError("Unknown rule");
  return entry;
}

export function schemaJson(name) {
  if (typeof name !== "string") throw new TypeError("Expected a schema name");
  return engine.schema(name);
}

export function validate(trace, limits) {
  return decode(engine.validate(encode(trace), settings(limits)));
}

export function evaluateJson(trace, policy, limits) {
  return engine.evaluate(encode(trace), encode(policy), false, settings(limits));
}

export function evaluate(trace, policy, limits) {
  return decode(evaluateJson(trace, policy, limits));
}

export function evaluateJunit(trace, policy, limits) {
  return engine.evaluate(encode(trace), encode(policy), true, settings(limits));
}

export function assertMatches(trace, policy, limits) {
  const report = evaluate(trace, policy, limits);
  if (!report.passed) {
    const failures = report.outcomes.filter(item => item.status !== "passed");
    throw new Error(failures.map(item => item.rule + " [" + item.code + "]").join(", "));
  }
}

function comparison(baseline, candidate, policy, junit, limits) {
  return engine.compare(encode(baseline), encode(candidate), junit, settings(limits),
    policy === undefined ? undefined : encode(policy));
}

export function compareJson(baseline, candidate, policy, limits) {
  return comparison(baseline, candidate, policy, false, limits);
}

export function compare(baseline, candidate, policy, limits) {
  return decode(compareJson(baseline, candidate, policy, limits));
}

export function compareJunit(baseline, candidate, policy, limits) {
  return comparison(baseline, candidate, policy, true, limits);
}

export function fromOtlpJson(document, traceId, limits) {
  if (traceId !== undefined && typeof traceId !== "string") {
    throw new TypeError("Expected a hexadecimal trace ID");
  }
  return engine.from_otlp(encode(document), settings(limits), traceId);
}

export function fromOtlp(document, traceId, limits) {
  return decode(fromOtlpJson(document, traceId, limits));
}
