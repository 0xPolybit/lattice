#!/usr/bin/env python3
"""Compare two checked-out Lattice projects using the same CLI."""
import argparse
import json
import re
import subprocess
from pathlib import Path


def change(base, candidate, filename):
    def read(project):
        path = project / filename
        return path.read_bytes() if path.exists() else None

    before, after = read(base), read(candidate)
    if before == after:
        return "unchanged"
    if before is None:
        return "added"
    if after is None:
        return "removed"
    return "modified"


def compare(binary, base, candidate, details):
    checks = []

    def run(name, project, *args):
        numbered = args[0] == "test" and not details
        if numbered:
            args = (*args, "--question-numbers")
        result = subprocess.run(
            [str(binary), *map(str, args)], cwd=project,
            capture_output=True, encoding="utf-8", errors="replace", check=False,
        )
        entry = {"name": name, "exit_code": result.returncode}
        if numbered:
            entry["failed_questions"] = [
                int(number) for number in re.findall(r"^FAIL question (\d+)$", result.stdout, re.M)
            ]
        if details:
            entry.update(stdout=result.stdout, stderr=result.stderr)
        checks.append(entry)
        return result

    diff = run("Schema compatibility", candidate, "diff", "--fail-on", "breaking",
               base / "ontology.yaml", candidate / "ontology.yaml")
    counts = re.search(r"(\d+) breaking, (\d+) additive, (\d+) cosmetic\s*\Z", diff.stdout)
    categories = ("breaking", "additive", "cosmetic")
    schema_changes = None
    if counts:
        schema_changes = dict(zip(categories, map(int, counts.groups())))
    elif diff.stdout == "No changes.\n":
        schema_changes = dict.fromkeys(categories, 0)
    run("Base record validation", base, "check-data")
    run("Candidate record validation", candidate, "check-data")
    fixture = "competency-questions.json"
    run("Base questions on base records", base, "test", base / fixture)
    run("Base questions on candidate records", candidate, "test", base / fixture)
    run("Candidate questions on candidate records", candidate, "test", candidate / fixture)
    return {
        "format_version": 1,
        "schema_changes": schema_changes,
        "lock": change(base, candidate, "ontology.lock.json"),
        "questions": change(base, candidate, fixture),
        "checks": checks,
        "passed": all(check["exit_code"] == 0 for check in checks),
    }


def markdown(report):
    lines = [
        "## Lattice ontology impact", "",
        f"- Import lock file: **{report['lock']}**",
        f"- Question fixture file: **{report['questions']}**",
    ]
    counts = report["schema_changes"]
    if counts is not None:
        lines.append("- Schema changes: " + ", ".join(f"{count} {kind}" for kind, count in counts.items()))
    lines.extend(["", "| Check | Result |", "| --- | --- |"])
    for check in report["checks"]:
        code = check["exit_code"]
        result = "Pass" if code == 0 else f"Fail (exit {code})"
        if check.get("failed_questions"):
            result += ", questions " + ", ".join(map(str, check["failed_questions"]))
        lines.append(f"| {check['name']} | {result} |")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--base", required=True, type=Path)
    parser.add_argument("--candidate", required=True, type=Path)
    parser.add_argument("--markdown", type=Path, help="Also append the report to this file")
    parser.add_argument("--json", type=Path, help="Write the versioned report to this file")
    parser.add_argument("--details", action="store_true", help="Include raw command output in JSON")
    args = parser.parse_args()
    if args.details and not args.json:
        parser.error("--details requires --json")
    try:
        report = compare(args.binary.resolve(), args.base.resolve(), args.candidate.resolve(), args.details)
        summary = markdown(report)
        print(summary, end="")
        if args.markdown:
            with args.markdown.open("a", encoding="utf-8") as output:
                output.write(summary)
        if args.json:
            args.json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    except OSError as error:
        parser.exit(2, f"Cannot produce impact report: {error}\n")
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
