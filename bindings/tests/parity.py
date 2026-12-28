"""Compare complete reports across the CLI, Python and Node on shared fixtures."""

import argparse
import json
from pathlib import Path
import subprocess

import agentstepcheck as asc

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "crates/agentstepcheck-cli/examples"


def read(name):
    return (FIXTURES / name).read_text(encoding="utf-8")


def run_json(args, directory, expected=0):
    process = subprocess.run(args, cwd=directory, stdout=subprocess.PIPE, encoding="utf-8")
    if process.returncode != expected:
        raise AssertionError(f"Expected exit {expected}, got {process.returncode}")
    return json.loads(process.stdout)


def verify_baseline(name, report):
    snapshot = ROOT / "tests/conformance/expected" / name
    expected = json.loads(snapshot.read_text(encoding="utf-8"))
    if report != expected:
        raise AssertionError(f"Report changed from the 0.5.0 reference for {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path, help="Path to the built AgentStepCheck CLI")
    parser.add_argument("--js-dir", type=Path, default=ROOT / "bindings/js",
                        help="Directory that can import the built npm package")
    options = parser.parse_args()
    cli = options.cli.resolve()
    node = run_json(["node", "--input-type=module", "-e", """
        import { evaluate, compare } from "agentstepcheck";
        import { readFileSync } from "node:fs";
        import { join } from "node:path";
        const read = name => readFileSync(join(process.argv[1], name), "utf8");
        const rules = read("rules.yaml");
        const good = read("pass.json");
        const bad = read("fail.json");
        console.log(JSON.stringify({
            "pass.json": evaluate(good, rules),
            "fail.json": evaluate(bad, rules),
            regression: compare(good, bad, read("regression.yaml")),
        }));
    """, FIXTURES], options.js_dir)

    for name, status in [("pass.json", 0), ("fail.json", 1)]:
        rust = run_json([cli, "check", name, "-r", "rules.yaml", "--format", "json"],
                        FIXTURES, status)
        verify_baseline(name, rust)
        # In-memory bindings have no file path to report.
        del rust["path"]
        if not rust == asc.evaluate(read(name), read("rules.yaml")) == node[name]:
            raise AssertionError(f"Rule reports differ for {name}")

    rust = run_json([cli, "compare", "pass.json", "fail.json", "-c", "regression.yaml",
                     "--format", "json"], FIXTURES, 1)
    verify_baseline("compare.json", rust)
    python = asc.compare(read("pass.json"), read("fail.json"), read("regression.yaml"))
    if not rust == python == node["regression"]:
        raise AssertionError("Regression reports differ")
    print("CLI, Python and JavaScript agree on passing, failing and regression reports.")


if __name__ == "__main__":
    main()
