use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

use crate::{Code, Error, Outcome, Status, Summary, Trace};

/// Inclusive allowances over a baseline. Missing limits disable that metric.
/// By default new tools and increased per-tool failures are prohibited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RegressionPolicy {
    /// Maximum additional input plus output tokens.
    pub max_tokens_increase: Option<u64>,
    /// Maximum additional millionths of a currency unit.
    pub max_cost_micros_increase: Option<u64>,
    /// Maximum additional whole-run milliseconds.
    pub max_duration_ms_increase: Option<u64>,
    /// Maximum additional tool attempts.
    pub max_calls_increase: Option<u64>,
    /// Reject tools never invoked in the baseline.
    pub deny_new_tools: bool,
    /// Reject an increase in the number of failures for any tool.
    pub deny_new_failures: bool,
}

impl RegressionPolicy {
    /// Reject configurations that would skip every comparison.
    pub fn validate(&self) -> Result<(), Error> {
        if self.deny_new_tools
            || self.deny_new_failures
            || self.max_tokens_increase.is_some()
            || self.max_cost_micros_increase.is_some()
            || self.max_duration_ms_increase.is_some()
            || self.max_calls_increase.is_some()
        {
            Ok(())
        } else {
            Err(Error::EmptyPolicy)
        }
    }
}

impl Default for RegressionPolicy {
    fn default() -> Self {
        Self {
            max_tokens_increase: None,
            max_cost_micros_increase: None,
            max_duration_ms_increase: None,
            max_calls_increase: None,
            deny_new_tools: true,
            deny_new_failures: true,
        }
    }
}

// Keep the existing report convention for values outside serde_json's integer range.
fn exact(n: i128) -> Value {
    if let Ok(unsigned) = u64::try_from(n) {
        unsigned.into()
    } else if let Ok(signed) = i64::try_from(n) {
        signed.into()
    } else {
        n.to_string().into()
    }
}

fn counter<S: Serializer>(value: &Option<i128>, serializer: S) -> Result<S::Ok, S::Error> {
    value.map(exact).serialize(serializer)
}

/// A trace-wide measurement. Unknown values serialize as null. Integers outside
/// the i64/u64 JSON range serialize as exact decimal strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Change {
    /// Original total.
    #[serde(serialize_with = "counter")]
    pub baseline: Option<i128>,
    /// New total.
    #[serde(serialize_with = "counter")]
    pub candidate: Option<i128>,
    /// Candidate minus baseline, when both are known.
    #[serde(serialize_with = "counter")]
    pub delta: Option<i128>,
}

impl Change {
    fn new(baseline: Option<i128>, candidate: Option<i128>) -> Self {
        Self {
            baseline,
            candidate,
            delta: candidate.zip(baseline).map(|(c, b)| c - b),
        }
    }

    fn check(self, rule: &'static str, limit: u64) -> Outcome {
        let (status, code) = match self.delta {
            None => (Status::InsufficientEvidence, Code::MissingUsage),
            Some(d) if d > i128::from(limit) => (Status::Failed, Code::IncreaseExceeded),
            Some(_) => (Status::Passed, Code::Passed),
        };
        Outcome {
            rule,
            status,
            code,
            message: format!("{self}, allowed increase {limit}"),
            event_id: None,
            expected: limit.into(),
            actual: self.delta.map_or(Value::Null, exact),
        }
    }
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let show = |n: Option<i128>| n.map_or_else(|| "unknown".into(), |v| v.to_string());
        write!(
            f,
            "{} -> {} (delta {})",
            show(self.baseline),
            show(self.candidate),
            show(self.delta)
        )
    }
}

/// Counts for a single tool in one recording.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ToolStats {
    /// Attempts, regardless of outcome.
    pub calls: usize,
    /// Calls explicitly marked unsuccessful.
    pub failures: usize,
    /// Calls without a recorded success flag.
    pub unknown: usize,
}

