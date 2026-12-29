"""Check all workflow recordings against their expected status and ordered diagnostics."""
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent


def verify(cli):
    cases = json.loads((ROOT / "manifest.json").read_text(encoding="utf-8"))
    meta = json.loads(subprocess.check_output([cli, "capabilities", "--format", "json"]))
    if not meta["strict_validation"] or not meta["offline"]:
        raise AssertionError("expected an offline engine with strict input support")
    for folder in sorted({ROOT / case["scenario"] for case in cases}):
        subprocess.run([cli, "validate-rules", folder / "rules.yaml", "--format", "json"],
                       stdout=subprocess.PIPE, check=True)
    for case in cases:
        folder = ROOT / case["scenario"]
        trace = folder / (case["trace"] + ".json")
        run = subprocess.run(
            [cli, "check", trace, "--rules", folder / "rules.yaml", "--strict", "--format", "json"],
            capture_output=True, encoding="utf-8",
        )
        if run.returncode != case["exit"]:
            raise AssertionError((trace, run.returncode, run.stderr))
        outcomes = json.loads(run.stdout)["outcomes"]
        problems = [o for o in outcomes if o["status"] != "passed"]
        if [o["code"] for o in problems] != case["codes"]:
            raise AssertionError((trace, problems))
        expected = "insufficient_evidence" if case["trace"] == "missing" else "failed"
        if any(o["status"] != expected for o in problems):
            raise AssertionError((trace, expected))
    print(f"{len(cases)} agent scenarios passed")


if __name__ == "__main__":
    verify(sys.argv[1])
