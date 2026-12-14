"""Both shared-import examples must produce the same golden output as the Rust and Node tests."""

import unittest
from pathlib import Path

import lattice_ontology

REPO = Path(__file__).resolve().parents[3]
EXAMPLES = REPO / "examples" / "shared-imports"
EXPECTED = EXAMPLES / "expected"
PROJECTS = ("shop", "clinic")


class SharedImportTests(unittest.TestCase):
    def test_projects_match_the_golden_output(self):
        for name in PROJECTS:
            with self.subTest(project=name):
                project = lattice_ontology.Project.open(EXAMPLES / name)
                self.assertTrue(project.is_valid(), project.diagnostics())
                self.assertEqual(
                    project.show(), (EXPECTED / f"{name}.show.txt").read_text(encoding="utf-8")
                )
                self.assertEqual(
                    project.export("linkml"),
                    (EXPECTED / f"{name}.linkml.yaml").read_text(encoding="utf-8"),
                )

    def test_the_shared_terms_follow_the_projects_own_terms(self):
        shop = lattice_ontology.Project.open(EXAMPLES / "shop")
        self.assertEqual(shop.classes(), ["Customer", "Party"])
        self.assertEqual(shop.enums()[0]["name"], "PartyKind")


if __name__ == "__main__":
    unittest.main()
