"""Check the installed bindings and CLI against the Rust library's test corpus."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import xml.etree.ElementTree as ET

import agentstepcheck as asc

ROOT = Path(__file__).resolve().parents[2]
CASES = ROOT / "crates/agentstepcheck/tests/fixtures/conformance.json"
EXAMPLES = ROOT / "crates/agentstepcheck-cli/examples"


def run(cli, js_dir, validate_schemas=False):
    validators = {}
    if validate_schemas:
        from jsonschema import Draft202012Validator
        for name in ["trace", "rules", "regression", "report", "comparison", "batch-report"]:
            schema = asc.schema(name)
            Draft202012Validator.check_schema(schema)
            validators[name] = Draft202012Validator(schema)

    def verify(name, doc):
        if validators:
            validators[name].validate(doc)

    data = json.loads(CASES.read_text(encoding="utf-8"))
    node = json.loads(subprocess.check_output([
        "node", "--input-type=module", "-e", """
        import {evaluate, listRules} from "agentstepcheck";
        import {readFileSync} from "node:fs";
        const corpus = JSON.parse(readFileSync(process.argv[1], "utf8"));
        const results = Object.entries(corpus).map(([name,group]) =>
          [name, group.cases.map(item => evaluate(item.trace, group.policy, {strict:true}))]);
        console.log(JSON.stringify({reports:Object.fromEntries(results), rules:listRules()}));
        """, str(CASES),
    ], cwd=js_dir, encoding="utf-8"))
    cli_rules = json.loads(subprocess.check_output([cli, "rules", "--format", "json"]))
    if not cli_rules == asc.list_rules() == node["rules"]:
        raise AssertionError("rule catalog mismatch")
    if set(data) != {rule["name"] for rule in cli_rules}:
        raise AssertionError("incomplete rule coverage")

    count = 0
    with tempfile.TemporaryDirectory(prefix="asc-conformance-") as work:
        for name, group in data.items():
            policy = group["policy"]
            verify("rules", policy)
            folder = Path(work) / name
            folder.mkdir()
            (folder / "rules.yaml").write_text(json.dumps(policy), encoding="utf-8")
            for i, case in enumerate(group["cases"]):
                verify("trace", case["trace"])
                (folder / f"{i:03}.json").write_text(json.dumps(case["trace"]), encoding="utf-8")
            process = subprocess.run([cli, "check", ".", "--strict", "--format", "json"],
                                     cwd=folder, stdout=subprocess.PIPE)
            if process.returncode != 1:
                raise AssertionError((name, process.returncode))
            batch = json.loads(process.stdout)
            verify("batch-report", batch)
            if batch["errors"] or len(batch["reports"]) != len(group["cases"]):
                raise AssertionError(name)
            for i, case in enumerate(group["cases"]):
                report = batch["reports"][i]
                verify("report", report)
                del report["path"]
                python = asc.evaluate(case["trace"], policy, limits={"strict": True})
                if not report == python == node["reports"][name][i]:
                    raise AssertionError((name, i, "report mismatch"))
                outcome = report["outcomes"][0]
                if (case["status"], case["code"]) != (outcome["status"], outcome["code"]):
                    raise AssertionError((name, i, "unexpected outcome"))
                xml = ET.fromstring(asc.evaluate_junit(case["trace"], policy))
                if int(xml.attrib["failures"]) != int(case["status"] != "passed"):
                    raise AssertionError((name, i, "JUnit status mismatch"))
                count += 1
    config = {"version": "1.0", "regression": {"max_tokens_increase": 0}}
    verify("regression", config)
    recordings = [(EXAMPLES / f"{name}.json").read_text(encoding="utf-8") for name in ("pass", "fail")]
    verify("comparison", asc.compare(*recordings, config))
    print(f"{count} rule cases agree across CLI, Python and JavaScript")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    parser.add_argument("--js-dir", type=Path, default=ROOT / "bindings/js")
    parser.add_argument("--schemas", action="store_true", help="also validate with jsonschema")
    options = parser.parse_args()
    run(options.cli.resolve(), options.js_dir.resolve(), options.schemas)
