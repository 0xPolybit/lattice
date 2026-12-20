"""Exercise the impact report with two copies of the checked-in shop."""
import argparse
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()

    with tempfile.TemporaryDirectory(prefix="lattice-impact-") as temporary:
        folder = Path(temporary)
        base, candidate = folder / "base", folder / "candidate"
        for project in (base, candidate):
            shutil.copytree(ROOT / "examples" / "shop", project, ignore=shutil.ignore_patterns(".lattice"))
        report = folder / "impact.json"
        command = [
            sys.executable, str(ROOT / "scripts" / "ontology_impact.py"),
            "--binary", str(args.binary.resolve()), "--base", str(base),
            "--candidate", str(candidate), "--json", str(report),
        ]

        schema = candidate / "ontology.yaml"
        text = schema.read_text(encoding="utf-8")
        schema.write_text(text.replace("A small online shop.", "A shop that ships books."), encoding="utf-8")
        subprocess.run(command, check=True)
        cosmetic = json.loads(report.read_text(encoding="utf-8"))
        assert cosmetic["schema_changes"] == {"breaking": 0, "additive": 0, "cosmetic": 1}, cosmetic

        orders = candidate / "data" / "order.jsonl"
        text = orders.read_text(encoding="utf-8")
        orders.write_text(text.replace('"status":"shipped"', '"status":"pending"'), encoding="utf-8")
        result = subprocess.run(command, capture_output=True, text=True, check=False)
        raw_report = report.read_text(encoding="utf-8")
        changed = json.loads(raw_report)
        codes = {check["name"]: check["exit_code"] for check in changed["checks"]}
        assert result.returncode == 1 and not changed["passed"], result
        assert codes["Candidate record validation"] == 0, codes
        assert codes["Base questions on base records"] == 0, codes
        assert codes["Base questions on candidate records"] == 1, codes
        assert changed["checks"][-2]["failed_questions"] == [1, 2, 5], changed
        assert "ord-101" not in raw_report + result.stdout + result.stderr

        fixture = candidate / "competency-questions.json"
        questions = json.loads(fixture.read_text(encoding="utf-8"))
        questions["questions"] = [{
            "question": "Which orders are pending under the revised expectation?",
            "query": {"class": "Order", "where": ["status=pending"]},
            "expected": [{"id": "ord-100"}, {"id": "ord-101"}],
        }]
        fixture.write_text(json.dumps(questions), encoding="utf-8")
        result = subprocess.run(command, check=False)
        revised = json.loads(report.read_text(encoding="utf-8"))
        assert result.returncode == 1 and revised["questions"] == "modified", revised
        assert revised["checks"][-1]["exit_code"] == 0, revised


if __name__ == "__main__":
    main()
