#!/usr/bin/env python3
"""Compare draft modes against the fixed synthetic source sets."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
import time
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / "evaluation" / "phase1"
DEFAULT_BINARY = ROOT / "target" / "release" / ("lattice.exe" if os.name == "nt" else "lattice")


def run(binary: Path, args: list[str], cwd: Path) -> str:
    result = subprocess.run(
        [str(binary), *args], cwd=cwd, capture_output=True, text=True
    )
    if result.returncode:
        raise RuntimeError(
            f"command failed ({result.returncode}): {binary.name} {' '.join(args)}\n"
            f"{result.stdout}{result.stderr}"
        )
    return result.stdout


def score(expected: set[str], actual: set[str]) -> dict[str, int | float]:
    true_positive = len(expected & actual)
    false_positive = len(actual - expected)
    false_negative = len(expected - actual)
    return {
        "true_positive": true_positive,
        "false_positive": false_positive,
        "false_negative": false_negative,
        "precision": round(true_positive / (true_positive + false_positive), 4)
        if true_positive + false_positive
        else 0.0,
        "recall": round(true_positive / (true_positive + false_negative), 4)
        if true_positive + false_negative
        else 0.0,
    }


def sha256_text(path: Path) -> str:
    text = path.read_text(encoding="utf-8").replace("\r\n", "\n").replace("\r", "\n")
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def parse_design(text: str) -> tuple[set[str], set[str], dict[str, dict[str, object]]]:
    classes: set[str] = set()
    attributes: set[str] = set()
    members: dict[str, dict[str, object]] = {}
    current_class: str | None = None
    section: str | None = None

    for line in text.splitlines():
        if not line.strip():
            continue
        if not line.startswith(" "):
            match = re.fullmatch(r"([A-Z][A-Za-z0-9]*)", line)
            current_class = match.group(1) if match and match.group(1) != "Enums" else None
            if current_class:
                classes.add(current_class)
                members[current_class] = {"attributes": {}, "relations": {}}
            section = None
            continue
        stripped = line.strip()
        if stripped == "attributes":
            section = "attributes"
            continue
        if stripped == "relations":
            section = "relations"
            continue
        if current_class is None or section is None:
            continue

        parts = stripped.split()
        if section == "attributes" and len(parts) >= 2:
            name, type_name = parts[:2]
            tail = " ".join(parts[2:])
            attributes.add(f"{current_class}:{name}")
            members[current_class]["attributes"][name] = {
                "type": type_name,
                "required": "required" in tail,
                "unique": "unique" in tail,
                "min": re.search(r"\bmin (-?\d+(?:\.\d+)?)\b", tail),
            }
        elif section == "relations" and len(parts) >= 3 and parts[1] == "->":
            name, target = parts[0], parts[2]
            cardinality = " ".join(parts[3:])
            members[current_class]["relations"][name] = {
                "target": target,
                "required": cardinality in {"exactly one", "one or more"},
                "many": cardinality in {"zero or more", "one or more"},
            }

    relation_ids = {
        f"{class_name}:{name}:{details['target']}"
        for class_name, data in members.items()
        for name, details in data["relations"].items()
    }
    return classes, attributes, {"members": members, "relations": relation_ids}


def evidence_report(project: Path) -> dict[str, int]:
    ingested = {
        document["source"]: document["text"]
        for document in (
            json.loads(line)
            for line in (project / ".lattice" / "ingest" / "documents.jsonl")
            .read_text(encoding="utf-8")
            .splitlines()
        )
    }
    evidence = [
        json.loads(line)
        for line in (project / "draft" / "evidence.jsonl")
        .read_text(encoding="utf-8")
        .splitlines()
        if line.strip()
    ]
    rejected_path = project / "draft" / "rejected.jsonl"
    rejected = [
        json.loads(line)
        for line in rejected_path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ] if rejected_path.exists() else []

    all_evidence = list(evidence)
    for proposal in rejected:
        all_evidence.extend(proposal.get("evidence", []))

    exact = 0
    grounded_ids = set()
    for item in all_evidence:
        source_text = ingested.get(item["source"])
        lines = source_text.splitlines() if source_text is not None else []
        line = item["line"]
        if 1 <= line <= len(lines) and item["quote"] in lines[line - 1]:
            exact += 1
            grounded_ids.add(item["proposal_id"])
    accepted_ids = {item["proposal_id"] for item in evidence}
    rejected_ids = {item["id"] for item in rejected}
    return {
        "accepted_proposals": len(accepted_ids),
        "rejected_proposals": len(rejected_ids),
        "total_proposals": len(accepted_ids | rejected_ids),
        "proposals_without_a_matching_source_quote": len((accepted_ids | rejected_ids) - grounded_ids),
        "evidence_quotes": len(all_evidence),
        "exact_source_line_quotes": exact,
        "non_exact_source_line_quotes": len(all_evidence) - exact,
    }


def evaluate_domain(
    binary: Path,
    domain_dir: Path,
    minimum_support: int,
    provider_args: list[str],
    review_dir: Path | None,
) -> dict[str, object]:
    reference = json.loads((domain_dir / "reference.json").read_text(encoding="utf-8"))
    sources = sorted((domain_dir / "sources").glob("*.md"))
    if not sources:
        raise RuntimeError(f"no Markdown sources in {domain_dir / 'sources'}")

    source_hashes = [
        {
            "path": str(path.relative_to(FIXTURES)).replace("\\", "/"),
            "sha256": sha256_text(path),
        }
        for path in sources
    ]
    with tempfile.TemporaryDirectory(prefix="lattice-draft-eval-") as temporary:
        temporary_dir = Path(temporary)
        project = temporary_dir / "project"
        run(binary, ["init", "project", "--template", "blank"], temporary_dir)
        run(binary, ["ingest", str(domain_dir / "sources")], project)
        started = time.monotonic()
        run(
            binary,
            ["draft", "--min-support", str(minimum_support), *provider_args],
            project,
        )
        draft_seconds = round(time.monotonic() - started, 3)
        run(binary, ["check", "draft"], project)
        if review_dir:
            shutil.copytree(project, review_dir / domain_dir.name)
        shown = run(binary, ["show"], project / "draft")
        classes, attributes, parsed = parse_design(shown)
        members = parsed["members"]
        relations = parsed["relations"]

        expected_classes = set(reference["classes"])
        expected_attributes = {
            f"{item['class']}:{item['name']}" for item in reference["attributes"]
        }
        expected_relations = {
            f"{item['class']}:{item['name']}:{item['target']}"
            for item in reference["relations"]
        }
        actual_relation_ids = set(relations)
        attribute_specs = {
            f"{item['class']}:{item['name']}": item for item in reference["attributes"]
        }
        relation_specs = {
            f"{item['class']}:{item['name']}:{item['target']}": item
            for item in reference["relations"]
        }
        attribute_field_matches = 0
        for identifier in expected_attributes & attributes:
            class_name, name = identifier.split(":", 1)
            actual = members[class_name]["attributes"][name]
            expected = attribute_specs[identifier]
            minimum_match = True
            if "min" in expected:
                minimum = actual["min"]
                minimum_match = bool(minimum) and float(minimum.group(1)) == float(expected["min"])
            attribute_field_matches += int(
                actual["type"] == expected["type"]
                and actual["required"] == expected.get("required", False)
                and actual["unique"] == expected.get("unique", False)
                and minimum_match
            )
        relation_field_matches = 0
        for identifier in expected_relations & actual_relation_ids:
            class_name, name, target = identifier.split(":", 2)
            actual = members[class_name]["relations"][name]
            expected = relation_specs[identifier]
            relation_field_matches += int(
                actual["target"] == target
                and actual["required"] == expected.get("required", False)
                and actual["many"] == expected.get("many", False)
            )

        return {
            "domain": reference["domain"],
            "draft_seconds": draft_seconds,
            "source_count": len(sources),
            "sources": source_hashes,
            "reference_sha256": sha256_text(domain_dir / "reference.json"),
            "construct_scores": {
                "classes": score(expected_classes, classes),
                "attributes": score(expected_attributes, attributes),
                "relations": score(expected_relations, actual_relation_ids),
            },
            "field_accuracy": {
                "matched_attributes_with_correct_type_and_constraints": attribute_field_matches,
                "matched_attributes": len(expected_attributes & attributes),
                "matched_relations_with_correct_target_and_cardinality": relation_field_matches,
                "matched_relations": len(expected_relations & actual_relation_ids),
            },
            "evidence": evidence_report(project),
        }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--min-support", type=int, default=2)
    parser.add_argument("--output", type=Path, help="write the JSON report to this path")
    parser.add_argument("--provider", choices=["none", "ollama", "openai-compatible"], default="none")
    parser.add_argument("--model", help="configured model name or revision")
    parser.add_argument("--base-url", help="endpoint for the model provider")
    parser.add_argument("--consent-hosted", action="store_true", help="allow a hosted provider to receive the synthetic sources")
    parser.add_argument("--review-dir", type=Path, help="save fresh copies of each temporary project for reviewers")
    args = parser.parse_args()
    binary = args.binary.resolve()
    if args.min_support < 1:
        parser.error("--min-support must be at least 1")
    if args.provider == "none" and (args.model or args.base_url or args.consent_hosted):
        parser.error("model, endpoint, and consent options require a model provider")
    if args.provider != "none" and not args.model:
        parser.error("--model is required for a model provider")
    if not binary.is_file():
        parser.error(
            f"CLI not found at {binary}; build it with "
            "cargo build --release --locked -p lattice-ontology --bin lattice"
        )

    version = run(binary, ["--version"], ROOT).strip()
    commit = subprocess.run(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, check=True, capture_output=True, text=True
    ).stdout.strip()
    provider_args = ["--provider", args.provider]
    if args.model:
        provider_args.extend(["--model", args.model])
    if args.base_url:
        provider_args.extend(["--base-url", args.base_url])
    if args.consent_hosted:
        provider_args.append("--consent-hosted")
    if args.review_dir:
        args.review_dir.mkdir()
    fixture_dirs = [
        path
        for path in sorted(FIXTURES.iterdir())
        if path.is_dir() and (path / "reference.json").is_file()
    ]
    modes = [("none", ["--provider", "none"])]
    if args.provider != "none":
        modes.append((args.provider, provider_args))
    runs = {}
    for provider, options in modes:
        review_dir = args.review_dir / provider if args.review_dir else None
        if review_dir:
            review_dir.mkdir()
        runs[provider] = [
            evaluate_domain(binary, path, args.min_support, options, review_dir)
            for path in fixture_dirs
        ]
    result = {
        "evaluation": "drafts against AI-authored synthetic references",
        "limitations": [
            "This is a proxy comparison, not an independent expert or human evaluation.",
            "Draft generation time excludes human review.",
            "Human acceptance, edit, and rejection decisions require a separate recorded review.",
        ],
        "run_date_utc": time.strftime("%Y-%m-%d", time.gmtime()),
        "hash_method": "SHA-256 of UTF-8 text with CRLF and CR line endings normalized to LF",
        "lattice_version": version,
        "lattice_commit": commit,
        "provider": args.provider,
        "model": args.model,
        "min_support_documents": args.min_support,
        "domains": runs["none"],
    }
    if args.provider != "none":
        result["model_domains"] = runs[args.provider]
    report = json.dumps(result, indent=2) + "\n"
    if args.output:
        args.output.write_text(report, encoding="utf-8")
        print(f"Wrote {args.output}")
    else:
        print(report, end="")


if __name__ == "__main__":
    main()
