"""Compare fresh-process load and lookup. Run with a release CLI path and rdflib + pyoxigraph installed."""
import json
import os
import statistics
import sysconfig
import sys
import tempfile
from importlib.metadata import version
from pathlib import Path

from benchmark_records import run_measured

QUERY = 'SELECT ?id WHERE { ?id a <urn:Item> ; <urn:bucket> 42 }'


def lookup(engine):
    if engine == "rdflib":
        from rdflib import Graph
        graph = Graph().parse("items.nt", format="nt")
        ids = [str(row[0]) for row in graph.query(QUERY)]
    else:
        from pyoxigraph import Store, RdfFormat
        graph = Store()
        graph.bulk_load(path="items.nt", format=RdfFormat.N_TRIPLES)
        ids = [row[0].value for row in graph.query(QUERY)]
    print(json.dumps([{"id": i.removeprefix("urn:")} for i in ids]))


def compare(folder, binary, count=10000):
    (folder / "data").mkdir()
    (folder / "ontology.yaml").write_text(
        "name: items\nversion: 0.1.0\nclasses:\n  Item:\n    description: Item.\n"
        "    attributes:\n      bucket: {type: integer, required: true}\n"
    )
    with (folder / "data/item.jsonl").open("w") as log, (folder / "items.nt").open("w") as rdf:
        for i in range(count):
            event = {"op": "put", "id": f"i{i}", "class": "Item",
                     "attrs": {"bucket": i % 100}, "at": "2026-01-01T00:00:00Z"}
            print(json.dumps(event), file=log)
            print(f"<urn:i{i}> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <urn:Item> .", file=rdf)
            print(f'<urn:i{i}> <urn:bucket> "{i % 100}"^^<http://www.w3.org/2001/XMLSchema#integer> .', file=rdf)
    expected = sorted(f"i{i}" for i in range(42, count, 100))
    python = sys.executable
    if sys.platform == "win32" and sys.prefix != sys.base_prefix:
        # Windows venv launchers hide the interpreter's working set from run_measured.
        python = sys._base_executable
        os.environ["PYTHONPATH"] = sysconfig.get_path("purelib")
    for engine in ("lattice", "pyoxigraph", "rdflib"):
        cmd = ([binary, "query", "Item", "--where", "bucket=42", "--format", "json"]
               if engine == "lattice" else [python, str(Path(__file__).resolve()), engine])
        runs = []
        for _ in range(3):
            result = run_measured(cmd, cwd=folder)
            if result["returncode"]:
                raise RuntimeError(result["stderr"])
            if sorted(row["id"] for row in json.loads(result["stdout"])) != expected:
                raise ValueError(f"wrong results from {engine}")
            runs.append(result)
        print(engine, version(engine) if engine != "lattice" else binary,
              round(statistics.median(r["seconds"] for r in runs), 3),
              round(max(r["peak_bytes"] for r in runs) / 2**20, 1), flush=True)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: python scripts/benchmark_lookup.py PATH_TO_LATTICE")
    if sys.argv[1] in ("rdflib", "pyoxigraph"):
        lookup(sys.argv[1])
    else:
        with tempfile.TemporaryDirectory() as tmp:
            compare(Path(tmp), str(Path(sys.argv[1]).resolve()))
