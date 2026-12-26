use serde_json::Value;

use crate::{Code, Error, Event, Outcome, Redaction, Report, Rule, Status, Trace};

/// A trusted, in-process Rust check. Implementations should be deterministic,
/// side-effect free and non-panicking. They can read the entire recording.
/// Names, messages and validation errors are public diagnostics. Use static,
/// non-sensitive text and attach argument evidence via [`CustomOutcome::at_argument`].
///
/// ```
/// use agentstepcheck::{CustomOutcome, CustomRule, Rule, RuleSet, Trace};
///
/// struct OncePerTool;
/// impl CustomRule for OncePerTool {
///     fn name(&self) -> &'static str { "custom.once_per_tool" }
///     fn evaluate(&self, trace: &Trace) -> CustomOutcome {
///         let mut seen = std::collections::HashSet::new();
///         if trace.calls().any(|c| !seen.insert(&c.tool)) {
///             CustomOutcome::failed("a tool was invoked twice")
///         } else {
///             CustomOutcome::passed("each tool ran at most once")
///         }
///     }
/// }
///
/// let checks = RuleSet::new().with_rule(Rule::MaxCalls(5)).with_custom(&OncePerTool);
/// let trace = Trace::new(vec![])?;
/// checks.assert_matches(&trace);
/// # Ok::<(), agentstepcheck::Error>(())
/// ```
pub trait CustomRule {
    /// Stable identifier beginning with `custom.` followed by ASCII letters,
    /// digits or underscores. Use the same name for all configurations of a rule.
    fn name(&self) -> &'static str;

    /// Reject invalid parameters before any rule in the set runs.
    fn validate(&self) -> Result<(), &'static str> {
        Ok(())
    }

    /// Check one recording. Report missing evidence explicitly.
    fn evaluate(&self, trace: &Trace) -> CustomOutcome;
}

/// A custom rule's decision. The evaluator resolves event IDs and applies
/// redaction to both sides of any argument diagnostic.
#[must_use]
pub struct CustomOutcome {
    status: Status,
    message: &'static str,
    evidence: Option<Evidence>,
}

struct Evidence {
    index: usize,
    argument: Option<(&'static str, Value)>,
}

impl CustomOutcome {
    /// Record a successful check.
    pub fn passed(message: &'static str) -> Self {
        Self {
            status: Status::Passed,
            message,
            evidence: None,
        }
    }

    /// Record a definite violation.
    pub fn failed(message: &'static str) -> Self {
        Self {
            status: Status::Failed,
            message,
            evidence: None,
        }
    }

    /// Record a missing observation that prevents a decision.
    pub fn insufficient(message: &'static str) -> Self {
        Self {
            status: Status::InsufficientEvidence,
            message,
            evidence: None,
        }
    }

    /// Identify an event by its zero-based position in [`Trace::events`].
    pub fn at(mut self, index: usize) -> Self {
        self.evidence = Some(Evidence {
            index,
            argument: None,
        });
        self
    }

    /// Attach an expected value and the observed argument at a JSON Pointer.
    /// The index refers to all events, including approvals. Missing values
    /// are reported as null. This does not change the decision.
    pub fn at_argument(
        mut self,
        index: usize,
        pointer: &'static str,
        expected: impl Into<Value>,
    ) -> Self {
        self.evidence = Some(Evidence {
            index,
            argument: Some((pointer, expected.into())),
        });
        self
    }

    fn into_outcome(
        self,
        rule: &'static str,
        trace: &Trace,
        redaction: Redaction<'_>,
    ) -> Result<Outcome, Error> {
        let invalid = |reason| Error::InvalidRule { rule, reason };
        if self.message.trim().is_empty() {
            return Err(invalid("empty diagnostic message"));
        }
        let mut outcome = Outcome {
            rule,
            status: self.status,
            code: match self.status {
                Status::Passed => Code::Passed,
                Status::Failed => Code::CustomViolation,
                Status::InsufficientEvidence => Code::CustomInsufficientEvidence,
            },
            message: self.message.into(),
            event_id: None,
            expected: Value::Null,
            actual: Value::Null,
        };
        if let Some(evidence) = self.evidence {
            let event = trace
                .events()
                .get(evidence.index)
                .ok_or_else(|| invalid("event index out of bounds"))?;
            outcome.event_id = Some(event.id().into());
            if let Some((pointer, expected)) = evidence.argument {
                if !crate::rule::valid_pointer(pointer) {
                    return Err(invalid("invalid argument JSON Pointer"));
                }
                let args = match event {
                    Event::ToolCall(call) => &call.args,
                    Event::Approval(approval) => &approval.args,
                };
                outcome.expected = redaction.argument(pointer, &expected);
                if let Some(actual) = args.pointer(pointer) {
                    outcome.actual = redaction.argument(pointer, actual);
                }
            }
        }
        Ok(outcome)
    }
}

enum Entry<'a> {
    BuiltIn(Rule<'a>),
    Custom(&'static str, &'a dyn CustomRule),
}

/// A reusable, ordered collection of built-in rules and borrowed custom rules.
/// For built-ins alone, [`Trace::evaluate`] also accepts a slice directly.
#[derive(Default)]
#[must_use]
pub struct RuleSet<'a> {
    entries: Vec<Entry<'a>>,
}

impl<'a> RuleSet<'a> {
    /// Start an empty set. Evaluation requires at least one check.
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a built-in check.
    pub fn with_rule(mut self, rule: Rule<'a>) -> Self {
        self.entries.push(Entry::BuiltIn(rule));
        self
    }

    /// Append an application-defined check.
    pub fn with_custom(mut self, rule: &'a dyn CustomRule) -> Self {
        self.entries.push(Entry::Custom(rule.name(), rule));
        self
    }

    /// Run in insertion order, hiding argument values.
    pub fn evaluate(&self, trace: &Trace) -> Result<Report, Error> {
        self.evaluate_with(trace, Redaction::default())
    }

    /// Validate the complete set before evaluation. No partial report is
    /// returned for invalid configuration or malformed custom diagnostics.
    pub fn evaluate_with(&self, trace: &Trace, redaction: Redaction<'_>) -> Result<Report, Error> {
        redaction.validate()?;
        if self.entries.is_empty() {
            return Err(Error::EmptyRules);
        }
        for entry in &self.entries {
            match entry {
                Entry::BuiltIn(rule) => rule.validate()?,
                Entry::Custom(name, rule) => {
                    if !name.strip_prefix("custom.").is_some_and(|s| {
                        !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    }) {
                        return Err(Error::InvalidRule {
                            rule: "custom",
                            reason: "expected a custom.<identifier> name",
                        });
                    }
                    rule.validate()
                        .map_err(|reason| Error::InvalidRule { rule: name, reason })?;
                }
            }
        }
        let mut outcomes = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            outcomes.push(match entry {
                Entry::BuiltIn(rule) => rule.run(trace, redaction),
                Entry::Custom(name, rule) => {
                    rule.evaluate(trace).into_outcome(name, trace, redaction)?
                }
            });
        }
        Ok(Report::new(trace, outcomes))
    }

    /// Panic at the test call site on invalid configuration, a violation or
    /// insufficient evidence. Diagnostics hide argument values by default.
    #[track_caller]
    pub fn assert_matches(&self, trace: &Trace) {
        match self.evaluate(trace) {
            Ok(report) if report.passed() => {}
            Ok(report) => panic!("{report}"),
            Err(error) => panic!("AgentStepCheck: {error}"),
        }
    }
}
