"""Evaluate recorded agent behaviour locally with the AgentStepCheck Rust engine."""

import json
from typing import Any, Literal, TypedDict

from . import _native

Document = str | dict[str, Any]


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


def validate(trace: Document) -> Metadata:
    """Return recording metadata or raise ValueError for an invalid trace."""
    return json.loads(_native.validate(_encode(trace)))


def evaluate(trace: Document, policy: Document) -> Report:
    """Return a redacted report. Failed checks are ordinary outcomes."""
    return json.loads(_native.evaluate(_encode(trace), _encode(policy), False))


def evaluate_junit(trace: Document, policy: Document) -> str:
    """Return the rule results as a JUnit XML document."""
    return _native.evaluate(_encode(trace), _encode(policy), True)


def assert_matches(trace: Document, policy: Document) -> None:
    """Raise AssertionError on a violation or insufficient evidence."""
    report = evaluate(trace, policy)
    if not report["passed"]:
        raise AssertionError(", ".join(
            f"{item['rule']} [{item['code']}]" for item in report["outcomes"]
            if item["status"] != "passed"
        ))


def _compare(baseline: Document, candidate: Document, policy: Document | None, junit: bool) -> str:
    return _native.compare(
        _encode(baseline), _encode(candidate), junit,
        None if policy is None else _encode(policy),
    )


def compare(baseline: Document, candidate: Document, policy: Document | None = None) -> ComparisonReport:
    """Compare two runs. The default guards against new tools and increased failures."""
    return json.loads(_compare(baseline, candidate, policy, False))


def compare_junit(baseline: Document, candidate: Document, policy: Document | None = None) -> str:
    """Return regression results as a JUnit XML document."""
    return _compare(baseline, candidate, policy, True)


def from_otlp(export: Document, trace_id: str | None = None) -> dict[str, Any]:
    """Convert OTLP/JSON into a native trace, including sensitive arguments and results."""
    return json.loads(_native.from_otlp(_encode(export), trace_id))
