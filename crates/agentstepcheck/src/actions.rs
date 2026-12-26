use serde_json::Value;
use std::collections::{HashMap, HashSet};

use crate::{Code, Decision, Event, Outcome, Redaction, Rule, Trace};

impl Rule<'_> {
    pub(crate) fn approvals(&self, trace: &Trace, tool: &str) -> Outcome {
        let mut decisions = HashMap::new();
        let mut found = false;
        for event in trace.events() {
            match event {
                Event::Approval(a) => {
                    decisions.insert(a.call_id.as_str(), a);
                }
                Event::ToolCall(call) if call.tool == tool => {
                    found = true;
                    let (code, reason) = match decisions.get(call.id.as_str()) {
                        None => (
                            Code::ApprovalRequired,
                            "no earlier decision for this call ID",
                        ),
                        Some(a) if a.decision == Decision::Denied => {
                            (Code::ApprovalDenied, "latest decision denied this call ID")
                        }
                        Some(a) if a.tool != call.tool || a.args != call.args => (
                            Code::ApprovalMismatch,
                            "tool or arguments differ from the approval",
                        ),
                        Some(_) => continue,
                    };
                    return self.problem(
                        code,
                        reason,
                        Some(call),
                        "prior approval matching ID, tool and arguments",
                        reason,
                    );
                }
                Event::ToolCall(_) => {}
            }
        }
        if found {
            self.passed()
        } else {
            self.absent(tool)
        }
    }

    pub(crate) fn unique_fields(
        &self,
        trace: &Trace,
        tool: &str,
        fields: &[&str],
        redaction: Redaction<'_>,
    ) -> Outcome {
        let mut seen = HashSet::new();
        let mut missing = None;
        for call in trace.calls().filter(|c| c.tool == tool) {
            let Some(tuple) = fields
                .iter()
                .map(|p| call.args.pointer(p))
                .collect::<Option<Vec<_>>>()
            else {
                missing.get_or_insert(call);
                continue;
            };
            // Store borrowed values. Clone a tuple only for an explicitly unredacted failure.
            if seen.contains(&tuple) {
                let actual = match redaction {
                    Redaction::HideArguments => Value::from("[REDACTED]"),
                    _ => Value::Array(
                        fields
                            .iter()
                            .zip(tuple)
                            .map(|(path, value)| redaction.argument(path, value))
                            .collect(),
                    ),
                };
                return self.problem(
                    Code::DuplicateAction,
                    "action fields repeated",
                    Some(call),
                    "distinct tuples",
                    actual,
                );
            }
            seen.insert(tuple);
        }
        if let Some(call) = missing {
            return self.problem(
                Code::MissingArgument,
                "action field did not resolve",
                Some(call),
                "all fields present",
                Value::Null,
            );
        }
        if seen.is_empty() {
            self.absent(tool)
        } else {
            self.passed()
        }
    }

    pub(crate) fn loops(&self, trace: &Trace, repetitions: usize, max_period: usize) -> Outcome {
        // Bound by the actual trace before doing any multiplication or allocation.
        let limit = max_period.min(trace.calls().count() / repetitions);
        if limit == 0 {
            return self.passed();
        }
        let mut positions = HashMap::new();
        let mut streaks = vec![(0usize, 0usize); limit + 1];
        for (i, call) in trace.calls().enumerate() {
            let previous = positions
                .entry((&call.tool, &call.args))
                .or_insert_with(Vec::<usize>::new);
            // Each equal pair extends a run at offset p. A run of (r-1)*p
            // equal pairs proves r adjacent, identical blocks of length p.
            for &j in previous.iter().rev() {
                let period = i - j;
                if period > limit {
                    break;
                }
                let (next, count) = &mut streaks[period];
                *count = if *next == i { *count + 1 } else { 1 };
                *next = i + 1;
                if *count == (repetitions - 1) * period {
                    return self.problem(
                        Code::LoopDetected,
                        &format!("repeated block of {period} calls"),
                        Some(call),
                        format!("fewer than {repetitions} repetitions"),
                        serde_json::json!({"period":period,"repetitions":repetitions}),
                    );
                }
            }
            previous.push(i);
        }
        self.passed()
    }
}