/// Aggregate comparison. Tool names are case-sensitive and sorted.
/// No event IDs, argument values or results are needed for matching.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComparisonReport {
    /// Recorded baseline label.
    pub baseline_agent: Option<String>,
    /// Recorded candidate label.
    pub candidate_agent: Option<String>,
    /// Input plus output tokens.
    pub tokens: Change,
    /// Whole-run cost.
    pub cost_micros: Change,
    /// Whole-run elapsed time.
    pub duration_ms: Change,
    /// Total attempted calls, excluding approvals.
    pub calls: Change,
    /// Baseline observations keyed by tool name.
    pub baseline_tools: BTreeMap<String, ToolStats>,
    /// Candidate observations keyed by tool name.
    pub candidate_tools: BTreeMap<String, ToolStats>,
    /// Tools seen only in the candidate.
    pub new_tools: Vec<String>,
    /// Tools seen only in the baseline.
    pub removed_tools: Vec<String>,
    /// Tools with a proven increase in failures.
    pub new_failures: Vec<String>,
    /// Tools where missing outcomes could change the failure decision.
    pub uncertain_failures: Vec<String>,
    /// One outcome per enabled check.
    pub outcomes: Vec<Outcome>,
    /// Counts across enabled checks.
    pub summary: Summary,
    /// Whether all enabled checks passed.
    pub passed: bool,
}

impl ComparisonReport {
    /// Whether all enabled checks passed.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.passed
    }

    /// Serialize the comparison to a single JSON document.
    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }
}

fn tool_check(
    rule: &'static str,
    code: Code,
    violations: &[String],
    unknown: &[String],
) -> Outcome {
    let (status, code, message, tools) = if !violations.is_empty() {
        (
            Status::Failed,
            code,
            match code {
                Code::NewTool => "candidate invoked tools absent from baseline",
                _ => "candidate recorded more failures for these tools",
            },
            violations,
        )
    } else if !unknown.is_empty() {
        (
            Status::InsufficientEvidence,
            Code::MissingOutcome,
            "missing success flags",
            unknown,
        )
    } else {
        (
            Status::Passed,
            Code::Passed,
            "no regressions detected",
            violations,
        )
    };
    Outcome {
        rule,
        status,
        code,
        message: message.into(),
        event_id: None,
        expected: Value::Array(Vec::new()),
        actual: Value::from(tools.to_vec()),
    }
}

impl Trace {
    fn tool_stats(&self) -> (i128, BTreeMap<String, ToolStats>) {
        let mut tools = BTreeMap::<String, ToolStats>::new();
        let mut count = 0;
        for call in self.calls() {
            count += 1;
            let stats = match tools.get_mut(&call.tool) {
                Some(stats) => stats,
                None => tools.entry(call.tool.clone()).or_default(),
            };
            stats.calls += 1;
            match call.success {
                Some(false) => stats.failures += 1,
                None => stats.unknown += 1,
                Some(true) => {}
            }
        }
        (count, tools)
    }

