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

export function validate(trace) {
  return decode(engine.validate(encode(trace)));
}

export function evaluateJson(trace, policy) {
  return engine.evaluate(encode(trace), encode(policy), false);
}

export function evaluate(trace, policy) {
  return decode(evaluateJson(trace, policy));
}

export function evaluateJunit(trace, policy) {
  return engine.evaluate(encode(trace), encode(policy), true);
}

export function assertMatches(trace, policy) {
  const report = evaluate(trace, policy);
  if (!report.passed) {
    const failures = report.outcomes.filter(item => item.status !== "passed");
    throw new Error(failures.map(item => item.rule + " [" + item.code + "]").join(", "));
  }
}

function comparison(baseline, candidate, policy, junit) {
  return engine.compare(encode(baseline), encode(candidate), junit,
    policy === undefined ? undefined : encode(policy));
}

export function compareJson(baseline, candidate, policy) {
  return comparison(baseline, candidate, policy, false);
}

export function compare(baseline, candidate, policy) {
  return decode(compareJson(baseline, candidate, policy));
}

export function compareJunit(baseline, candidate, policy) {
  return comparison(baseline, candidate, policy, true);
}

export function fromOtlpJson(document, traceId) {
  if (traceId !== undefined && typeof traceId !== "string") {
    throw new TypeError("Expected a hexadecimal trace ID");
  }
  return engine.from_otlp(encode(document), traceId);
}

export function fromOtlp(document, traceId) {
  return decode(fromOtlpJson(document, traceId));
}
