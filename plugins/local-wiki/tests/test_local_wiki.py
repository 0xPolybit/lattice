"""Offline tests for the separate local-wiki source plugin."""

from __future__ import annotations

import ast
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

PACKAGE = Path(__file__).resolve().parents[1]
PLUGIN = PACKAGE / "local_wiki.py"
FIXTURE_WIKI = PACKAGE / "fixtures" / "wiki"


def run_plugin(arguments: list[str], stdin_text: str | None = None) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(PLUGIN), *arguments],
        input=stdin_text,
        text=True,
        encoding="utf-8",
        capture_output=True,
        check=False,
    )


class LocalWikiPluginTests(unittest.TestCase):
    def test_describe_prints_protocol_one_metadata(self) -> None:
        result = run_plugin(["--describe"])
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stderr, "")
        description = json.loads(result.stdout)
        self.assertEqual(description["protocol"], 1)
        self.assertEqual(description["name"], "local-wiki")
        self.assertTrue(description["description"])
        self.assertEqual(description["capabilities"], ["documents"])

    def test_ingests_fixture_wiki_as_json_lines_documents(self) -> None:
        request = json.dumps({"protocol": 1, "input": str(FIXTURE_WIKI)}) + "\n"
        result = run_plugin([], request)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stderr, "")
        documents = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertEqual(
            [document["id"] for document in documents],
            [
                "doc:wiki:handbook/customer.md",
                "doc:wiki:handbook/orders.md",
            ],
        )
        first = documents[0]
        self.assertEqual(first["source"], "handbook/customer.md")
        self.assertEqual(
            first["text"],
            (FIXTURE_WIKI / "handbook" / "customer.md").read_text(encoding="utf-8"),
        )
        self.assertEqual(
            first["metadata"],
            {"plugin": "local-wiki", "path": "handbook/customer.md"},
        )

    def test_skips_non_markdown_hidden_and_symlink_entries(self) -> None:
        with tempfile.TemporaryDirectory(prefix="local-wiki-test-") as temporary:
            root = Path(temporary)
            (root / "notes").mkdir()
            (root / "notes" / "kept.md").write_text("Kept note.", encoding="utf-8")
            (root / "notes" / "skip.txt").write_text("Not Markdown.", encoding="utf-8")
            (root / ".hidden").mkdir()
            (root / ".hidden" / "secret.md").write_text("Hidden.", encoding="utf-8")
            request = json.dumps({"protocol": 1, "input": str(root)}) + "\n"
            result = run_plugin([], request)
            self.assertEqual(result.returncode, 0, result.stderr)
            documents = [json.loads(line) for line in result.stdout.splitlines()]
            self.assertEqual([document["id"] for document in documents], ["doc:wiki:notes/kept.md"])

    def test_rejects_bad_requests(self) -> None:
        cases = [
            "",
            "not json\n",
            "[]\n",
            json.dumps({"input": str(FIXTURE_WIKI)}) + "\n",
            json.dumps({"protocol": 2, "input": str(FIXTURE_WIKI)}) + "\n",
            json.dumps({"protocol": 1}) + "\n",
            json.dumps({"protocol": 1, "input": str(FIXTURE_WIKI), "extra": True}) + "\n",
            json.dumps({"protocol": 1, "input": 5}) + "\n",
        ]
        for request in cases:
            with self.subTest(request=request):
                result = run_plugin([], request)
                self.assertEqual(result.returncode, 1)
                self.assertEqual(result.stdout, "")
                self.assertIn("local-wiki:", result.stderr)

    def test_missing_or_empty_folder_and_non_utf8_file_fail_cleanly(self) -> None:
        with tempfile.TemporaryDirectory(prefix="local-wiki-test-") as temporary:
            root = Path(temporary)
            missing = json.dumps({"protocol": 1, "input": str(root / "missing")}) + "\n"
            result = run_plugin([], missing)
            self.assertEqual(result.returncode, 1)
            self.assertIn("does not exist", result.stderr)

            empty = json.dumps({"protocol": 1, "input": str(root)}) + "\n"
            result = run_plugin([], empty)
            self.assertEqual(result.returncode, 1)
            self.assertIn("no Markdown", result.stderr)

            (root / "broken.md").write_bytes(b"\xff\xfe not utf-8")
            result = run_plugin([], empty)
            self.assertEqual(result.returncode, 1)
            self.assertEqual(result.stdout, "")
            self.assertIn("cannot read", result.stderr)

    def test_plugin_source_imports_no_lattice_code(self) -> None:
        source = PLUGIN.read_text(encoding="utf-8")
        tree = ast.parse(source)
        imported: list[str] = []
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                imported.extend(alias.name for alias in node.names)
            elif isinstance(node, ast.ImportFrom) and node.module:
                imported.append(node.module)
        for module in imported:
            self.assertFalse(module == "lattice" or module.startswith("lattice."), module)
            self.assertNotIn("lattice_ontology", module)
        self.assertNotIn("LATTICE_", source)

    def test_works_from_a_folder_path_with_spaces_and_metacharacters(self) -> None:
        with tempfile.TemporaryDirectory(prefix="local-wiki-test-") as temporary:
            target = Path(temporary) / "plugin dir & $HOME"
            target.mkdir()
            copied = target / "local_wiki.py"
            shutil.copy2(PLUGIN, copied)
            request = json.dumps({"protocol": 1, "input": str(FIXTURE_WIKI)}) + "\n"
            result = subprocess.run(
                [sys.executable, str(copied)],
                input=request,
                text=True,
                encoding="utf-8",
                capture_output=True,
                check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(len(result.stdout.splitlines()), 2)


if __name__ == "__main__":
    unittest.main()
