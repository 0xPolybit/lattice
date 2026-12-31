#!/usr/bin/env python3
"""Run Lattice checks locally without setting up the Python and Node bindings.

The default mode needs only Python's standard library and a stable Rust toolchain:
it runs the ordinary Rust tests, compares the shop CLI's six exports with the
checked-in golden files, runs each example's competency questions, and runs the
separate reference source plugin's offline tests. The full core mode runs those
questions against its cleanly installed CLI as well.

--ci-core runs the larger core CI job. It expects LATTICE_PYTHON, LATTICE_NODE,
and LATTICE_TSC to point to the tools used by the ignored interoperability tests,
and runs the offline package-sharing checks in scripts/test_packages.py and the
reference source plugin's offline tests.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SHOP = ROOT / "examples" / "shop"
GOLDEN_EXPORTS = {
    "owl": "shop.owl.ttl",
    "shacl": "shop.shacl.ttl",
    "jsonschema": "shop.schema.json",
    "python": "shop.python.py",
    "typescript": "shop.typescript.ts",
    "markdown": "shop.md",
}


def show_command(command: list[str], cwd: Path) -> None:
    try:
        display = subprocess.list2cmdline(command) if os.name == "nt" else " ".join(command)
    except (TypeError, ValueError):
        display = " ".join(command)
    print(f"\n> {display}  (cwd: {cwd.relative_to(ROOT) if cwd.is_relative_to(ROOT) else cwd})", flush=True)


def run(command: list[str], *, cwd: Path = ROOT) -> subprocess.CompletedProcess[str]:
    show_command(command, cwd)
    try:
        return subprocess.run(command, cwd=cwd, check=True, text=True, encoding="utf-8")
    except FileNotFoundError as error:
        raise SystemExit(f"Required command is unavailable: {command[0]}. {error}") from error
    except subprocess.CalledProcessError as error:
        raise SystemExit(f"Command failed with exit code {error.returncode}: {command[0]}") from error


def capture(command: list[str], *, cwd: Path = ROOT) -> str:
    show_command(command, cwd)
    try:
        result = subprocess.run(
            command,
            cwd=cwd,
            check=False,
            text=True,
            encoding="utf-8",
            errors="replace",
            capture_output=True,
        )
    except FileNotFoundError as error:
        raise SystemExit(f"Required command is unavailable: {command[0]}. {error}") from error
    if result.returncode:
        if result.stdout:
            print(result.stdout, end="")
        if result.stderr:
            print(result.stderr, end="", file=sys.stderr)
        raise SystemExit(f"Command failed with exit code {result.returncode}: {command[0]}")
    return result.stdout


def matches_expected(actual: object, expected: object) -> bool:
    if isinstance(expected, dict):
        return isinstance(actual, dict) and all(
            key in actual and matches_expected(actual[key], value)
            for key, value in expected.items()
        )
    if isinstance(expected, list):
        return isinstance(actual, list) and len(actual) == len(expected) and all(
            matches_expected(actual_item, expected_item)
            for actual_item, expected_item in zip(actual, expected)
        )
    return actual == expected


def run_reference_plugin_tests() -> None:
    print("\n== Reference source plugin offline tests ==")
    run([
        sys.executable,
        "-m",
        "unittest",
        "discover",
        "-s",
        str(ROOT / "plugins" / "local-wiki" / "tests"),
        "-v",
    ])


def run_competency_questions(binary: Path) -> None:
    question_files = sorted((ROOT / "examples").glob("*/competency-questions.json"))
    if not question_files:
        raise SystemExit("No examples/*/competency-questions.json files were found")

    print("\n== Example competency questions ==")
    for question_file in question_files:
        example = question_file.parent
        try:
            questions = json.loads(question_file.read_text(encoding="utf-8"))["questions"]
        except (OSError, json.JSONDecodeError, KeyError, TypeError) as error:
            raise SystemExit(f"Invalid competency-question file {question_file}: {error}") from error

        with tempfile.TemporaryDirectory(prefix="lattice-competency-") as temporary:
            project = Path(temporary) / "project"
            shutil.copytree(example, project)
            capture([str(binary), "check-data"], cwd=project)

            for item in questions:
                query = item["query"]
                command = [str(binary), "query", query["class"]]
                for value in query.get("where", []):
                    command.extend(["--where", value])
                for relation in query.get("follow", []):
                    command.extend(["--follow", relation])
                command.extend(["--format", "json"])
                output = capture(command, cwd=project)
                try:
                    actual = json.loads(output)
                except json.JSONDecodeError as error:
                    raise SystemExit(f"Query for {item['question']!r} returned invalid JSON: {error}") from error
                if not matches_expected(actual, item["expected"]):
                    expected_text = json.dumps(item["expected"], indent=2, ensure_ascii=False)
                    actual_text = json.dumps(actual, indent=2, ensure_ascii=False)
                    raise SystemExit(
                        f"Competency question failed for {example.name}: {item['question']}\n"
                        f"Expected: {expected_text}\nActual: {actual_text}"
                    )
                print(f"OK: {example.name}: {item['question']}")


def cargo_metadata() -> dict:
    output = capture(["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"])
    try:
        return json.loads(output)
    except json.JSONDecodeError as error:
        raise SystemExit(f"cargo metadata returned invalid JSON: {error}") from error



def run_command_benchmark() -> None:
    print("\n== Command benchmark ==")
    run([
        "cargo",
        "build",
        "--release",
        "--locked",
        "-p",
        "lattice-ontology",
        "--bin",
        "lattice",
    ])
    run([
        sys.executable,
        str(ROOT / "scripts" / "benchmark_records.py"),
        "--suite",
        "commands",
        "--runs",
        "1",
        "--time-limit",
        "300",
    ])

def local_mode() -> None:
    if shutil.which("cargo") is None:
        raise SystemExit("Cargo is required. Install stable Rust with rustup, then run: python scripts/test_local.py")
    if not SHOP.joinpath("ontology.yaml").is_file():
        raise SystemExit(f"Shop example is missing: {SHOP / 'ontology.yaml'}")

    metadata = cargo_metadata()
    package = next(
        (item for item in metadata["packages"] if item["name"] == "lattice-ontology"),
        None,
    )
    if package is None:
        raise SystemExit("cargo metadata did not find the lattice-ontology package")
    target_dir = Path(metadata["target_directory"])
    binary = target_dir / "debug" / ("lattice.exe" if os.name == "nt" else "lattice")

    print("\n== Rust core tests ==")
    run(["cargo", "test", "--quiet", "--locked", "-p", "lattice-ontology"])

    print("\n== Build command line ==")
    run(["cargo", "build", "--locked", "-p", "lattice-ontology", "--bin", "lattice"])
    if not binary.is_file():
        raise SystemExit(f"Cargo completed, but the lattice executable was not found: {binary}")

    print("\n== Shop command smoke checks ==")
    version = capture([str(binary), "--version"])
    if package["version"] not in version:
        raise SystemExit(f"Unexpected CLI version output: {version.strip()!r}")
    capture([str(binary), "check"], cwd=SHOP)

    show = capture([str(binary), "show", "Order"], cwd=SHOP)
    if "Order" not in show:
        raise SystemExit("lattice show Order did not include the Order class")

    run_competency_questions(binary)
    run_reference_plugin_tests()

    golden_dir = ROOT / "crates" / "lattice-ontology" / "tests" / "golden" / "export"
    for export_format, golden_name in GOLDEN_EXPORTS.items():
        actual = capture([str(binary), "export", export_format], cwd=SHOP)
        expected = (golden_dir / golden_name).read_text(encoding="utf-8")
        if actual != expected:
            raise SystemExit(
                f"The {export_format} export differs from its golden file: "
                f"{golden_dir / golden_name}"
            )
        print(f"OK: {export_format} matches {golden_name}")

    run_command_benchmark()
    print("\nQuick local check passed. For the full core CI checks, use --ci-core after preparing Python, Node, and TypeScript.")


def require_interop_tools() -> None:
    if sys.version_info < (3, 11):
        raise SystemExit("--ci-core requires Python 3.11 or newer for the version checker.")
    for variable in ("LATTICE_PYTHON", "LATTICE_NODE", "LATTICE_TSC"):
        value = os.environ.get(variable)
        if not value:
            raise SystemExit(
                f"--ci-core requires {variable}. See the environment setup in .github/workflows/ci.yml."
            )
        if not Path(value).is_file() and shutil.which(value) is None:
            raise SystemExit(f"{variable} does not point to an executable file: {value}")
    for tool in ("npm", "git"):
        if shutil.which(tool) is None:
            raise SystemExit(f"--ci-core requires {tool} on PATH for the offline package-sharing checks.")


def ci_core_mode() -> None:
    require_interop_tools()

    print("\n== Binding Cargo lockfiles ==")
    for manifest in (ROOT / "bindings" / "python" / "Cargo.toml", ROOT / "bindings" / "node" / "Cargo.toml"):
        capture([
            "cargo",
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--manifest-path",
            str(manifest),
        ])

    print("\n== Package version guard ==")
    run([sys.executable, str(ROOT / "scripts" / "check_versions.py")])
    run([sys.executable, str(ROOT / "scripts" / "test_measure_answers.py")])

    print("\n== Full Rust and cross-language golden tests ==")
    run(["cargo", "test", "--locked", "--no-fail-fast", "-p", "lattice-ontology", "--", "--include-ignored"])

    print("\n== SQLite, which the release builds include ==")
    run(["cargo", "test", "--locked", "-p", "lattice-ontology", "--features", "sqlite",
         "--lib", "--test", "draft_database", "--test", "import_sqlite", "--test", "query_database", "--test", "sqlite_accelerator"])

    print("\n== PostgreSQL, which the release builds include too ==")
    server = "LATTICE_POSTGRES" in os.environ
    if not server:
        print("LATTICE_POSTGRES does not name a server, so the tests that need one are left out")
    run(["cargo", "test", "--locked", "-p", "lattice-ontology", "--features", "postgres",
         "--test", "query_database", "--test", "draft_database",
         *(["--", "--include-ignored"] if server else [])])

    print("\n== Clippy ==")
    run(["cargo", "clippy", "--locked", "-p", "lattice-ontology", "--all-targets", "--", "-D", "warnings"])
    run(["cargo", "clippy", "--locked", "-p", "lattice-ontology", "--features", "sqlite", "--all-targets", "--", "-D", "warnings"])
    run(["cargo", "clippy", "--locked", "-p", "lattice-ontology", "--features", "postgres", "--all-targets", "--", "-D", "warnings"])

    print("\n== Rust formatting ==")
    run(["cargo", "fmt", "-p", "lattice-ontology", "--", "--check"])

    print("\n== Install and run the command from a clean Cargo root ==")
    metadata = cargo_metadata()
    package = next(item for item in metadata["packages"] if item["name"] == "lattice-ontology")
    with tempfile.TemporaryDirectory(prefix="lattice-cargo-install-") as install_root:
        run([
            "cargo",
            "install",
            "--locked",
            "--path",
            str(ROOT / "crates" / "lattice-ontology"),
            "--root",
            install_root,
        ])
        binary = Path(install_root) / "bin" / ("lattice.exe" if os.name == "nt" else "lattice")
        version = capture([str(binary), "--version"])
        if package["version"] not in version:
            raise SystemExit(f"Unexpected installed CLI version output: {version.strip()!r}")
        run_competency_questions(binary)
        run([sys.executable, str(ROOT / "scripts" / "capture_shop_demo.py"),
             "--binary", str(binary), "--check"])

        print("\n== Shop interoperability example ==")
        run([
            sys.executable,
            "-B",
            str(ROOT / "scripts" / "test_shop_interoperability.py"),
            "--binary",
            str(binary),
        ])

        print("\n== Offline package-sharing fixtures ==")
        run([
            sys.executable,
            str(ROOT / "scripts" / "test_packages.py"),
            "--binary",
            str(binary),
        ])

    run_reference_plugin_tests()
    run_command_benchmark()

    print("\nFull core CI checks passed.")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--ci-core",
        action="store_true",
        help="run the full core CI suite, example competency questions, and offline package-sharing checks; requires Python, Node, TypeScript, npm, and git",
    )
    args = parser.parse_args()
    if args.ci_core:
        ci_core_mode()
    else:
        local_mode()


if __name__ == "__main__":
    main()
