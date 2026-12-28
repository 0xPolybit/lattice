#!/usr/bin/env python3
"""Measure how much Lattice helps an assistant answer questions about records.

The same model answers the same questions twice: once with a folder of plain CSV tables that it can
read and search, and once with the Lattice tools. The script compares the right answers, tokens,
turns, and time. It needs Claude Code (`claude`), installed and signed in, and sends the questions
and records to its provider.

    cargo build --release --locked -p lattice-ontology --bin lattice
    python scripts/measure_answers.py --yes                     # a generated shop with 12 questions
    python scripts/measure_answers.py --yes --project ./my-project --questions questions.json

`questions.json` is a list such as [{"question": "How many orders are paid?", "answer": 12}]. An
answer is a number, a text, or a list of texts in any order. Work the answers out yourself, not with
Lattice, or the test proves nothing.
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import random
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from decimal import Decimal, InvalidOperation
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_BINARY = ROOT / "target" / "release" / ("lattice.exe" if os.name == "nt" else "lattice")
ARMS = ("tables", "lattice")
RULES = (
    "Answer the question from the data only. End with one line that starts with ANSWER: and holds "
    "just the answer: a plain number, a text, or ids separated by commas. Write ANSWER: none for an "
    "empty list. Round money to 2 decimals.\n\nQuestion: "
)
FIRST = "Ada Grace Alan Edsger Barbara Donald Radia Ken Margaret Linus Frances John".split()
LAST = "Moss Reed Stone Vale Woods Lake Hill Frost".split()


def make_shop(project: Path, size: int) -> list[dict]:
    """Writes a shop with 60 customers, 40 products, and `size` orders, and answers its questions.

    The answers come from the generated values themselves, never from Lattice.
    """
    pick = random.Random(7)
    shutil.copytree(ROOT / "examples" / "shop", project, ignore=shutil.ignore_patterns("data", ".lattice", "*.json"))
    names = pick.sample([f"{first} {last}" for first in FIRST for last in LAST], 60)
    customers = {f"cust-{n:03}": {"name": name, "email": f"{name.lower().replace(' ', '.')}@example.test"}
                 for n, name in enumerate(names, 1)}
    products = {f"prod-{n:03}": {"sku": f"SKU-{pick.randrange(1000, 9999)}-{n:02}", "price": str(Decimal(pick.randrange(300, 9900)) / 100)}
                for n in range(1, 41)}
    # Three customers never order.
    buyers = sorted(pick.sample(sorted(customers), 57))
    orders = {}
    for n in range(1, size + 1):
        status = pick.choices(["pending", "paid", "shipped", "cancelled"], [15, 30, 45, 10])[0]
        month, day = pick.randrange(1, 12), pick.randrange(1, 28)
        orders[f"ord-{n:04}"] = {
            "attrs": {"placed_at": f"2026-{month:02}-{day:02}T{pick.randrange(8, 20):02}:{pick.randrange(60):02}:00Z", "status": status},
            "customer": pick.choice(buyers) if n % 9 else buyers[4],
            "items": sorted(pick.sample(sorted(products), pick.randrange(1, 4))),
        }

    data = project / "data"
    data.mkdir()

    def write(name: str, lines: list[dict]) -> None:
        stamp = {"at": "2026-12-01T00:00:00Z", "source": "generated"}
        (data / f"{name}.jsonl").write_text("".join(json.dumps({**line, **stamp}) + "\n" for line in lines), encoding="utf-8")

    write("customer", [{"op": "put", "class": "Customer", "id": key, "attrs": value} for key, value in customers.items()])
    write("product", [{"op": "put", "class": "Product", "id": key, "attrs": {**value, "price": float(value["price"])}}
                      for key, value in products.items()])
    lines = []
    for key, order in orders.items():
        lines.append({"op": "put", "class": "Order", "id": key, "attrs": order["attrs"]})
        lines += [{"op": "link", "class": "Order", "id": key, "relation": relation, "to": to}
                  for relation, to in [("customer", order["customer"]), *(("items", item) for item in order["items"])]]
    write("order", lines)

    def worth(some: list[dict]) -> str:
        return str(sum((Decimal(products[item]["price"]) for order in some for item in order["items"]), Decimal(0)))

    every = list(orders.values())
    having = lambda status: [order for order in every if order["attrs"]["status"] == status]  # noqa: E731
    by_customer = Counter(order["customer"] for order in every)
    top, second = by_customer.most_common(2)
    assert top[1] > second[1], "the question needs one busiest customer"
    someone = buyers[20]
    theirs = [order for order in every if order["customer"] == someone]
    name = customers[someone]["name"]
    item = max(products, key=lambda key: sum(key in order["items"] for order in having("cancelled")))
    march = [order for order in every if order["attrs"]["placed_at"].startswith("2026-03")]
    average = sum(Decimal(product["price"]) for product in products.values()) / len(products)
    return [
        {"question": "How many orders have been shipped?", "answer": len(having("shipped"))},
        {"question": "What are all the paid orders worth together, adding up the prices of their products?", "answer": worth(having("paid"))},
        {"question": "Which customer has placed the most orders? Give the id.", "answer": top[0]},
        {"question": f"How many orders has {name} placed?", "answer": len(theirs)},
        {"question": f"What are all the orders of {name} worth together, adding up the prices of their products?", "answer": worth(theirs)},
        {"question": f"Which cancelled orders contain the product {products[item]['sku']}? Give the order ids.",
         "answer": [key for key, order in orders.items() if order["attrs"]["status"] == "cancelled" and item in order["items"]]},
        {"question": "What is the average price of our products?", "answer": str(round(average, 2))},
        {"question": "How many orders were placed in March 2026?", "answer": len(march)},
        {"question": "Which clients have never bought anything? Give the ids.", "answer": sorted(set(customers) - set(by_customer))},
        {"question": "What is the email address of whoever placed order ord-0123?", "answer": customers[orders["ord-0123"]["customer"]]["email"]},
        {"question": "What is the most expensive product in our shipped orders? Give the id.",
         "answer": max((item for order in having("shipped") for item in order["items"]), key=lambda key: Decimal(products[key]["price"]))},
        {"question": "What is the value of our pending orders placed in October 2026, adding up the prices of their products?",
         "answer": worth([order for order in having("pending") if order["attrs"]["placed_at"].startswith("2026-10")])},
    ]


def write_tables(lattice: Path, project: Path, folder: Path) -> None:
    """The current records, one CSV file for each class. Several links share a cell, split by `;`."""
    folder.mkdir()
    for log in sorted((project / "data").glob("*.jsonl")):
        with log.open(encoding="utf-8") as lines:
            name = json.loads(next(lines))["class"]
        answer = subprocess.run([lattice, "query", name, "--format", "json"], cwd=project, capture_output=True, check=True)
        rows = [{"id": record["id"], **record["attrs"], **{key: ";".join(to) for key, to in record["relations"].items()}}
                for record in json.loads(answer.stdout)]
        columns = list(dict.fromkeys(key for row in rows for key in row))
        with (folder / f"{log.stem}.csv").open("w", encoding="utf-8", newline="") as file:
            writer = csv.DictWriter(file, columns)
            writer.writeheader()
            writer.writerows(rows)


def is_right(said: str, answer: object) -> bool:
    clean = lambda text: str(text).strip().strip("`*'\".").casefold()  # noqa: E731
    if isinstance(answer, list):
        # An id may be written with its class, as in Order/ord-1.
        items = {clean(item).split("/")[-1] for item in said.split(",")} - {"", "none"}
        return items == {clean(item) for item in answer}
    try:
        number = Decimal(str(answer))
    except InvalidOperation:
        return clean(said).split("/")[-1] == clean(answer)
    found = re.search(r"-?\d[\d,]*(\.\d+)?", said)
    return found is not None and abs(Decimal(found[0].replace(",", "")) - number) < Decimal("0.005")


def run_claude(args: argparse.Namespace, options: list[str], prompt: str, folder: Path) -> dict:
    """Asks Claude Code once, with no settings of the user, so that hooks and memory do not change the result."""
    command = [args.claude, "-p", "--output-format", "json", "--setting-sources", "project", "--strict-mcp-config", "--model", args.model]
    run = subprocess.run(command + options, input=prompt, cwd=folder, capture_output=True, text=True, encoding="utf-8", timeout=args.timeout)
    try:
        out = json.loads(run.stdout)
    except json.JSONDecodeError:
        raise SystemExit(f"claude failed: {run.stderr.strip() or run.stdout.strip()}") from None
    if out.get("is_error"):
        raise SystemExit(f"claude failed: {out.get('result')}")
    return out


def tokens(out: dict) -> int:
    return sum(out["usage"].get(key, 0) for key in ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"))


def ask(arm: str, question: dict, args: argparse.Namespace, folders: dict[str, Path], config: Path) -> dict:
    if arm == "tables":
        options = ["--tools", "Read,Grep,Glob"]
        prompt = f"The data is in the CSV files of this folder: {', '.join(sorted(path.name for path in folders[arm].iterdir()))}. "
    else:
        options = ["--tools", "", "--mcp-config", str(config), "--allowedTools", "mcp__lattice"]
        prompt = "The data is in a Lattice project, which the lattice tools read. "
    out = run_claude(args, options, prompt + RULES + question["question"], folders[arm])
    said = re.findall(r"ANSWER:\s*(.*)", out["result"])
    return {
        "arm": arm, "question": question["question"], "answer": question["answer"], "said": said[-1] if said else "",
        "right": bool(said) and is_right(said[-1], question["answer"]),
        "tokens": tokens(out), "output": out["usage"]["output_tokens"], "turns": out["num_turns"], "seconds": out["duration_ms"] / 1000,
        "cost": out["total_cost_usd"], "models": sorted(out["modelUsage"]),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--project", type=Path, help="your own project, with --questions")
    parser.add_argument("--questions", type=Path)
    parser.add_argument("--orders", type=int, default=400, help="orders in the generated shop, at least 200")
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--claude", default=shutil.which("claude"))
    parser.add_argument("--model", default="haiku")
    parser.add_argument("--runs", type=int, default=1, help="times to ask each question")
    parser.add_argument("--jobs", type=int, default=6)
    parser.add_argument("--timeout", type=int, default=300)
    parser.add_argument("--output", type=Path, help="write every answer to this JSON file")
    parser.add_argument("--yes", action="store_true", help="agree that the records are sent to the model's provider")
    args = parser.parse_args()
    if (args.project is None) != (args.questions is None):
        parser.error("give --project and --questions together")
    if not args.yes:
        parser.error("this sends the records to the provider of the model; pass --yes to agree")
    if not args.claude:
        parser.error("install Claude Code first, or pass --claude")
    if not args.binary.is_file():
        parser.error(f"no Lattice binary at {args.binary}")

    with tempfile.TemporaryDirectory(prefix="lattice-answers-") as work:
        project = args.project.resolve() if args.project else Path(work) / "shop"
        questions = json.loads(args.questions.read_text(encoding="utf-8")) if args.questions else make_shop(project, args.orders)
        binary = args.binary.resolve()
        subprocess.run([binary, "check"], cwd=project, check=True, stdout=subprocess.DEVNULL)
        folders = {"tables": Path(work) / "tables", "lattice": Path(work) / "empty"}
        write_tables(binary, project, folders["tables"])
        folders["lattice"].mkdir()
        config = Path(work) / "mcp.json"
        config.write_text(json.dumps({"mcpServers": {"lattice": {"command": str(binary), "args": ["mcp", str(project), "--read-only"]}}}))
        with ThreadPoolExecutor(args.jobs) as pool:
            jobs = [pool.submit(ask, arm, question, args, folders, config)
                    for _ in range(args.runs) for question in questions for arm in ARMS]
            results = [job.result() for job in jobs]

    if args.output:
        args.output.write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(f"{len(questions)} questions, {args.runs} run(s), {', '.join(results[0]['models'])}\n")
    print("| | Plain tables | Lattice |\n|---|---:|---:|")
    of = {arm: [item for item in results if item["arm"] == arm] for arm in ARMS}
    print("| Right answers |" + "".join(f" {sum(item['right'] for item in of[arm])} of {len(of[arm])} |" for arm in ARMS))
    for label, key, form in (("Tokens per question, median", "tokens", ",.0f"), ("Turns, median", "turns", ".0f"),
                             ("Seconds, median", "seconds", ".1f")):
        print(f"| {label} |" + "".join(f" {statistics.median(item[key] for item in of[arm]):{form}} |" for arm in ARMS))
    print("| Cost of all questions, USD |" + "".join(f" {sum(item['cost'] for item in of[arm]):.2f} |" for arm in ARMS))
    print("\n| Question | Plain tables | Lattice |\n|---|---:|---:|")
    for question in questions:
        cells = [[item["right"] for item in of[arm] if item["question"] == question["question"]] for arm in ARMS]
        print(f"| {question['question']} |" + "".join(f" {sum(cell)}/{len(cell)} |" for cell in cells))
    for item in results:
        if not item["right"]:
            print(f"wrong ({item['arm']}): {item['question']} expected {item['answer']}, got {item['said'] or 'no answer'}", file=sys.stderr)


if __name__ == "__main__":
    main()
