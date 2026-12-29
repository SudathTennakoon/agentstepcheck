"""Evaluate recorded agent behaviour locally with the AgentStepCheck Rust engine."""

import json
from typing import Any, Literal, TypedDict

from . import _native

Document = str | dict[str, Any]


class NumericLimits(TypedDict):
    minimum_integer: str
    maximum_integer: str
    maximum_safe_float_integer: str


class Capabilities(TypedDict):
    version: str
    trace_versions: list[str]
    policy_versions: list[str]
    builtin_rules: int
    offline: bool
    strict_validation: bool
    schemas: list[str]
    numeric_limits: NumericLimits


class Limits(TypedDict, total=False):
    strict: bool
    max_input_bytes: int
    max_events: int
    max_rules: int
    max_depth: int


class ValidConfig(TypedDict):
    valid: Literal[True]
    version: str


class ValidRules(ValidConfig):
    rules: int


class RuleInfo(TypedDict):
    name: str
    description: str
    parameters: dict[str, Any]
    required: list[str]
    example: dict[str, Any]
    diagnostic_codes: list[str]


class Metadata(TypedDict):
    version: str
    agent: str | None
    events: int
    calls: int


class Summary(TypedDict):
    passed: int
    failed: int
    insufficient_evidence: int


class Outcome(TypedDict):
    rule: str
    status: Literal["passed", "failed", "insufficient_evidence"]
    code: str
    message: str
    event_id: str | None
    expected: Any
    actual: Any


class _Results(TypedDict):
    passed: bool
    summary: Summary
    outcomes: list[Outcome]


class Report(_Results):
    agent: str | None
    events: int


class Change(TypedDict):
    baseline: int | str | None
    candidate: int | str | None
    delta: int | str | None


class ToolStats(TypedDict):
    calls: int
    failures: int
    unknown: int


class ComparisonReport(_Results):
    baseline_agent: str | None
    candidate_agent: str | None
    tokens: Change
    cost_micros: Change
    duration_ms: Change
    calls: Change
    baseline_tools: dict[str, ToolStats]
    candidate_tools: dict[str, ToolStats]
    new_tools: list[str]
    removed_tools: list[str]
    new_failures: list[str]
    uncertain_failures: list[str]


def _encode(document: Document) -> str:
    if isinstance(document, str):
        return document
    if not isinstance(document, dict):
        raise TypeError("expected a dictionary or JSON text")
    return json.dumps(document, allow_nan=False, ensure_ascii=False)


def _settings(limits: Limits | None) -> str:
    return json.dumps({} if limits is None else limits, allow_nan=False)


def validate_rules(policy: Document, *, limits: Limits | None = None) -> ValidRules:
    """Check policy structure and semantics without a trace."""
    return json.loads(_native.validate_rules(_encode(policy), _settings(limits)))


def validate_config(policy: Document, *, limits: Limits | None = None) -> ValidConfig:
    """Check a regression policy without a baseline or candidate."""
    return json.loads(_native.validate_config(_encode(policy), _settings(limits)))


def capabilities() -> Capabilities:
    """Discover the installed engine's schemas, numeric bounds and version."""
    return json.loads(_native.capabilities())


def list_rules() -> list[RuleInfo]:
    """Return all built-in rules and their parameter schemas."""
    return json.loads(_native.list_rules())


def explain(name: str) -> RuleInfo:
    """Describe one built-in rule."""
    for rule in list_rules():
        if rule["name"] == name:
            return rule
    raise ValueError("unknown rule")


def schema(name: str) -> dict[str, Any]:
    """Return a bundled JSON Schema."""
    return json.loads(_native.schema(name))


def validate(trace: Document, *, limits: Limits | None = None) -> Metadata:
    """Return recording metadata or raise ValueError for an invalid trace."""
    return json.loads(_native.validate(_encode(trace), _settings(limits)))


def evaluate(trace: Document, policy: Document, *, limits: Limits | None = None) -> Report:
    """Return a redacted report. Failed checks are ordinary outcomes."""
    return json.loads(_native.evaluate(_encode(trace), _encode(policy), False, _settings(limits)))


def evaluate_junit(trace: Document, policy: Document, *, limits: Limits | None = None) -> str:
    """Return the rule results as a JUnit XML document."""
    return _native.evaluate(_encode(trace), _encode(policy), True, _settings(limits))


def assert_matches(trace: Document, policy: Document, *, limits: Limits | None = None) -> None:
    """Raise AssertionError on a violation or insufficient evidence."""
    report = evaluate(trace, policy, limits=limits)
    if not report["passed"]:
        raise AssertionError(", ".join(
            f"{item['rule']} [{item['code']}]" for item in report["outcomes"]
            if item["status"] != "passed"
        ))


def _compare(baseline: Document, candidate: Document, policy: Document | None, junit: bool, limits: Limits | None) -> str:
    return _native.compare(
        _encode(baseline), _encode(candidate), junit, _settings(limits),
        None if policy is None else _encode(policy),
    )


def compare(baseline: Document, candidate: Document, policy: Document | None = None, *, limits: Limits | None = None) -> ComparisonReport:
    """Compare two runs. The default guards against new tools and increased failures."""
    return json.loads(_compare(baseline, candidate, policy, False, limits))


def compare_junit(baseline: Document, candidate: Document, policy: Document | None = None, *, limits: Limits | None = None) -> str:
    """Return regression results as a JUnit XML document."""
    return _compare(baseline, candidate, policy, True, limits)


def from_otlp(export: Document, trace_id: str | None = None, *, limits: Limits | None = None) -> dict[str, Any]:
    """Convert OTLP/JSON into a native trace, including sensitive arguments and results."""
    return json.loads(_native.from_otlp(_encode(export), _settings(limits), trace_id))