    /// Compare this baseline with a candidate. An entirely disabled policy is invalid.
    /// Missing counters affect only enabled limits. A definite regression takes
    /// precedence over uncertain outcomes for other tools.
    ///
    /// ```
    /// use agentstepcheck::{RegressionPolicy, Trace};
    /// let baseline = Trace::new(vec![])?;
    /// let candidate = Trace::from_json(r#"{"version":"1.0","events":[
    ///   {"type":"tool_call","id":"a","tool":"send","args":{},"success":true}
    /// ]}"#)?;
    /// let policy = RegressionPolicy { max_calls_increase: Some(1), ..Default::default() };
    /// let report = baseline.compare(&candidate, &policy)?;
    /// assert_eq!(report.new_tools, ["send"]);
    /// assert!(!report.passed());
    /// # Ok::<(), agentstepcheck::Error>(())
    /// ```
    pub fn compare(
        &self,
        candidate: &Trace,
        policy: &RegressionPolicy,
    ) -> Result<ComparisonReport, Error> {
        policy.validate()?;
        let base = self.usage().copied().unwrap_or_default();
        let next = candidate.usage().copied().unwrap_or_default();
        // Two u64 counters always fit in a signed 128-bit difference.
        let tokens = Change::new(
            base.total_tokens().map(|n| n as i128),
            next.total_tokens().map(|n| n as i128),
        );
        let cost_micros = Change::new(
            base.cost_micros.map(i128::from),
            next.cost_micros.map(i128::from),
        );
        let duration_ms = Change::new(
            base.duration_ms.map(i128::from),
            next.duration_ms.map(i128::from),
        );
        let (before, baseline_tools) = self.tool_stats();
        let (after, candidate_tools) = candidate.tool_stats();
        let calls = Change::new(Some(before), Some(after));

        let mut new_tools = Vec::new();
        let mut new_failures = Vec::new();
        let mut uncertain_failures = Vec::new();
        for (name, current) in &candidate_tools {
            let previous = baseline_tools.get(name).copied().unwrap_or_default();
            if previous.calls == 0 {
                new_tools.push(name.clone());
            }
            // Compare the possible failure intervals [failed, failed + unknown].
            if current.failures > previous.failures + previous.unknown {
                new_failures.push(name.clone());
            } else if current.failures + current.unknown > previous.failures {
                uncertain_failures.push(name.clone());
            }
        }
        let removed_tools = baseline_tools
            .keys()
            .filter(|name| !candidate_tools.contains_key(*name))
            .cloned()
            .collect();

        let mut outcomes = Vec::new();
        for (rule, change, limit) in [
            ("max_tokens_increase", tokens, policy.max_tokens_increase),
            (
                "max_cost_micros_increase",
                cost_micros,
                policy.max_cost_micros_increase,
            ),
            (
                "max_duration_ms_increase",
                duration_ms,
                policy.max_duration_ms_increase,
            ),
            ("max_calls_increase", calls, policy.max_calls_increase),
        ] {
            if let Some(limit) = limit {
                outcomes.push(change.check(rule, limit));
            }
        }
        if policy.deny_new_tools {
            outcomes.push(tool_check("deny_new_tools", Code::NewTool, &new_tools, &[]));
        }
        if policy.deny_new_failures {
            outcomes.push(tool_check(
                "deny_new_failures",
                Code::NewFailure,
                &new_failures,
                &uncertain_failures,
            ));
        }
        let summary = Summary::count(&outcomes);
        Ok(ComparisonReport {
            baseline_agent: self.agent().map(str::to_owned),
            candidate_agent: candidate.agent().map(str::to_owned),
            tokens,
            cost_micros,
            duration_ms,
            calls,
            baseline_tools,
            candidate_tools,
            new_tools,
            removed_tools,
            new_failures,
            uncertain_failures,
            passed: summary.passed == outcomes.len(),
            outcomes,
            summary,
        })
    }

    /// Panic at the test call site if the candidate regressed or evidence was insufficient.
    #[track_caller]
    pub fn assert_no_regressions(&self, candidate: &Trace, policy: &RegressionPolicy) {
        match self.compare(candidate, policy) {
            Ok(report) if report.passed() => {}
            Ok(report) => panic!("{report}"),
            Err(error) => panic!("AgentStepCheck: {error}"),
        }
    }
}

impl fmt::Display for ComparisonReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "AgentStepCheck — Comparison Report (baseline -> candidate)"
        )?;
        writeln!(
            f,
            "Tokens: {}  Cost (micros): {}",
            self.tokens, self.cost_micros
        )?;
        writeln!(
            f,
            "Duration (ms): {}  Calls: {}",
            self.duration_ms, self.calls
        )?;
        writeln!(
            f,
            "New tools: {:?}  Removed tools: {:?}",
            self.new_tools, self.removed_tools
        )?;
        writeln!(
            f,
            "Increased failures: {:?}  Uncertain: {:?}",
            self.new_failures, self.uncertain_failures
        )?;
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
