#!/usr/bin/env python3
"""Measure first-use index construction and warm selective queries over one million records.

Build the optimized CLI first with:
    cargo build --release --locked -p lattice-ontology --bin lattice

Then run from the repository root:
    python scripts/benchmark_records.py
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import platform
import statistics
import subprocess
import tempfile
import time
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
DEFAULT_BINARY = ROOT / "target" / "release" / ("lattice.exe" if os.name == "nt" else "lattice")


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


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--records", type=int, default=1_000_000)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    args = parser.parse_args()
    if args.records < 1 or args.runs < 1:
        parser.error("--records and --runs must be positive")
    binary = args.binary.resolve()
    if not binary.is_file():
        parser.error(
            f"CLI not found at {binary}; build it with "
            "cargo build --release --locked -p lattice-ontology --bin lattice"
        )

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
            "git_commit": subprocess.run(
                ["git", "rev-parse", "HEAD"],
                cwd=ROOT,
                check=True,
                capture_output=True,
                text=True,
            ).stdout.strip(),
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


if __name__ == "__main__":
    main()
