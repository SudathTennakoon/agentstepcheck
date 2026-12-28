"""Exercise the installed Python wheel against the CLI's actual policies."""

import json
from pathlib import Path
import unittest
import xml.etree.ElementTree as ET

import agentstepcheck as asc

FIXTURES = Path(__file__).resolve().parents[2] / "crates/agentstepcheck-cli/examples"


def fixture(name):
    return (FIXTURES / name).read_text(encoding="utf-8")


GOOD = fixture("pass.json")
BAD = fixture("fail.json")
RULES = fixture("rules.yaml")
EMPTY = {"version": "1.0", "events": []}


def policy(*rules):
    return {"version": "1.0", "rules": list(rules)}


class BindingTests(unittest.TestCase):
    def test_metadata_and_all_builtin_rules(self):
        self.assertEqual(asc.validate(GOOD), {
            "version": "1.0", "agent": "support", "events": 3, "calls": 2,
        })
        result = asc.evaluate(json.loads(GOOD), RULES)
        self.assertTrue(result["passed"])
        self.assertEqual(result["summary"]["passed"], 22)
        self.assertIsNone(asc.assert_matches(GOOD, RULES))
        self.assertEqual(asc.validate(EMPTY)["events"], 0)

    def test_failure_is_a_report_and_assertions_raise(self):
        result = asc.evaluate(BAD, RULES)
        self.assertFalse(result["passed"])
        self.assertEqual(result["summary"], {
            "passed": 6, "failed": 16, "insufficient_evidence": 0,
        })
        self.assertEqual(result["outcomes"][19]["code"], "ApprovalMismatch")
        self.assertNotIn("C-007", json.dumps(result))
        with self.assertRaisesRegex(AssertionError, "ApprovalMismatch"):
            asc.assert_matches(BAD, RULES)
        xml = asc.evaluate_junit(BAD, RULES)
        self.assertEqual(len(ET.fromstring(xml).findall(".//failure")), 16)
        self.assertNotIn("C-007", xml)

    def test_missing_evidence_and_object_policy(self):
        checks = policy({"max_tokens": {"limit": 1}})
        result = asc.evaluate(EMPTY, checks)
        self.assertFalse(result["passed"])
        self.assertEqual(result["outcomes"][0]["status"], "insufficient_evidence")
        with self.assertRaisesRegex(AssertionError, "MissingUsage"):
            asc.assert_matches(EMPTY, checks)

    def test_argument_redaction_and_unicode(self):
        trace = json.loads(GOOD)
        trace["agent"] = "顧客 🦀"
        rules = policy({"argument": {"tool": "refund", "field": "/customer_id", "expected": "secret"}})
        result = asc.evaluate(trace, rules)
        self.assertEqual(result["agent"], trace["agent"])
        self.assertEqual(result["outcomes"][0]["actual"], "[REDACTED]")
        self.assertNotIn("secret", json.dumps(result))
        self.assertNotIn("C-42", json.dumps(result))

    def test_regression_thresholds_and_default(self):
        self.assertTrue(asc.compare(GOOD, GOOD)["passed"])
        self.assertEqual(asc.compare(EMPTY, GOOD)["new_tools"], ["get_order", "refund"])
        config = fixture("regression.yaml")
        report = asc.compare(GOOD, BAD, config)
        self.assertEqual(report["tokens"]["delta"], 4800)
        self.assertEqual(report["new_failures"], ["refund"])
        self.assertEqual(report["summary"]["failed"], 4)
        xml = asc.compare_junit(GOOD, BAD, config)
        self.assertEqual(len(ET.fromstring(xml).findall(".//failure")), 4)

    def test_large_counter_preserves_integer_precision(self):
        maximum = 2**64 - 1
        trace = dict(EMPTY, usage={"cost_micros": maximum})
        self.assertEqual(asc.compare(trace, trace)["cost_micros"]["candidate"], maximum)
        result = asc.evaluate(trace, policy({"max_cost_micros": {"limit": maximum - 1}}))
        self.assertFalse(result["passed"])

    def test_invalid_inputs_are_not_violations_or_secret_leaks(self):
        for bad in ["{", dict(EMPTY, version="secret"), dict(EMPTY, events="secret")]:
            with self.assertRaises(ValueError) as error:
                asc.validate(bad)
            self.assertNotIn("secret", str(error.exception))
        for bad in [policy(), policy({"secret": {}}), policy({"max_calls": {"limit": "secret"}}),
                    "version: '1.0'\nversion: '1.0'\nrules: [{called: {tool: x}}]"]:
            with self.assertRaises(ValueError) as error:
                asc.evaluate(GOOD, bad)
            self.assertNotIn("secret", str(error.exception))
        with self.assertRaises(ValueError):
            asc.compare(GOOD, BAD, {"version": "1.0", "regression": {"max_calls_increase": None}})
        with self.assertRaises(ValueError):
            asc.validate(dict(EMPTY, agent=float("nan")))

    def test_otlp_conversion_and_selection(self):
        data = fixture("otlp/refund.json")
        trace = asc.from_otlp(data)
        self.assertEqual(trace, asc.from_otlp(json.loads(data), "1234567890abcdef1234567890abcdef"))
        self.assertEqual(asc.evaluate(trace, fixture("otlp/rules.yaml"))["summary"]["passed"], 3)
        with self.assertRaises(ValueError):
            asc.from_otlp(data, "bad")


