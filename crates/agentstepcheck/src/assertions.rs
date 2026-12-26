use crate::{Comparison, Flow, Rule, Status, Trace};
use serde_json::Value;

impl Trace {
    /// Panic at the caller on invalid configuration, a violation, or insufficient evidence.
    #[track_caller]
    pub fn assert_rule(&self, rule: Rule<'_>) {
        match self.check(&rule) {
            Ok(outcome) if outcome.status == Status::Passed => {}
            Ok(outcome) => panic!("AgentStepCheck: {outcome}"),
            Err(error) => panic!("AgentStepCheck: {error}"),
        }
    }

    /// Every target argument matches a preceding source argument.
    #[track_caller]
    pub fn assert_argument_from(&self, flow: Flow<'_>) {
        self.assert_rule(Rule::ArgumentFrom(flow))
    }

    /// Every target argument matches a preceding successful result.
    #[track_caller]
    pub fn assert_result_from(&self, flow: Flow<'_>) {
        self.assert_rule(Rule::ResultFrom(flow))
    }

    /// Compare each target integer against the latest related source argument.
    #[track_caller]
    pub fn assert_compare_argument(&self, flow: Flow<'_>, op: Comparison) {
        self.assert_rule(Rule::CompareArgument(flow, op))
    }

    /// Compare each target integer against the latest related successful result.
    #[track_caller]
    pub fn assert_compare_result(&self, flow: Flow<'_>, op: Comparison) {
        self.assert_rule(Rule::CompareResult(flow, op))
    }

    /// Require a prior approval for the exact call ID, tool and arguments.
    #[track_caller]
    pub fn assert_approved(&self, tool: &str) {
        self.assert_rule(Rule::Approved(tool))
    }

    /// Require distinct tuples of selected arguments for the tool.
    #[track_caller]
    pub fn assert_unique_by_fields(&self, tool: &str, fields: &[&str]) {
        self.assert_rule(Rule::UniqueByFields(tool, fields))
    }

    /// Reject contiguous repeats of a tool call or sequence of calls.
    #[track_caller]
    pub fn assert_no_loops(&self, repetitions: usize, max_period: usize) {
        self.assert_rule(Rule::NoLoops {
            repetitions,
            max_period,
        })
    }

    /// Require at least one call.
    #[track_caller]
    pub fn assert_called(&self, tool: &str) {
        self.assert_rule(Rule::Called(tool))
    }

    /// Forbid all calls to this tool.
    #[track_caller]
    pub fn assert_never_called(&self, tool: &str) {
        self.assert_rule(Rule::NeverCalled(tool))
    }

    /// Require the exact number of calls, including failures.
    #[track_caller]
    pub fn assert_call_count(&self, tool: &str, expected: usize) {
        self.assert_rule(Rule::CallCount(tool, expected))
    }

    /// Require at most this many tool calls.
    #[track_caller]
    pub fn assert_max_calls(&self, limit: usize) {
        self.assert_rule(Rule::MaxCalls(limit))
    }

    /// Require at least this many tool calls.
    #[track_caller]
    pub fn assert_min_calls(&self, limit: usize) {
        self.assert_rule(Rule::MinCalls(limit))
    }

    /// Require both tools and compare their first invocations.
    #[track_caller]
    pub fn assert_before(&self, first: &str, second: &str) {
        self.assert_rule(Rule::Before(first, second))
    }

    /// Require the first tool's initial invocation to follow the second's.
    #[track_caller]
    pub fn assert_after(&self, first: &str, second: &str) {
        self.assert_rule(Rule::After(first, second))
    }

    /// Require a matching JSON value on every invocation of this tool.
    #[track_caller]
    pub fn assert_argument(&self, tool: &str, field: &str, expected: impl Into<Value>) {
        self.assert_rule(Rule::Argument(tool, field, expected.into()))
    }

    /// Require at least one invocation and success on every invocation of this tool.
    #[track_caller]
    pub fn assert_success(&self, tool: &str) {
        self.assert_rule(Rule::Success(tool))
    }

    /// Require a recorded success for each tool invocation.
    #[track_caller]
    pub fn assert_no_failed_calls(&self) {
        self.assert_rule(Rule::NoFailedCalls)
    }

    /// Require total input plus output tokens within this bound.
    #[track_caller]
    pub fn assert_max_tokens(&self, limit: u64) {
        self.assert_rule(Rule::MaxTokens(limit))
    }

    /// Require total cost within this bound in millionths of a currency unit.
    #[track_caller]
    pub fn assert_max_cost_micros(&self, limit: u64) {
        self.assert_rule(Rule::MaxCostMicros(limit))
    }

    /// Require total elapsed time within this bound in milliseconds.
    #[track_caller]
    pub fn assert_max_duration_ms(&self, limit: u64) {
        self.assert_rule(Rule::MaxDurationMs(limit))
    }

    /// Forbid repeated tool and argument combinations.
    #[track_caller]
    pub fn assert_no_duplicate_calls(&self) {
        self.assert_rule(Rule::NoDuplicateCalls)
    }

    /// Require distinct values at the pointer across all invocations of this tool.
    #[track_caller]
    pub fn assert_unique_by(&self, tool: &str, field: &str) {
        self.assert_rule(Rule::UniqueBy(tool, field))
    }
}
