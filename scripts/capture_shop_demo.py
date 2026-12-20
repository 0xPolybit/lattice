#!/usr/bin/env python3
"""Capture the two browser demo states from the real CLI."""
import argparse
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "web/src/data/shop-demo.json"


def capture(binary, project, *args, code=0):
    result = subprocess.run(
        [str(binary), *args], cwd=project, capture_output=True, text=True, encoding="utf-8",
    )
    if result.returncode != code:
        raise SystemExit(f"{args} exited {result.returncode}\n{result.stdout}{result.stderr}")
    return result.stdout.strip()


def snapshot(binary, project, test_code):
    validation = capture(binary, project, "check-data")
    query = capture(binary, project, "query", "Order", "--where", "status=pending", "--format", "json")
    questions = capture(binary, project, "test", "--question-numbers", code=test_code)
    return {
        "validation": validation,
        "pending": [record["id"] for record in json.loads(query)],
        "questions": questions.splitlines(),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--check", action="store_true", help="Verify the committed capture")
    args = parser.parse_args()
    binary = args.binary.resolve()
    with tempfile.TemporaryDirectory(prefix="lattice-demo-") as temporary:
        project = Path(temporary) / "shop"
        shutil.copytree(ROOT / "examples/shop", project, ignore=shutil.ignore_patterns(".lattice"))
        original = snapshot(binary, project, 0)
        capture(binary, project, "add", "record", "Order", "ord-101", "--attrs", '{"status":"pending"}')
        changed = snapshot(binary, project, 1)
    data = json.dumps({"original": original, "changed": changed}, indent=2) + "\n"
    if args.check:
        if OUTPUT.read_text(encoding="utf-8") != data:
            raise SystemExit("The browser demo capture is stale. Run again without --check.")
    else:
        OUTPUT.write_text(data, encoding="utf-8")


if __name__ == "__main__":
    main()
