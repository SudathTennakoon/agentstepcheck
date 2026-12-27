import { compare, type Trace, type RegressionPolicy } from "agentstepcheck";

const baseline: Trace = {
  version: "1.0", events: [], usage: { input_tokens: 120, output_tokens: 80 },
};
const candidate: Trace = {
  ...baseline, usage: { input_tokens: 120, output_tokens: 181 },
};
const policy: RegressionPolicy = {
  version: "1.0", regression: { max_tokens_increase: 100 },
};

const report = compare(baseline, candidate, policy);
if (report.passed || report.tokens.delta !== 101) {
  throw new Error("Expected a 101-token increase");
}
console.log("Token increase", report.tokens.delta);
