#!/usr/bin/env python3
"""Capture the two browser demo states from `lattice explore`."""
import argparse
import json
import re
import shutil
import subprocess
import tempfile
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "web/src/data/shop-demo.json"


def capture(binary, project):
    """What `lattice explore` answers for a project, with every record and its links."""
    server = subprocess.Popen(
        [str(binary), "explore", "--port", "0", "--no-open", "--read-only"],
        cwd=project, stdout=subprocess.PIPE, text=True, encoding="utf-8",
    )
    try:
        for line in server.stdout:
            found = re.search(r"(http://127\.0\.0\.1:\d+)/#token=(\w+)", line)
            if found:
                break
        else:
            raise SystemExit("lattice explore printed no address")
        address, token = found.groups()

        def get(route, **params):
            request = urllib.request.Request(
                f"{address}/api/{route}?{urllib.parse.urlencode(params)}", headers={"X-Lattice-Token": token},
            )
            with urllib.request.urlopen(request, timeout=30) as response:
                return json.load(response)

        rows = get("records", limit=500)["rows"]
        return {
            "project": get("project"),
            "questions": get("questions"),
            "checks": get("checks"),
            "records": [get("record", **{"class": row["class"], "id": row["id"]}) for row in rows],
        }
    finally:
        server.kill()
        server.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--check", action="store_true", help="Verify the committed capture")
    args = parser.parse_args()
    binary = args.binary.resolve()
    with tempfile.TemporaryDirectory(prefix="lattice-demo-") as temporary:
        project = Path(temporary) / "shop"
        shutil.copytree(ROOT / "examples/shop", project, ignore=shutil.ignore_patterns(".lattice"))
        original = capture(binary, project)
        # A fixed time, so that the capture is the same on every run.
        with (project / "data/order.jsonl").open("a", encoding="utf-8", newline="\n") as log:
            log.write('{"op":"put","class":"Order","id":"ord-101","attrs":{"status":"pending"},'
                      '"at":"2026-12-03T00:00:00Z","source":"example:shop"}\n')
        changed = capture(binary, project)
    data = json.dumps({"original": original, "changed": changed}, indent=2) + "\n"
    if args.check:
        if OUTPUT.read_text(encoding="utf-8") != data:
            raise SystemExit("The browser demo capture is stale. Run again without --check.")
    else:
        OUTPUT.write_text(data, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
