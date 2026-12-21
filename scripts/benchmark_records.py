#!/usr/bin/env python3
"""Measure Lattice command performance on the shop example and a generated project.

Build the optimized CLI first with:
    cargo build --release --locked -p lattice-ontology --bin lattice

Then run from the repository root:
    python scripts/benchmark_records.py                         # one-million-record query benchmark
    python scripts/benchmark_records.py --suite commands        # main commands on shop and a 200k-row project
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Callable


ROOT = Path(__file__).resolve().parents[1]
SHOP = ROOT / "examples" / "shop"
DEFAULT_BINARY = ROOT / "target" / "release" / ("lattice.exe" if os.name == "nt" else "lattice")
SHOP_IMPORT_ROWS = 1_000


if os.name == "nt":
    from ctypes import wintypes

    class ProcessMemoryCounters(ctypes.Structure):
        _fields_ = [
            ("cb", wintypes.DWORD),
            ("PageFaultCount", wintypes.DWORD),
            ("PeakWorkingSetSize", ctypes.c_size_t),
            ("WorkingSetSize", ctypes.c_size_t),
            ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
            ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
            ("PagefileUsage", ctypes.c_size_t),
            ("PeakPagefileUsage", ctypes.c_size_t),
        ]


def total_memory_gib() -> float | None:
    if os.name == "nt":
        class MemoryStatus(ctypes.Structure):
            _fields_ = [
                ("length", ctypes.c_ulong),
                ("memory_load", ctypes.c_ulong),
                ("total_phys", ctypes.c_ulonglong),
                ("avail_phys", ctypes.c_ulonglong),
                ("total_page_file", ctypes.c_ulonglong),
                ("avail_page_file", ctypes.c_ulonglong),
                ("total_virtual", ctypes.c_ulonglong),
                ("avail_virtual", ctypes.c_ulonglong),
                ("avail_extended_virtual", ctypes.c_ulonglong),
            ]

        status = MemoryStatus()
        status.length = ctypes.sizeof(status)
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status)):
            return round(status.total_phys / (1024**3), 1)
    elif hasattr(os, "sysconf"):
        try:
            total = os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES")
            return round(total / (1024**3), 1)
        except (OSError, ValueError):
            pass
    return None


def processor_name() -> str:
    if os.name == "nt":
        try:
            import winreg

            with winreg.OpenKey(
                winreg.HKEY_LOCAL_MACHINE,
                r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            ) as processor:
                name, _ = winreg.QueryValueEx(processor, "ProcessorNameString")
                return name.strip()
        except OSError:
            pass
    if platform.system() == "Linux":
        try:
            for line in Path("/proc/cpuinfo").read_text(encoding="utf-8").splitlines():
                if line.lower().startswith(("model name", "hardware")):
                    return line.split(":", maxsplit=1)[-1].strip()
        except OSError:
            pass
    return platform.processor() or platform.machine()


def hardware() -> dict[str, object]:
    return {
        "platform": platform.platform(),
        "processor": processor_name(),
        "logical_cpus": os.cpu_count(),
        "memory_gib": total_memory_gib(),
    }


def windows_peak_working_set(process: subprocess.Popen) -> int:
    counters = ProcessMemoryCounters()
    counters.cb = ctypes.sizeof(counters)
    psapi = ctypes.windll.psapi
    psapi.GetProcessMemoryInfo.argtypes = [
        wintypes.HANDLE,
        ctypes.POINTER(ProcessMemoryCounters),
        wintypes.DWORD,
    ]
    psapi.GetProcessMemoryInfo.restype = wintypes.BOOL
    if not psapi.GetProcessMemoryInfo(
        wintypes.HANDLE(process._handle), ctypes.byref(counters), counters.cb
    ):
        raise ctypes.WinError(ctypes.get_last_error())
    return counters.PeakWorkingSetSize


def run_measured(
    command: list[str], *, cwd: Path, stdin_text: str | None = None
) -> dict[str, object]:
    """Run one command and return its exit code, output, wall time, and peak memory."""
    with tempfile.TemporaryFile() as stdin_file, tempfile.TemporaryFile() as stdout_file, tempfile.TemporaryFile() as stderr_file:
        if stdin_text is None:
            stdin_source: object = subprocess.DEVNULL
        else:
            stdin_file.write(stdin_text.encode("utf-8"))
            stdin_file.seek(0)
            stdin_source = stdin_file
        started = time.perf_counter()
        process = subprocess.Popen(
            command,
            cwd=cwd,
            stdin=stdin_source,
            stdout=stdout_file,
            stderr=stderr_file,
        )
        if os.name == "nt":
            returncode = process.wait()
            seconds = time.perf_counter() - started
            peak_bytes = windows_peak_working_set(process)
        else:
            _, status, usage = os.wait4(process.pid, 0)
            seconds = time.perf_counter() - started
            returncode = os.waitstatus_to_exitcode(status)
            process.returncode = returncode
            peak_bytes = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
        stdout_file.seek(0)
        stdout = stdout_file.read().decode("utf-8", errors="replace")
        stderr_file.seek(0)
        stderr = stderr_file.read().decode("utf-8", errors="replace")
    return {
        "returncode": returncode,
        "seconds": seconds,
        "peak_bytes": peak_bytes,
        "stdout": stdout,
        "stderr": stderr,
    }


def git_commit() -> str:
    return subprocess.run(
        ["git", "rev-parse", "HEAD"],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout.strip()


def write_query_benchmark(binary: Path, args: argparse.Namespace) -> None:
    version = subprocess.run(
        [str(binary), "--version"], check=True, capture_output=True, text=True
    ).stdout.strip()
    with tempfile.TemporaryDirectory(prefix="lattice-record-benchmark-") as temporary:
        project = Path(temporary)
        data = project / "data"
        data.mkdir()
        (project / "ontology.yaml").write_text(
            "name: record-benchmark\n"
            "version: 0.1.0\n"
            "classes:\n"
            "  Item:\n"
            "    description: Synthetic benchmark record.\n"
            "    attributes:\n"
            "      bucket: {type: integer}\n"
            "      label: {type: string}\n",
            encoding="utf-8",
        )
        log = data / "item.jsonl"
        with log.open("w", encoding="utf-8", newline="\n") as output:
            for index in range(args.records):
                event = {
                    "op": "put",
                    "class": "Item",
                    "id": f"item-{index:07d}",
                    "attrs": {"bucket": index % 1000, "label": f"group-{index % 100}"},
                    "at": "2026-12-03T00:00:00Z",
                }
                output.write(json.dumps(event, separators=(",", ":"), ensure_ascii=False))
                output.write("\n")

        durations = []
        matched = None
        command = [
            str(binary),
            "query",
            "Item",
            "--where",
            "bucket=42",
            "--format",
            "json",
        ]
        for _ in range(args.runs):
            started = time.perf_counter()
            result = subprocess.run(
                command, cwd=project, check=True, capture_output=True, text=True
            )
            durations.append(time.perf_counter() - started)
            rows = json.loads(result.stdout)
            if matched is None:
                matched = len(rows)
            elif len(rows) != matched:
                raise RuntimeError("query result count changed between benchmark runs")

        warm_durations = durations[1:]
        warm_median = statistics.median(warm_durations) if warm_durations else None
        query_index = project / ".lattice" / "records-index.bin"
        summary = {
            "date_utc": time.strftime("%Y-%m-%d", time.gmtime()),
            "tool_version": version,
            "git_commit": git_commit(),
            "hardware": hardware(),
            "operations": args.records,
            "record_classes": 1,
            "log_bytes": log.stat().st_size,
            "query": "Item where bucket=42",
            "query_matches": matched,
            "runs_seconds": [round(duration, 3) for duration in durations],
            "first_query_seconds_including_index_build": round(durations[0], 3),
            "warm_runs_seconds": [round(duration, 3) for duration in warm_durations],
            "warm_median_seconds": round(warm_median, 3) if warm_median is not None else None,
            "query_index_bytes": query_index.stat().st_size if query_index.exists() else 0,
        }
        print(json.dumps(summary, indent=2))


def copy_project(source: Path, target: Path) -> Path:
    shutil.copytree(source, target, ignore=shutil.ignore_patterns(".lattice"))
    return target


def write_shop_import_csv(path: Path, rows: int) -> None:
    with path.open("w", encoding="utf-8", newline="\n") as output:
        output.write("id,name,email\n")
        for index in range(rows):
            output.write(
                f"import-cust-{index:05d},Imported Customer {index},imported-{index}@example.test\n"
            )


def write_generated_project(project: Path, records: int, import_rows: int) -> Path:
    data = project / "data"
    data.mkdir(parents=True)
    (project / "ontology.yaml").write_text(
        "name: record-benchmark\n"
        "version: 0.1.0\n"
        "description: Synthetic benchmark project.\n"
        "classes:\n"
        "  Item:\n"
        "    description: Synthetic benchmark record.\n"
        "    attributes:\n"
        "      bucket: {type: integer, required: true}\n"
        "      label: {type: string, required: true}\n"
        "      code: {type: string, required: true, unique: true}\n",
        encoding="utf-8",
    )
    with (data / "item.jsonl").open("w", encoding="utf-8", newline="\n") as output:
        for index in range(records):
            event = {
                "op": "put",
                "class": "Item",
                "id": f"item-{index:07d}",
                "attrs": {
                    "bucket": index % 1000,
                    "label": f"group-{index % 100}",
                    "code": f"code-{index:07d}",
                },
                "at": "2026-12-03T00:00:00Z",
            }
            output.write(json.dumps(event, separators=(",", ":"), ensure_ascii=False))
            output.write("\n")
    first_index = min(1234, records - 1)
    last_index = min(199_999, records - 1)
    questions = {
        "questions": [
            {
                "question": f"Which item has code code-{first_index:07d}?",
                "query": {"class": "Item", "where": [f"code=code-{first_index:07d}"]},
                "expected": [
                    {
                        "id": f"item-{first_index:07d}",
                        "attrs": {"bucket": first_index % 1000},
                    }
                ],
            },
            {
                "question": f"Which item has code code-{last_index:07d}?",
                "query": {"class": "Item", "where": [f"code=code-{last_index:07d}"]},
                "expected": [
                    {
                        "id": f"item-{last_index:07d}",
                        "attrs": {"bucket": last_index % 1000},
                    }
                ],
            },
            {
                "question": "Which items are in bucket 999 or higher?",
                "query": {"class": "Item", "where": ["bucket>=999"]},
                "expected": [
                    {"id": f"item-{index:07d}"}
                    for index in range(records)
                    if index % 1000 == 999
                ],
            },
            {
                "question": "Which items have a label containing group-42?",
                "query": {"class": "Item", "where": ["label~group-42"]},
                "expected": [
                    {"id": f"item-{index:07d}"}
                    for index in range(records)
                    if index % 100 == 42
                ],
            },
        ]
    }
    (project / "competency-questions.json").write_text(
        json.dumps(questions, indent=2) + "\n", encoding="utf-8"
    )
    csv_path = project.parent / "generated-import.csv"
    with csv_path.open("w", encoding="utf-8", newline="\n") as output:
        output.write("id,bucket,label,code\n")
        for index in range(import_rows):
            output.write(
                f"import-item-{index:07d},{index % 1000},imported-group-{index % 100},"
                f"import-code-{index:07d}\n"
            )
    return csv_path


def measure_command(
    label: str,
    cwd_factory: Callable[[], Path],
    command_factory: Callable[[Path], list[str]],
    runs: int,
    *,
    stdin_text: str | None = None,
    validate: Callable[[dict[str, object]], None] | None = None,
) -> dict[str, object]:
    def run_once() -> dict[str, object]:
        cwd = cwd_factory()
        result = run_measured(command_factory(cwd), cwd=cwd, stdin_text=stdin_text)
        if result["returncode"] != 0:
            detail = str(result["stderr"]).strip() or str(result["stdout"]).strip()
            raise SystemExit(f"{label} failed with exit code {result['returncode']}: {detail}")
        if validate is not None:
            validate(result)
        return result

    run_once()  # Warm caches and derived indexes before timing.
    durations = []
    peaks = []
    for _ in range(runs):
        result = run_once()
        durations.append(float(result["seconds"]))
        peaks.append(int(result["peak_bytes"]))
    return {
        "runs_seconds": [round(duration, 3) for duration in durations],
        "median_seconds": round(statistics.median(durations), 3),
        "peak_memory_mb": round(max(peaks) / (1024 * 1024), 1),
    }


def validate_mcp_questions(expected_questions: int) -> Callable[[dict[str, object]], None]:
    def validate(result: dict[str, object]) -> None:
        responses = {}
        for line in str(result["stdout"]).splitlines():
            if line.strip():
                message = json.loads(line)
                responses[message.get("id")] = message
        call = responses.get(2)
        if call is None or "result" not in call:
            raise SystemExit(f"MCP run_questions returned no result: {call}")
        if call["result"].get("isError"):
            raise SystemExit(f"MCP run_questions failed: {call['result']['content']}")
        report = json.loads(call["result"]["content"][0]["text"])
        if not report.get("passed") or len(report.get("questions", [])) != expected_questions:
            raise SystemExit(f"MCP run_questions did not pass every question: {report}")

    return validate


def measure_project(
    binary: Path,
    name: str,
    project: Path,
    scratch: Path,
    import_csv: Path,
    import_class: str,
    query_class: str,
    query_filter: str,
    show_class: str,
    show_id: str,
    expected_questions: int,
    runs: int,
) -> dict[str, object]:
    import_root = scratch / f"{name}-import"
    import_root.mkdir()

    def fresh_import_cwd() -> Path:
        target = Path(tempfile.mkdtemp(dir=import_root))
        return copy_project(project, target / "project")

    impact_base = scratch / "impact" / name / "base"
    impact_candidate = scratch / "impact" / name / "candidate"
    copy_project(project, impact_base)
    copy_project(project, impact_candidate)
    impact_command = [
        sys.executable,
        str(ROOT / "scripts" / "ontology_impact.py"),
        "--binary",
        str(binary),
        "--base",
        str(impact_base),
        "--candidate",
        str(impact_candidate),
    ]
    mcp_input = (
        json.dumps({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}) + "\n"
        + json.dumps(
            {
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {"name": "run_questions", "arguments": {}},
            }
        )
        + "\n"
    )

    def validate_query(result: dict[str, object]) -> None:
        rows = json.loads(str(result["stdout"]))
        if not isinstance(rows, list) or len(rows) != 1:
            raise SystemExit(f"{name} query returned {len(rows) if isinstance(rows, list) else 'invalid'} rows")

    def validate_show(result: dict[str, object]) -> None:
        record = json.loads(str(result["stdout"])).get("record", {})
        if record.get("id") != show_id:
            raise SystemExit(f"{name} show-record returned {record.get('id')!r}, expected {show_id!r}")

    commands = {
        "check": measure_command(
            f"{name} check",
            lambda: project,
            lambda _: [str(binary), "check"],
            runs,
        ),
        "check-data": measure_command(
            f"{name} check-data",
            lambda: project,
            lambda _: [str(binary), "check-data"],
            runs,
        ),
        "import": measure_command(
            f"{name} import",
            fresh_import_cwd,
            lambda _: [
                str(binary),
                "import",
                str(import_csv),
                "--as",
                import_class,
                "--id-column",
                "id",
            ],
            runs,
        ),
        "query": measure_command(
            f"{name} query",
            lambda: project,
            lambda _: [
                str(binary),
                "query",
                query_class,
                "--where",
                query_filter,
                "--format",
                "json",
            ],
            runs,
            validate=validate_query,
        ),
        "test": measure_command(
            f"{name} test",
            lambda: project,
            lambda _: [str(binary), "test"],
            runs,
        ),
        "show-record": measure_command(
            f"{name} show-record",
            lambda: project,
            lambda _: [
                str(binary),
                "show-record",
                show_class,
                show_id,
                "--format",
                "json",
            ],
            runs,
            validate=validate_show,
        ),
        "impact-report": measure_command(
            f"{name} impact report",
            lambda: scratch,
            lambda _: impact_command,
            runs,
        ),
        "mcp-run-questions": measure_command(
            f"{name} MCP run_questions",
            lambda: project,
            lambda _: [str(binary), "mcp"],
            runs,
            stdin_text=mcp_input,
            validate=validate_mcp_questions(expected_questions),
        ),
    }
    return {
        "commands": commands,
    }


def write_commands_benchmark(binary: Path, args: argparse.Namespace) -> int:
    version = subprocess.run(
        [str(binary), "--version"], check=True, capture_output=True, text=True
    ).stdout.strip()
    started = time.perf_counter()
    with tempfile.TemporaryDirectory(prefix="lattice-command-benchmark-") as temporary:
        scratch = Path(temporary)
        shop = copy_project(SHOP, scratch / "shop")
        project_rows = args.records
        generated = scratch / "generated"
        generated.mkdir()
        generated_csv = write_generated_project(generated, project_rows, project_rows)
        shop_csv = scratch / "shop-import.csv"
        write_shop_import_csv(shop_csv, SHOP_IMPORT_ROWS)

        shop_result = measure_project(
            binary,
            "shop",
            shop,
            scratch,
            shop_csv,
            "Customer",
            "Order",
            "status=pending",
            "Order",
            "ord-100",
            5,
            args.runs,
        )
        shop_result["records"] = sum(
            sum(
                1
                for line in path.read_text(encoding="utf-8").splitlines()
                if line.strip() and json.loads(line).get("op") == "put"
            )
            for path in sorted((shop / "data").glob("*.jsonl"))
        )
        shop_result["import_rows"] = SHOP_IMPORT_ROWS
        shop_result["log_bytes"] = sum(
            path.stat().st_size for path in (shop / "data").glob("*.jsonl")
        )
        shop_result["import_bytes"] = shop_csv.stat().st_size
        first_index = min(1234, project_rows - 1)
        generated_result = measure_project(
            binary,
            "generated",
            generated,
            scratch,
            generated_csv,
            "Item",
            "Item",
            f"code=code-{first_index:07d}",
            "Item",
            f"item-{first_index:07d}",
            4,
            args.runs,
        )
        generated_result["records"] = project_rows
        generated_result["import_rows"] = project_rows
        generated_result["log_bytes"] = sum(
            path.stat().st_size for path in (generated / "data").glob("*.jsonl")
        )
        generated_result["import_bytes"] = generated_csv.stat().st_size
        summary = {
            "suite": "commands",
            "date_utc": time.strftime("%Y-%m-%d", time.gmtime()),
            "tool_version": version,
            "git_commit": git_commit(),
            "hardware": hardware(),
            "runs": args.runs,
            "projects": {
                "shop": shop_result,
                "generated": generated_result,
            },
            "elapsed_seconds": round(time.perf_counter() - started, 2),
        }
        print(json.dumps(summary, indent=2))
    if args.time_limit is not None and summary["elapsed_seconds"] > args.time_limit:
        raise SystemExit(
            f"Command benchmark took {summary['elapsed_seconds']} s, above the {args.time_limit} s limit"
        )
    return 0


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--records", type=int, default=None,
                        help="generated record count (default: 1,000,000 for query, 200,000 for commands)")
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--suite", choices=("query", "commands"), default="query")
    parser.add_argument("--time-limit", type=float, default=None,
                        help="for --suite commands, fail when the whole measurement takes longer than this many seconds")
    args = parser.parse_args()
    if args.records is None:
        args.records = 1_000_000 if args.suite == "query" else 200_000
    if args.records < 1 or args.runs < 1:
        parser.error("--records and --runs must be positive")
    binary = args.binary.resolve()
    if not binary.is_file():
        parser.error(
            f"CLI not found at {binary}; build it with "
            "cargo build --release --locked -p lattice-ontology --bin lattice"
        )
    if args.suite == "query":
        write_query_benchmark(binary, args)
    else:
        raise SystemExit(write_commands_benchmark(binary, args))


if __name__ == "__main__":
    main()
