use serde::Serialize;
use serde_json::Value;
use std::fmt;

/// Visibility of argument values in diagnostics. Trace data itself is never changed.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redaction<'a> {
    /// Hide actual and expected argument values.
    #[default]
    HideArguments,
    /// Include values in reports. Only use with trusted destinations.
    ShowArguments,
    /// Show arguments except these JSON Pointers relative to each argument object.
    /// Use only with trusted output. An empty pointer hides the entire object.
    HideFields(&'a [&'a str]),
}

impl Redaction<'_> {
    pub(crate) fn validate(self) -> Result<(), crate::Error> {
        if let Self::HideFields(fields) = self
            && (fields.is_empty() || fields.iter().any(|p| !crate::rule::valid_pointer(p)))
        {
            return Err(crate::Error::InvalidRedaction);
        }
        Ok(())
    }

    pub(crate) fn argument(self, path: &str, value: &Value) -> Value {
        let fields = match self {
            Self::HideArguments => return Value::from("[REDACTED]"),
            Self::ShowArguments => return value.clone(),
            Self::HideFields(fields) => fields,
        };
        // Compare whole encoded pointer segments. A diagnostic may show the
        // protected field itself, a child of it, or a larger containing object.
        if fields
            .iter()
            .any(|p| path == *p || path.strip_prefix(*p).is_some_and(|s| s.starts_with('/')))
        {
            return Value::from("[REDACTED]");
        }
        let mut shown = value.clone();
        for field in fields {
            if let Some(relative) = field.strip_prefix(path)
                && relative.starts_with('/')
                && let Some(secret) = shown.pointer_mut(relative)
            {
                *secret = Value::from("[REDACTED]");
            }
        }
        shown
    }
}

/// Three distinct evaluation outcomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The trace satisfies this rule.
    Passed,
    /// The trace contradicts this rule.
    Failed,
    /// Required evidence is missing.
    InsufficientEvidence,
}

/// Stable diagnostic code. JSON uses these exact variant names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum Code {
    /// Rule satisfied.
    Passed,
    /// A required tool never ran.
    NotCalled,
    /// A prohibited invocation occurred.
    ForbiddenCall,
    /// The observed call count violates the bound or exact count.
    CallCount,
    /// The tools occurred in the wrong order.
    WrongOrder,
    /// A tool needed for comparison was absent.
    MissingTool,
    /// An argument pointer could not be resolved.
    MissingArgument,
    /// An argument differed from the expectation.
    ArgumentMismatch,
    /// A call explicitly failed.
    CallFailed,
    /// A call had no recorded success flag.
    MissingOutcome,
    /// A required trace total was missing.
    MissingUsage,
    /// A recorded resource total exceeded its limit.
    BudgetExceeded,
    /// A tool and its inputs were repeated.
    DuplicateCall,
    /// A selected argument occurred twice.
    DuplicateValue,
    /// No eligible source preceded the target.
    NoMatchingSource,
    /// A required source result or result field was missing or null.
    MissingResult,
    /// No eligible source supplied the expected value.
    PropagationMismatch,
    /// The observed integer relation was false.
    ComparisonFailed,
    /// A comparison operand was not an exact JSON integer.
    NonInteger,
    /// No earlier decision referenced the call ID.
    ApprovalRequired,
    /// The latest decision for this call ID was a denial.
    ApprovalDenied,
    /// The decision covered a different tool or arguments.
    ApprovalMismatch,
    /// A selected tuple of action arguments was repeated.
    DuplicateAction,
    /// A contiguous sequence reached the repetition threshold.
    LoopDetected,
    /// The candidate exceeded an allowed increase.
    IncreaseExceeded,
    /// The candidate used a tool absent from the baseline.
    NewTool,
    /// At least one tool had more failures than in the baseline.
    NewFailure,
    /// An application-defined rule found a violation.
    CustomViolation,
    /// An application-defined rule could not establish the result.
    CustomInsufficientEvidence,
}

/// Result for one rule, with the first decisive event when applicable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outcome {
    /// Stable rule identifier.
    pub rule: &'static str,
    /// Disposition of the rule.
    pub status: Status,
    /// Machine-readable diagnostic.
    pub code: Code,
    /// Human-readable description and explanation.
    pub message: String,
    /// Relevant event, absent for aggregate checks or absent events.
    pub event_id: Option<String>,
    /// Expected value or constraint, subject to redaction.
    pub expected: Value,
    /// Observation, subject to redaction. Missing data is represented by null.
    pub actual: Value,
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self.status {
            Status::Passed => "PASS",
            Status::Failed => "FAIL",
            Status::InsufficientEvidence => "INSUFFICIENT",
        };
        write!(
            f,
            "{label} {} [{:?}] {}",
            self.rule, self.code, self.message
        )?;
        if let Some(id) = &self.event_id {
            write!(f, " (event {id:?})")?;
        }
        if self.status != Status::Passed && !(self.expected.is_null() && self.actual.is_null()) {
            write!(f, ", expected {}, observed {}", self.expected, self.actual)?;
        }
        Ok(())
    }
}

/// Counts of rule outcomes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Summary {
    /// Satisfied rules.
    pub passed: usize,
    /// Violations.
    pub failed: usize,
    /// Rules lacking sufficient observations.
    pub insufficient_evidence: usize,
}

/// Results in the order the rules were supplied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    /// Agent label from the trace.
    pub agent: Option<String>,
    /// Number of events including approvals.
    pub events: usize,
    /// One outcome per rule.
    pub outcomes: Vec<Outcome>,
    /// Totals for this run.
    pub summary: Summary,
}

impl Summary {
    pub(crate) fn count(outcomes: &[Outcome]) -> Self {
        let mut summary = Summary::default();
        for outcome in outcomes {
            match outcome.status {
                Status::Passed => summary.passed += 1,
                Status::Failed => summary.failed += 1,
                Status::InsufficientEvidence => summary.insufficient_evidence += 1,
            }
        }
        summary
    }
}

impl Report {
    pub(crate) fn new(trace: &crate::Trace, outcomes: Vec<Outcome>) -> Self {
        let summary = Summary::count(&outcomes);
        Self {
            agent: trace.agent().map(str::to_owned),
            events: trace.events().len(),
            outcomes,
            summary,
        }
    }

    /// True only when every rule has positive evidence of satisfaction.
    #[must_use]
    pub fn passed(&self) -> bool {
        !self.outcomes.is_empty() && self.outcomes.iter().all(|o| o.status == Status::Passed)
    }

    /// Serialize a report for CI or a consuming application.
    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "AgentStepCheck — Evaluation Report")?;
        if let Some(agent) = &self.agent {
            writeln!(f, "Agent: {agent:?}")?;
        }
        writeln!(f, "Events: {}  Rules: {}", self.events, self.outcomes.len())?;
        for outcome in &self.outcomes {
            writeln!(f, "{outcome}")?;
        }
        write!(
            f,
            "Passed: {}  Failed: {}  Insufficient evidence: {}",
            self.summary.passed, self.summary.failed, self.summary.insufficient_evidence
        )
    }
}