class DiscoveryTests(unittest.TestCase):
    def test_schemas(self):
        for name in ("trace", "rules", "regression", "report", "comparison", "batch-report"):
            self.assertEqual(asc.schema(name)["type"], "object")
        with self.assertRaises(ValueError):
            asc.schema("invalid")
        with self.assertRaises(ValueError):
            asc.explain("unknown")

    def test_catalog_count(self):
        self.assertEqual(len(asc.list_rules()), 22)

    def test_strict_limits(self):
        ambiguous = '{"version":"1.0","events":[{"type":"tool_call","tool":"a","id":"a","args":{"x":1,"x":2}}]}'
        self.assertEqual(asc.validate(ambiguous)["calls"], 1)
        with self.assertRaisesRegex(ValueError, "duplicate"):
            asc.validate(ambiguous, limits={"strict": True})
        with self.assertRaises(ValueError):
            asc.evaluate(GOOD, RULES, limits={"max_rules": 21})
        with self.assertRaises(ValueError):
            asc.compare(GOOD, BAD, limits={"max_events": 2})
        with self.assertRaises(ValueError):
            asc.validate(GOOD, limits={"max_input_bytes": 4})
        self.assertEqual(asc.validate_rules(RULES, limits={"max_rules": 22})["rules"], 22)

    def test_semantic_errors(self):
        with self.assertRaisesRegex(ValueError, "rule 1"):
            asc.validate_rules(policy({"before": {"first": "a", "second": "a"}}))
        self.assertTrue(asc.validate_config(fixture("regression.yaml"))["valid"])
        with self.assertRaises(ValueError):
            asc.validate_config({"version": "1.0", "regression": {
                "deny_new_tools": False, "deny_new_failures": False,
            }})


def catalog_case(info):
    def check(self):
        doc = policy(info["example"])
        self.assertEqual(asc.explain(info["name"]), info)
        self.assertEqual(asc.validate_rules(doc)["rules"], 1)
        outcome = asc.evaluate(EMPTY, doc)["outcomes"][0]
        self.assertEqual(outcome["rule"], info["name"])
        self.assertIn(outcome["code"], info["diagnostic_codes"])
    return check


for entry in asc.list_rules():
    setattr(DiscoveryTests, "test_catalog_" + entry["name"], catalog_case(entry))


if __name__ == "__main__":
    unittest.main()
