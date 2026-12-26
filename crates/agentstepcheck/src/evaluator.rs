use serde_json::Value;
use std::collections::HashSet;

use crate::{Code, Error, Outcome, Redaction, Report, Rule, Status, ToolCall, Trace};

impl Trace {
    /// Evaluate rules in order, hiding argument values. Empty or malformed rule sets return an error.
    pub fn evaluate(&self, rules: &[Rule<'_>]) -> Result<Report, Error> {
        self.evaluate_with(rules, Redaction::default())
    }

    /// Evaluate with an explicit argument visibility policy.
    pub fn evaluate_with(&self, rules: &[Rule<'_>], redaction: Redaction) -> Result<Report, Error> {
        if rules.is_empty() {
            return Err(Error::EmptyRules);
        }
        let outcomes = rules
            .iter()
            .map(|rule| {
                rule.validate()?;
                Ok(rule.run(self, redaction))
            })
            .collect::<Result<_, Error>>()?;
        Ok(Report::new(self, outcomes))
    }

    /// Evaluate one rule without panicking. Reports hide argument values by default.
    pub fn check(&self, rule: &Rule<'_>) -> Result<Outcome, Error> {
        rule.validate()?;
        Ok(rule.run(self, Redaction::default()))
    }
}

impl Rule<'_> {
    pub(crate) fn passed(&self) -> Outcome {
        Outcome {
            rule: self.name(),
            status: Status::Passed,
            code: Code::Passed,
            message: self.to_string(),
            event_id: None,
            expected: Value::Null,
            actual: Value::Null,
        }
    }

    pub(crate) fn problem(
        &self,
        code: Code,
        reason: &str,
        call: Option<&ToolCall>,
        expected: impl Into<Value>,
        actual: impl Into<Value>,
    ) -> Outcome {
        let status = match code {
            Code::MissingTool
            | Code::MissingOutcome
            | Code::MissingArgument
            | Code::MissingResult
            | Code::MissingUsage => Status::InsufficientEvidence,
            _ => Status::Failed,
        };
        Outcome {
            rule: self.name(),
            status,
            code,
            message: format!("{self} — {reason}"),
            event_id: call.map(|c| c.id.clone()),
            expected: expected.into(),
            actual: actual.into(),
        }
    }

    pub(crate) fn absent(&self, tool: &str) -> Outcome {
        self.problem(
            Code::MissingTool,
            "tool was not observed",
            None,
            tool,
            Value::Null,
        )
    }

    fn run(&self, trace: &Trace, redaction: Redaction) -> Outcome {
        let usage = trace.usage().copied().unwrap_or_default();
        match self {
            Self::ArgumentFrom(flow) | Self::ResultFrom(flow) => {
                return self.check_flow(trace, *flow, None, redaction);
            }
            Self::CompareResult(flow, op) | Self::CompareArgument(flow, op) => {
                return self.check_flow(trace, *flow, Some(*op), redaction);
            }
            Self::Approved(tool) => return self.approvals(trace, tool),
            Self::UniqueByFields(tool, fields) => {
                return self.unique_fields(trace, tool, fields, redaction);
            }
            Self::NoLoops {
                repetitions,
                max_period,
            } => return self.loops(trace, *repetitions, *max_period),
            Self::Called(tool) => {
                if !trace.calls().any(|c| c.tool == *tool) {
                    return self.problem(
                        Code::NotCalled,
                        "required call is absent",
                        None,
                        ">= 1",
                        0,
                    );
                }
            }
            Self::NeverCalled(tool) => {
                if let Some(call) = trace.calls().find(|c| c.tool == *tool) {
                    return self.problem(
                        Code::ForbiddenCall,
                        "forbidden call observed",
                        Some(call),
                        0,
                        trace.calls().filter(|c| c.tool == *tool).count(),
                    );
                }
            }
            Self::CallCount(tool, n) => {
                let count = trace.calls().filter(|c| c.tool == *tool).count();
                if count != *n {
                    return self.problem(
                        Code::CallCount,
                        "unexpected number of calls",
                        None,
                        *n,
                        count,
                    );
                }
            }
            Self::MaxCalls(n) | Self::MinCalls(n) => {
                let count = trace.calls().count();
                let upper = matches!(self, Self::MaxCalls(_));
                if (upper && count > *n) || (!upper && count < *n) {
                    return self.problem(
                        Code::CallCount,
                        "call count outside limit",
                        None,
                        *n,
                        count,
                    );
                }
            }
            Self::Before(a, b) => return self.order(trace, a, b),
            Self::After(a, b) => return self.order(trace, b, a),
            Self::Success(tool) => return self.success(trace, Some(tool)),
            Self::NoFailedCalls => return self.success(trace, None),
            Self::MaxTokens(limit) => {
                let tokens = usage
                    .input_tokens
                    .zip(usage.output_tokens)
                    .map(|(i, o)| u128::from(i) + u128::from(o));
                return self.budget(*limit, tokens);
            }
            Self::MaxCostMicros(limit) => {
                return self.budget(*limit, usage.cost_micros.map(u128::from));
            }
            Self::MaxDurationMs(limit) => {
                return self.budget(*limit, usage.duration_ms.map(u128::from));
            }
            Self::NoDuplicateCalls => {
                let mut seen = HashSet::new();
                for call in trace.calls() {
                    if !seen.insert((&call.tool, &call.args)) {
                        return self.problem(
                            Code::DuplicateCall,
                            "repeated tool and arguments",
                            Some(call),
                            "distinct calls",
                            redaction.argument(&call.args),
                        );
                    }
                }
            }
            Self::Argument(tool, field, expected) => {
                return self.arguments(trace, tool, field, Some(expected), redaction);
            }
            Self::UniqueBy(tool, field) => {
                return self.arguments(trace, tool, field, None, redaction);
            }
        }
        self.passed()
    }

    fn order(&self, trace: &Trace, first: &str, second: &str) -> Outcome {
        let Some((i, _)) = trace.calls().enumerate().find(|(_, c)| c.tool == first) else {
            return self.absent(first);
        };
        let Some((j, call)) = trace.calls().enumerate().find(|(_, c)| c.tool == second) else {
            return self.absent(second);
        };
        if i < j {
            self.passed()
        } else {
            self.problem(
                Code::WrongOrder,
                "first invocations out of order",
                Some(call),
                vec![first, second],
                vec![second, first],
            )
        }
    }

    fn budget(&self, limit: u64, total: Option<u128>) -> Outcome {
        match total {
            None => self.problem(
                Code::MissingUsage,
                "required usage counter missing",
                None,
                limit,
                Value::Null,
            ),
            Some(value) if value > u128::from(limit) => {
                // A sum of two u64 counters may exceed JSON's exact unsigned integer range.
                let actual = u64::try_from(value)
                    .map(Value::from)
                    .unwrap_or_else(|_| Value::from(value.to_string()));
                self.problem(Code::BudgetExceeded, "limit exceeded", None, limit, actual)
            }
            _ => self.passed(),
        }
    }

    fn success(&self, trace: &Trace, tool: Option<&str>) -> Outcome {
        let mut found = false;
        let mut missing = None;
        for call in trace
            .calls()
            .filter(|call| tool.is_none_or(|t| t == call.tool))
        {
            found = true;
            match call.success {
                Some(false) => {
                    return self.problem(
                        Code::CallFailed,
                        "recorded failure",
                        Some(call),
                        true,
                        false,
                    );
                }
                None => {
                    missing.get_or_insert(call);
                }
                Some(true) => {}
            }
        }
        if let Some(call) = missing {
            return self.problem(
                Code::MissingOutcome,
                "missing success flag",
                Some(call),
                true,
                Value::Null,
            );
        }
        if let Some(name) = tool
            && !found
        {
            return self.absent(name);
        }
        self.passed()
    }

    fn arguments(
        &self,
        trace: &Trace,
        tool: &str,
        field: &str,
        expected: Option<&Value>,
        redaction: Redaction,
    ) -> Outcome {
        let mut seen = HashSet::new();
        let mut found = false;
        let mut missing = None;
        for call in trace.calls().filter(|c| c.tool == tool) {
            found = true;
            let Some(value) = call.args.pointer(field) else {
                // Continue looking for a definite violation before reporting uncertainty.
                missing.get_or_insert(call);
                continue;
            };
            if let Some(want) = expected {
                if value != want {
                    return self.problem(
                        Code::ArgumentMismatch,
                        "argument differs",
                        Some(call),
                        redaction.argument(want),
                        redaction.argument(value),
                    );
                }
            } else if !seen.insert(value) {
                return self.problem(
                    Code::DuplicateValue,
                    "repeated argument",
                    Some(call),
                    "distinct values",
                    redaction.argument(value),
                );
            }
        }
        if !found {
            return self.absent(tool);
        }
        if let Some(call) = missing {
            return self.problem(
                Code::MissingArgument,
                "pointer did not resolve",
                Some(call),
                "present field",
                Value::Null,
            );
        }
        self.passed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_totals_are_evidence() {
        for rule in [
            Rule::MaxTokens(0),
            Rule::MaxDurationMs(0),
            Rule::MaxCostMicros(0),
        ] {
            assert_eq!(rule.budget(0, Some(0)).code, Code::Passed);
            assert_eq!(rule.budget(0, None).code, Code::MissingUsage);
            assert_eq!(rule.budget(0, Some(1)).code, Code::BudgetExceeded);
        }
    }

    #[test]
    fn largest_possible_sum_is_reported_exactly() {
        let sum = u128::from(u64::MAX) * 2;
        let result = Rule::MaxTokens(u64::MAX).budget(u64::MAX, Some(sum));
        assert_eq!(result.status, Status::Failed);
        assert_eq!(result.actual, "36893488147419103230");
    }
}
