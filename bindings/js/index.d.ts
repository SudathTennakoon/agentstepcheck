export type Json = null | boolean | number | string | readonly Json[] | { readonly [key: string]: Json };
export interface Usage {
  input_tokens?: number;
  output_tokens?: number;
  cost_micros?: number;
  duration_ms?: number;
}

interface BaseEvent {
  id: string;
  tool: string;
  args: { readonly [key: string]: Json };
}

export interface ToolCall extends BaseEvent {
  type: "tool_call";
  result?: Json;
  success?: boolean;
  duration_ms?: number;
}

export interface Approval extends BaseEvent {
  type: "approval";
  call_id: string;
  decision: "approved" | "denied";
}

export interface Trace {
  version: "1.0";
  events: readonly (ToolCall | Approval)[];
  agent?: string;
  usage?: Usage;
}

type Tool = { tool: string };
type Limit = { limit: number };
type Order = { first: string; second: string };
type Fields = { source: string; source_field: string; target: string; target_field: string };
type Keys = { source_key: string; target_key: string };
type Propagation = Fields & (Keys | { source_key?: never; target_key?: never });
type Comparison = Fields & Keys & {
  op: "eq" | "ne" | "lt" | "le" | "gt" | "ge" | "==" | "!=" | "<" | "<=" | ">" | ">=";
};

interface Parameters {
  called: Tool;
  never_called: Tool;
  call_count: Tool & { expected: number };
  max_calls: Limit;
  min_calls: Limit;
  before: Order;
  after: Order;
  argument: Tool & { field: string; expected: Json };
  success: Tool;
  no_failed_calls: Record<string, never>;
  max_tokens: Limit;
  max_cost_micros: Limit;
  max_duration_ms: Limit;
  no_duplicate_calls: Record<string, never>;
  unique_by: Tool & { field: string };
  argument_from: Propagation;
  result_from: Propagation;
  compare_argument: Comparison;
  compare_result: Comparison;
  approved: Tool;
  unique_by_fields: Tool & { fields: readonly string[] };
  no_loops: { repetitions: number; max_period: number };
}

/** A policy entry has exactly one rule name. */
export type Rule = {
  [K in keyof Parameters]: Pick<Parameters, K> & Partial<Record<Exclude<keyof Parameters, K>, never>>
}[keyof Parameters];

export interface Policy {
  version: "1.0";
  rules: readonly Rule[];
}

export interface RegressionPolicy {
  version: "1.0";
  regression: {
    max_tokens_increase?: number;
    max_cost_micros_increase?: number;
    max_duration_ms_increase?: number;
    max_calls_increase?: number;
    deny_new_tools?: boolean;
    deny_new_failures?: boolean;
  };
}

export interface Metadata {
  version: "1.0";
  agent: string | null;
  events: number;
  calls: number;
}

export interface Outcome {
  rule: string;
  status: "passed" | "failed" | "insufficient_evidence";
  code: string;
  message: string;
  event_id: string | null;
  expected: Json;
  actual: Json;
}

export interface Summary {
  passed: number;
  failed: number;
  insufficient_evidence: number;
}

interface Results {
  passed: boolean;
  outcomes: Outcome[];
  summary: Summary;
}

export interface Report extends Results {
  agent: string | null;
  events: number;
}

export interface Change {
  baseline: number | string | null;
  candidate: number | string | null;
  delta: number | string | null;
}

export interface ToolStats {
  calls: number;
  failures: number;
  unknown: number;
}

export interface ComparisonReport extends Results {
  baseline_agent: string | null;
  candidate_agent: string | null;
  tokens: Change;
  cost_micros: Change;
  duration_ms: Change;
  calls: Change;
  baseline_tools: Record<string, ToolStats>;
  candidate_tools: Record<string, ToolStats>;
  new_tools: string[];
  removed_tools: string[];
  new_failures: string[];
  uncertain_failures: string[];
}

export interface Limits {
  strict?: boolean;
  max_input_bytes?: number;
  max_events?: number;
  max_rules?: number;
  max_depth?: number;
}

export interface RuleInfo {
  name: keyof Parameters;
  description: string;
  parameters: Record<string, Json>;
  required: string[];
  example: Rule;
  diagnostic_codes: string[];
}

export function listRules(): RuleInfo[];
export function explain(name: string): RuleInfo;
export type SchemaName = "trace" | "rules" | "regression" | "report" | "comparison" | "batch-report" | "jsonl-record" | "execution-error";
export interface Capabilities {
  version: string;
  trace_versions: string[];
  policy_versions: string[];
  builtin_rules: number;
  offline: boolean;
  strict_validation: boolean;
  schemas: SchemaName[];
  numeric_limits: {
    minimum_integer: string;
    maximum_integer: string;
    maximum_safe_float_integer: string;
  };
}
export function capabilities(): Capabilities;
export function schemaJson(name: SchemaName): string;
export function validateRules(policy: Checks, limits?: Limits): { valid: true; version: "1.0"; rules: number };
export function validateConfig(policy: Regression, limits?: Limits): { valid: true; version: "1.0" };

type Recording = Trace | string;
type Checks = Policy | string;
type Regression = RegressionPolicy | string;
export function validate(trace: Recording, limits?: Limits): Metadata;
export function evaluate(trace: Recording, policy: Checks, limits?: Limits): Report;
export function evaluateJson(trace: Recording, policy: Checks, limits?: Limits): string;
export function evaluateJunit(trace: Recording, policy: Checks, limits?: Limits): string;
export function assertMatches(trace: Recording, policy: Checks, limits?: Limits): void;
export function compare(baseline: Recording, candidate: Recording, policy?: Regression, limits?: Limits): ComparisonReport;
export function compareJson(baseline: Recording, candidate: Recording, policy?: Regression, limits?: Limits): string;
export function compareJunit(baseline: Recording, candidate: Recording, policy?: Regression, limits?: Limits): string;
/** Contains unredacted tool inputs and results. */
export function fromOtlp(document: string | object, traceId?: string, limits?: Limits): Trace;
export function fromOtlpJson(document: string | object, traceId?: string, limits?: Limits): string;
