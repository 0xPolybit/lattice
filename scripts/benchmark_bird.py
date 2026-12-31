#!/usr/bin/env python3
"""Ask an assistant the questions of a public benchmark, BIRD Mini-Dev, with SQL and with Lattice.

The same model gets the same questions about the same SQLite databases twice: once with a tool that
runs read-only SQL and the published description of the tables, and once with only the Lattice tools.
The ontology of each database is what `lattice draft` makes of it, accepted as it is, with the
published description of each column. Nobody edits it.

    cargo build --release --locked -p lattice-ontology --features sqlite --bin lattice
    python scripts/benchmark_bird.py --data ../bird --yes --sample 60

The first run downloads 350 MB to the `--data` folder and needs 2 GB there. The benchmark is by the
BIRD team (https://bird-bench.github.io) under CC BY-SA 4.0, so do not add its files to this
repository. The script needs Claude Code (`claude`), installed and signed in, and sends the questions
and what the tools answer to its provider.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import random
import re
import shutil
import sqlite3
import statistics
import subprocess
import sys
import time
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path, PurePosixPath

from measure_answers import DEFAULT_BINARY, run_claude, tokens

HUB = "https://huggingface.co/datasets/birdsql/bird_mini_dev/resolve/main/"
# The questions as corrected in October 2026. They use the databases of 2024.
SOURCES = {
    "questions.jsonl": (HUB + "data/mini_dev_sqlite.jsonl", "926af2a0d1b47e5d0d15a7aa8a34d4721007f4550a881555b6a89496b54a2606"),
    "schemas.json": (HUB + "baseline_inference/schemas/sqlite.json", "5176e324a72e80a8a37a12285596d123e0ba6c310dceaa9f13a1e413ee88ff5b"),
    "dev.zip": ("https://bird-bench.oss-cn-beijing.aliyuncs.com/dev.zip", "cdd6d19faeb45a23970b98d3ef6c40a87987c95459c2cf12076897a60cf5a630"),
}
ARMS = ("sql", "lattice")
MOST_ROWS = 10
RULES = (
    "Answer the question from the data only, with as many calls of the tools as you need. The answer is a table. End with one "
    "line that starts with ANSWER: and holds its rows as a JSON list of lists, such as ANSWER: [[\"Ada\", 12.5], [\"Alan\", null]]. "
    "Give only the columns that the question asks for, in the order it asks for them, and do not round unless it says so. "
    "If the tools cannot give the answer, write ANSWER: cannot, and say why in the line before.\n\n"
)


def fetch(data: Path) -> None:
    data.mkdir(parents=True, exist_ok=True)
    for name, (url, digest) in SOURCES.items():
        file = data / name
        if not file.exists():
            print(f"downloading {url}", file=sys.stderr)
            part = data / f"{name}.part"
            with urllib.request.urlopen(url) as source, part.open("wb") as target:
                shutil.copyfileobj(source, target)
            part.replace(file)
        with file.open("rb") as content:
            if hashlib.file_digest(content, "sha256").hexdigest() != digest:
                raise SystemExit(f"{file} is not the file that this script was written for")
    folder = data / "databases"
    if folder.exists():
        return
    unpacked = data / "databases.part"
    unpacked.mkdir(exist_ok=True)
    with zipfile.ZipFile(data / "dev.zip") as outer:
        inner = outer.extract("dev_20240627/dev_databases.zip", data)
    with zipfile.ZipFile(inner) as archive:
        for name in archive.namelist():
            path = PurePosixPath(name)
            if path.suffix == ".sqlite" and "__MACOSX" not in path.parts:
                with archive.open(name) as source, (unpacked / f"{path.stem}.db").open("wb") as target:
                    shutil.copyfileobj(source, target)
    unpacked.replace(folder)
    Path(inner).unlink()


def rows_of(database: Path, sql: str, seconds: float = 60) -> tuple[list[str], list[tuple]]:
    connection = sqlite3.connect(f"{database.resolve().as_uri()}?mode=ro", uri=True)
    try:
        stop = time.monotonic() + seconds
        connection.set_progress_handler(lambda: time.monotonic() > stop, 100_000)
        cursor = connection.execute(sql)
        return [column[0] for column in cursor.description or []], cursor.fetchall()
    finally:
        connection.close()


def serve_sql(database: Path) -> None:
    """A small MCP server with one tool, which runs read-only SQL."""
    tool = {
        "name": "run_sql",
        "description": "Run one read-only SQLite statement and get its rows as JSON. At most 200 rows are shown.",
        "inputSchema": {"type": "object", "properties": {"sql": {"type": "string"}}, "required": ["sql"]},
        "annotations": {"readOnlyHint": True},
    }
    for line in sys.stdin:
        call = json.loads(line)
        if "id" not in call:
            continue
        if call["method"] == "initialize":
            result = {"protocolVersion": call["params"]["protocolVersion"], "capabilities": {"tools": {}},
                      "serverInfo": {"name": "sql", "version": "1"}}
        elif call["method"] == "tools/list":
            result = {"tools": [tool]}
        elif call["method"] == "tools/call":
            try:
                columns, rows = rows_of(database, call["params"]["arguments"]["sql"])
                said = json.dumps({"columns": columns, "rows": rows[:200], "row_count": len(rows)}, ensure_ascii=False, default=str)
                result = {"content": [{"type": "text", "text": said}]}
            except (sqlite3.Error, sqlite3.Warning, KeyError) as error:
                result = {"content": [{"type": "text", "text": f"error: {error}"}], "isError": True}
        else:
            result = {}
        print(json.dumps({"jsonrpc": "2.0", "id": call["id"], "result": result}), flush=True)


def comments(schema: str) -> str:
    """The description of each column, which the published schema has as `-- text`, as COMMENT statements."""
    found, table = [], ""
    for line in schema.splitlines():
        if start := re.match(r"CREATE TABLE `(.+)` \(", line):
            table = start[1]
        elif column := re.match(r"\s+`(.+?)` .*?-- (.+)", line):
            text = column[2].replace("'", "''").replace("`", "")
            found.append(f"COMMENT ON COLUMN \"{table}\".\"{column[1]}\" IS '{text}';")
    return "\n".join(found)


def make_project(binary: Path, data: Path, name: str, schema: str) -> Path:
    """The ontology that Lattice drafts from the database, with every proposal accepted."""
    project = data / "projects" / name
    shutil.rmtree(project, ignore_errors=True)
    project.mkdir(parents=True)
    title = name.replace("_", "-")
    ontology = project / "ontology.yaml"
    # Review adds to an ontology that has a class, so there is one until the others are in.
    placeholder = "  Placeholder:\n    description: None.\n"
    ontology.write_text(f"name: {title}\nversion: 0.1.0\nclasses:\n{placeholder}", encoding="utf-8")

    def lattice(*args: str, answer: str = "") -> None:
        run = subprocess.run([binary, *args], cwd=project, input=answer, capture_output=True, text=True, encoding="utf-8")
        if run.returncode:
            raise SystemExit(f"lattice {' '.join(args)} failed for {name}: {run.stdout}{run.stderr}")

    lattice("ingest", str((data / "databases" / f"{name}.db").resolve()))
    ingested = project / ".lattice" / "ingest" / "documents.jsonl"
    document = json.loads(ingested.read_text(encoding="utf-8"))
    document["text"] += "\n" + comments(schema)
    ingested.write_text(json.dumps(document) + "\n", encoding="utf-8")
    lattice("draft")
    lattice("review", "draft", "--accept-all", answer="y\n")
    ontology.write_text(ontology.read_text(encoding="utf-8").replace(placeholder, ""), encoding="utf-8")
    lattice("check")
    return project


def is_same(said: object, expected: object) -> bool:
    if expected is None or said is None:
        return said is expected
    try:
        left, right = (float(str(cell).strip().removesuffix("%")) for cell in (said, expected))
        return abs(left - right) <= max(0.005, abs(right) * 1e-6)
    except (TypeError, ValueError):
        return str(said).strip().casefold() == str(expected).strip().casefold()


def is_right(said: object, expected: list[tuple]) -> bool:
    """Whether both have the same rows. Like the benchmark, this ignores their order and repeats."""
    if not isinstance(said, list):
        return False
    rows = [row if isinstance(row, list) else [row] for row in said]

    def has(row: tuple, others: list) -> bool:
        return any(len(row) == len(other) and all(map(is_same, row, other)) for other in others)

    return bool(rows) and all(has(row, expected) for row in rows) and all(has(row, rows) for row in expected)


def answer_in(text: str) -> object:
    found = re.findall(r"ANSWER:\s*`*(\[.*\])", text)
    try:
        return json.loads(found[-1]) if found else None
    except json.JSONDecodeError:
        return None


def ask(arm: str, question: dict, args: argparse.Namespace, schemas: dict, folder: Path) -> dict:
    name = question["db_id"]
    database = (args.data / "databases" / f"{name}.db").resolve()
    if arm == "sql":
        server = {"command": sys.executable, "args": [str(Path(__file__).resolve()), "--serve-sql", str(database)]}
        prompt = f"The data is in a SQLite database, which the run_sql tool reads. Its tables:\n\n{schemas[name]}\n\n"
    else:
        project = (args.data / "projects" / name).resolve()
        server = {"command": str(args.binary.resolve()), "args": ["mcp", str(project), "--read-only", "--database", str(database)]}
        prompt = "The data is in a database that the lattice tools read, with an ontology that says what it holds. "
    config = folder / f"{arm}-{name}.json"
    config.write_text(json.dumps({"mcpServers": {"data": server}}), encoding="utf-8")
    prompt += RULES + f"Question: {question['question']}\n"
    if question["evidence"]:
        prompt += f"Good to know: {question['evidence']}\n"
    result = {"arm": arm, "id": question["question_id"], "database": name, "question": question["question"], "expected": question["rows"]}
    try:
        out = run_claude(args, ["--tools", "", "--mcp-config", str(config), "--allowedTools", "mcp__data"], prompt, folder)
    except subprocess.TimeoutExpired:
        return {**result, "right": False, "said": "no answer in time", "tokens": 0, "turns": 0, "seconds": args.timeout, "cost": 0}
    return {**result, "right": is_right(answer_in(out["result"]), question["rows"]), "said": out["result"], "tokens": tokens(out),
            "turns": out["num_turns"], "seconds": out["duration_ms"] / 1000, "cost": out["total_cost_usd"], "models": sorted(out["modelUsage"])}


def choose(args: argparse.Namespace) -> list[dict]:
    """A sample that is the same each time, of the questions whose answer is short enough to write out."""
    questions = [json.loads(line) for line in (args.data / "questions.jsonl").read_text(encoding="utf-8").splitlines()]
    random.Random(args.seed).shuffle(questions)
    chosen = []
    for question in questions:
        if len(chosen) == args.sample:
            break
        try:
            _, rows = rows_of(args.data / "databases" / f"{question['db_id']}.db", question["SQL"], 120)
        except sqlite3.OperationalError:
            continue
        if 1 <= len(rows) <= MOST_ROWS:
            chosen.append({**question, "rows": rows})
    return chosen


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--data", type=Path, help="a folder for the benchmark, outside this repository")
    parser.add_argument("--sample", type=int, default=60, help="how many questions to ask")
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--arms", nargs="+", choices=ARMS, default=list(ARMS))
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--claude", default=shutil.which("claude"))
    parser.add_argument("--model", default="haiku")
    parser.add_argument("--jobs", type=int, default=6)
    parser.add_argument("--timeout", type=int, default=400)
    parser.add_argument("--output", type=Path, help="write every answer to this JSON file")
    parser.add_argument("--yes", action="store_true", help="agree that the questions and data are sent to the model's provider")
    parser.add_argument("--serve-sql", type=Path, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.serve_sql:
        return serve_sql(args.serve_sql)
    if not args.data:
        parser.error("name a folder for the benchmark with --data")
    if not args.yes:
        parser.error("this sends the questions and what the tools answer to the provider of the model; pass --yes to agree")
    if not args.claude:
        parser.error("install Claude Code first, or pass --claude")
    if not args.binary.is_file():
        parser.error(f"no Lattice binary at {args.binary}")

    # Claude Code runs in another folder.
    args.data = args.data.resolve()
    fetch(args.data)
    questions = choose(args)
    schemas = json.loads((args.data / "schemas.json").read_text(encoding="utf-8"))
    if "lattice" in args.arms:
        for name in sorted({question["db_id"] for question in questions}):
            make_project(args.binary.resolve(), args.data, name, schemas[name])
    # The model starts in an empty folder, so that it finds nothing but its tools.
    folder = args.data / "empty"
    folder.mkdir(exist_ok=True)
    with ThreadPoolExecutor(args.jobs) as pool:
        jobs = [pool.submit(ask, arm, question, args, schemas, folder) for question in questions for arm in args.arms]
        results = [job.result() for job in jobs]
    if args.output:
        args.output.write_text(json.dumps(results, indent=2, ensure_ascii=False), encoding="utf-8")

    of = {arm: [item for item in results if item["arm"] == arm] for arm in args.arms}
    print("| | " + " | ".join(args.arms) + " |\n|---|" + "---:|" * len(args.arms))
    print("| Right answers |" + "".join(f" {sum(item['right'] for item in of[arm])} of {len(of[arm])} |" for arm in args.arms))
    for label, key, form in (("Tokens per question, median", "tokens", ",.0f"), ("Turns, median", "turns", ".0f"), ("Seconds, median", "seconds", ".1f")):
        print(f"| {label} |" + "".join(f" {statistics.median(item[key] for item in of[arm]):{form}} |" for arm in args.arms))
    print("| Cost of all questions, USD |" + "".join(f" {sum(item['cost'] for item in of[arm]):.2f} |" for arm in args.arms))
    for name in sorted({item["database"] for item in results}):
        cells = [[item["right"] for item in of[arm] if item["database"] == name] for arm in args.arms]
        print(f"| {name} |" + "".join(f" {sum(cell)} of {len(cell)} |" for cell in cells))


if __name__ == "__main__":
    main()
