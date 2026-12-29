"""Tests for the Python library. The export tests read the golden files of the Rust crate, so the Python
output is checked against the same files as the Rust output."""

import pickle
import sys
import tempfile
import unittest
from decimal import Decimal
from pathlib import Path

import lattice_ontology as lattice

REPO = Path(__file__).resolve().parents[3]
SHOP = REPO / "examples" / "shop"
CORE_GOLDEN = REPO / "crates" / "lattice-ontology" / "tests" / "golden"

SMALL = """name: shop
version: 0.1.0
description: A test design.
classes:
  Customer:
    description: A buyer.
    attributes:
      name: {type: string, required: true}
      email: {type: string}
"""

BROKEN = """name: shop
version: 0.1.0
description: A test design.
classes:
  Order:
    description: An order.
    relations:
      customer: {to: Custmer, required: true}
"""

PARTIES = """name: demo
version: 0.1.0
classes:
  Party:
    description: A person or organisation.
    abstract: true
    attributes:
      name: {type: string, required: true}
    relations:
      owns: {to: Asset, many: true}
  Asset:
    description: Something that can be owned.
  Customer:
    is_a: Party
    description: A buyer.
    attributes:
      email: {type: string, required: true}
"""

PRICES = """name: demo
version: 0.1.0
classes:
  Product:
    description: A product.
    attributes:
      weight: {type: decimal, min: 0, max: 100.5}
"""

# A valid design whose attribute name is a Python keyword, so the Python export refuses it on line 7.
FROM_ATTRIBUTE = """name: shop
version: 0.1.0
classes:
  Order:
    description: An order.
    attributes:
      from: {type: string}
"""

# A valid design without a namespace, which the OWL export refuses.
NO_NAMESPACE = """name: shop
version: 0.1.0
description: A test design.
classes:
  Thing:
    description: A thing.
"""


def product_with_min(value):
    """A design with one decimal attribute whose minimum is the given text, as written."""
    return f"""name: demo
version: 0.1.0
classes:
  Product:
    description: A product.
    attributes:
      weight: {{type: decimal, min: {value}}}
"""


def minimum_of_weight(text):
    """The minimum of the one attribute in a design made by product_with_min."""
    return lattice.Project.from_text(product_with_min(text)).class_info("Product")["attributes"][0][
        "min"
    ]


class OpenTests(unittest.TestCase):
    def test_the_shop_opens_and_checks(self):
        project = lattice.Project.open(SHOP)
        self.assertTrue(project.is_valid())
        self.assertEqual(project.classes(), ["Customer", "Product", "Order"])
        self.assertTrue(project.path.endswith("ontology.yaml"))

    def test_a_missing_file_raises_file_not_found_error(self):
        with self.assertRaises(FileNotFoundError):
            lattice.Project.open(REPO / "missing" / "design.yaml")

    def test_a_design_from_text_has_no_path(self):
        self.assertIsNone(lattice.Project.from_text(SMALL).path)


class OpenFileTests(unittest.TestCase):
    def test_a_design_file_opens_by_its_own_name(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "design.yaml"
            path.write_bytes(SMALL.encode("utf-8"))
            project = lattice.Project.open(path)
            self.assertEqual(project.classes(), ["Customer"])
            self.assertTrue(project.path.endswith("design.yaml"))

    def test_a_file_that_is_not_utf8_is_reported_and_not_checked(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "ontology.yaml"
            path.write_bytes(b"name: shop\nversion: 0.1.0\ndescription: caf\xe9\n")
            project = lattice.Project.open(path)
            self.assertFalse(project.is_valid())
            self.assertTrue(any(d["code"] == "LAT-E010" for d in project.diagnostics()))


class ValidationTests(unittest.TestCase):
    def test_errors_are_listed_with_their_places_and_refuse_the_operations(self):
        project = lattice.Project.from_text(BROKEN)
        self.assertFalse(project.is_valid())
        self.assertGreaterEqual(project.counts()["errors"], 1)
        finding = next(d for d in project.diagnostics() if d["code"] == "LAT-E002")
        self.assertEqual(finding["severity"], "error")
        self.assertEqual(finding["line"], 8)
        with self.assertRaises(lattice.ValidationError) as caught:
            project.show()
        self.assertIsInstance(caught.exception, lattice.LatticeError)
        listed = next(d for d in caught.exception.diagnostics if d["code"] == "LAT-E002")
        self.assertEqual(listed["line"], 8)

    def test_diff_refuses_a_side_with_errors(self):
        with self.assertRaises(lattice.ValidationError):
            lattice.Project.from_text(SMALL).diff(lattice.Project.from_text(BROKEN))
        with self.assertRaises(lattice.ValidationError):
            lattice.Project.from_text(BROKEN).diff(lattice.Project.from_text(SMALL))


class ExportTests(unittest.TestCase):
    """The shop exports to the same golden files that the Rust tests read."""

    GOLDEN_FILES = {
        "owl": "tests/golden/export/shop.owl.ttl",
        "shacl": "tests/golden/export/shop.shacl.ttl",
        "jsonschema": "tests/golden/export/shop.schema.json",
        "python": "tests/golden/export/shop.python.py",
        "typescript": "tests/golden/export/shop.typescript.ts",
        "markdown": "tests/golden/export/shop.md",
    }

    def test_every_format_matches_the_golden_file(self):
        project = lattice.Project.open(SHOP)
        for format_name, golden in self.GOLDEN_FILES.items():
            with self.subTest(format=format_name):
                expected = (REPO / "crates" / "lattice-ontology" / golden).read_text(
                    encoding="utf-8"
                )
                self.assertEqual(project.export(format_name), expected)

    def test_an_unknown_format_is_a_value_error_that_lists_the_formats(self):
        with self.assertRaises(ValueError) as caught:
            lattice.Project.open(SHOP).export("pdf")
        self.assertIn("markdown", str(caught.exception))

    def test_an_export_refusal_lists_each_problem(self):
        project = lattice.Project.from_text(FROM_ATTRIBUTE)
        with self.assertRaises(lattice.ExportError) as caught:
            project.export("python")
        self.assertIsInstance(caught.exception, lattice.LatticeError)
        self.assertIn("cannot express", str(caught.exception))
        problem = next(d for d in caught.exception.diagnostics if d["code"] == "LAT-E020")
        self.assertEqual(problem["line"], 7)
        self.assertIn("from", problem["message"])

    def test_an_owl_export_without_a_namespace_lists_the_problem(self):
        with self.assertRaises(lattice.ExportError) as caught:
            lattice.Project.from_text(NO_NAMESPACE).export("owl")
        self.assertTrue(any(d["code"] == "LAT-E020" for d in caught.exception.diagnostics))


class ShowTests(unittest.TestCase):
    def test_the_shop_show_matches_the_golden_file(self):
        expected = (CORE_GOLDEN / "shop-show.txt").read_text(encoding="utf-8")
        self.assertEqual(lattice.Project.open(SHOP).show(), expected)

    def test_show_class_prints_the_class_with_what_it_inherits(self):
        text = lattice.Project.from_text(PARTIES).show_class("Customer")
        self.assertIn("inherited from Party", text)

    def test_a_comment_in_the_design_stops_the_layout(self):
        with self.assertRaises(lattice.LatticeError) as caught:
            lattice.Project.open(SHOP).canonical_text()
        self.assertIn("comment", str(caught.exception))

    def test_canonical_text_is_stable_for_a_design_without_comments(self):
        first = lattice.Project.from_text(SMALL).canonical_text()
        second = lattice.Project.from_text(first).canonical_text()
        self.assertEqual(first, second)


class QueryTests(unittest.TestCase):
    def test_a_class_lists_its_inherited_members_under_their_owner(self):
        info = lattice.Project.from_text(PARTIES).class_info("Customer")
        self.assertEqual(info["parent"], "Party")
        self.assertEqual([a["name"] for a in info["attributes"]], ["email", "name"])
        self.assertEqual([a["owner"] for a in info["attributes"]], ["Customer", "Party"])
        self.assertEqual(
            info["relations"],
            [
                {
                    "name": "owns",
                    "iri": None,
                    "deprecated": None,
                    "owner": "Party",
                    "target": "Asset",
                    "required": False,
                    "many": True,
                    "inverse": None,
                    "description": None,
                }
            ],
        )

    def test_numbers_are_whole_numbers_or_decimals(self):
        weight = lattice.Project.from_text(PRICES).class_info("Product")["attributes"][0]
        self.assertEqual(weight["min"], 0)
        self.assertIsInstance(weight["min"], int)
        self.assertEqual(weight["max"], Decimal("100.5"))
        self.assertIsInstance(weight["max"], Decimal)

    def test_numbers_keep_every_digit(self):
        for text, expected in (("0", 0), ("-5", -5), ("+5", 5)):
            with self.subTest(written=text):
                value = minimum_of_weight(text)
                self.assertIsInstance(value, int)
                self.assertEqual(value, expected)
        with self.subTest(written="1.0"):
            value = minimum_of_weight("1.0")
            self.assertIsInstance(value, Decimal)
            self.assertEqual(str(value), "1.0")
        with self.subTest(written="1e3"):
            value = minimum_of_weight("1e3")
            self.assertIsInstance(value, Decimal)
            self.assertEqual(value, Decimal("1e3"))

    def test_a_whole_number_longer_than_python_reads_as_int_is_a_decimal_with_every_digit(self):
        digits = "1" + "0" * 4300
        # Python refuses to read more digits than its limit as an int. Read the limit from the interpreter,
        # which is 4300 by default, and 0, meaning no limit, on older versions.
        limit = getattr(sys, "get_int_max_str_digits", lambda: 0)()
        value = minimum_of_weight(digits)
        if limit == 0 or len(digits) <= limit:
            self.assertEqual(value, int(digits))
        else:
            self.assertIsInstance(value, Decimal)
            self.assertEqual(str(value), digits)

    def test_an_unknown_class_is_refused_with_its_name(self):
        with self.assertRaises(lattice.LatticeError) as caught:
            lattice.Project.open(SHOP).class_info("Custmer")
        self.assertIn("'Custmer'", str(caught.exception))

    def test_enums_list_their_values(self):
        self.assertEqual(
            lattice.Project.open(SHOP).enums(),
            [
                {
                    "name": "OrderStatus",
                    "iri": None,
                    "deprecated": None,
                    "description": None,
                    "owned_by": None,
                    "review": None,
                    "values": ["pending", "paid", "shipped", "cancelled"],
                    "value_details": [
                        {"name": name, "iri": None, "deprecated": None}
                        for name in ["pending", "paid", "shipped", "cancelled"]
                    ],
                }
            ],
        )


class ChangeTests(unittest.TestCase):
    def test_add_class_returns_the_new_text_and_leaves_the_project_unchanged(self):
        project = lattice.Project.from_text(SMALL)
        new_text = project.add_class("Shelf")
        self.assertEqual(project.classes(), ["Customer"])
        self.assertEqual(lattice.Project.from_text(new_text).classes(), ["Customer", "Shelf"])

    def test_a_non_writing_add_leaves_the_project_unchanged(self):
        project = lattice.Project.from_text(SMALL)
        text = project.add_attribute("Customer", "phone:string")
        self.assertIn("phone", text)
        self.assertEqual(project.text, SMALL)
        self.assertEqual(
            [a["name"] for a in project.class_info("Customer")["attributes"]],
            ["name", "email"],
        )

    def test_add_relation_returns_the_text_with_the_relation(self):
        project = lattice.Project.from_text(PARTIES)
        text = project.add_relation("Customer", "placed:Asset:one:required")
        added = lattice.Project.from_text(text).class_info("Customer")["relations"]
        self.assertEqual([r["name"] for r in added], ["placed", "owns"])
        self.assertTrue(added[0]["required"])
        self.assertEqual(
            [r["name"] for r in project.class_info("Customer")["relations"]], ["owns"]
        )

    def test_a_spec_in_the_wrong_form_or_with_an_unknown_target_is_refused(self):
        project = lattice.Project.from_text(SMALL)
        with self.assertRaises(lattice.LatticeError):
            project.add_attribute("Customer", "phone")
        with self.assertRaises(lattice.LatticeError):
            project.add_relation("Customer", "owns:Nowhere:many")

    def test_write_changes_the_file_and_the_project_describes_it(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "ontology.yaml"
            path.write_bytes(SMALL.encode("utf-8"))
            project = lattice.Project.open(path)
            text = project.add_attribute(
                "Customer", "code:string:required:unique", write=True
            )
            self.assertEqual(text, path.read_bytes().decode("utf-8"))
            self.assertEqual(project.text, text)
            attributes = project.class_info("Customer")["attributes"]
            self.assertEqual(attributes[-1]["name"], "code")

    def test_a_change_to_a_design_from_text_cannot_be_written(self):
        with self.assertRaises(lattice.LatticeError) as caught:
            lattice.Project.from_text(SMALL).add_class("Shelf", write=True)
        self.assertIn("not read from a file", str(caught.exception))

    def test_diff_lists_each_change_with_its_category(self):
        before = lattice.Project.from_text(SMALL)
        after = lattice.Project.from_text(SMALL.replace("      email: {type: string}\n", ""))
        changes = before.diff(after)
        self.assertEqual(len(changes), 1)
        self.assertEqual(changes[0]["category"], "breaking")
        self.assertEqual(changes[0]["location"], "Customer.email")

    def test_find_leads_from_a_synonym_to_the_term(self):
        found = lattice.Project.open(SHOP).find("client", limit=1)
        self.assertEqual([(term["kind"], term["name"]) for term in found], [("class", "Customer")])

    def test_query_records_filters_follows_and_keeps_decimal_digits(self):
        schema = """name: records
version: 0.1.0
classes:
  Party:
    description: A party.
    abstract: true
    attributes:
      name: {type: string}
    relations:
      owns: {to: Asset, many: true}
    metrics:
      ada_owns: {total: sum:owns.amount, where: [name~Ada], owner: sales, reviewed: {by: Ada, date: 2026-12-24, digest: old}}
  Customer:
    is_a: Party
    description: A buyer.
  Asset:
    description: An asset.
    attributes:
      amount: {type: decimal}
"""
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "ontology.yaml"
            path.write_text(schema, encoding="utf-8")
            data = Path(folder) / "data"
            data.mkdir()
            (data / "customer.jsonl").write_text(
                '{"op":"put","class":"Customer","id":"c-1","attrs":{"name":"Ada Lovelace"},"at":"2026-11-28T09:00:00Z"}\n'
                '{"op":"link","class":"Customer","id":"c-1","relation":"owns","to":"a-1","at":"2026-11-28T09:02:00Z"}\n',
                encoding="utf-8",
            )
            (data / "asset.jsonl").write_text(
                '{"op":"put","class":"Asset","id":"a-1","attrs":{"amount":0.10000000000000000002},"at":"2026-11-28T09:01:00Z"}\n',
                encoding="utf-8",
            )
            result = lattice.Project.open(path).query_records(
                "Party", filters=["name~Ada"], follow=["owns"]
            )
            self.assertEqual(result[0]["id"], "c-1")
            self.assertEqual(result[0]["followed"]["owns"][0]["id"], "a-1")
            self.assertEqual(
                result[0]["followed"]["owns"][0]["attrs"]["amount"],
                Decimal("0.10000000000000000002"),
            )
            metric = lattice.Project.open(path).class_info("Customer")["metrics"][0]
            self.assertEqual(
                (metric["name"], metric["owner"], metric["filters"]), ("ada_owns", "Party", ["name~Ada"])
            )
            self.assertEqual(metric["owned_by"], "sales")
            self.assertEqual(metric["review"], {"by": "Ada", "date": "2026-12-24", "current": False})
            totals = lattice.Project.open(path).query_totals(
                "Party", totals=["sum:owns.amount", "ada_owns"], group_by=["name"]
            )
            self.assertEqual(
                totals,
                [
                    {
                        "group": {"name": "Ada Lovelace"},
                        "totals": {
                            "sum:owns.amount": Decimal("0.10000000000000000002"),
                            "ada_owns": Decimal("0.10000000000000000002"),
                        },
                    }
                ],
            )

    def test_queries_can_leave_out_sort_and_stop_early(self):
        project = lattice.Project.open(SHOP)
        orders = project.query_records(
            "Order", filters=["status!=cancelled"], sort=["placed_at:desc"], limit=1
        )
        self.assertEqual([order["id"] for order in orders], ["ord-101"])
        top = project.query_totals(
            "Order",
            totals=["sum:items.price"],
            group_by=["customer.name"],
            sort=["sum:items.price:desc"],
            limit=1,
        )
        self.assertEqual([row["group"] for row in top], [{"customer.name": "Ada Lovelace"}])
        small = project.query_totals(
            "Order",
            totals=["sum:items.price"],
            group_by=["customer.name"],
            having=["sum:items.price<20"],
        )
        self.assertEqual([row["group"] for row in small], [{"customer.name": "Grace Hopper"}])
        customers = project.query_totals("Order", group_by=["customer.id"], count_groups="customer.id")
        self.assertEqual(customers, [{"group": {}, "totals": {"count": 2}}])
        latest = {"latest": "placed_at", "for_each": "customer.id", "then_where": ["status=shipped"]}
        self.assertEqual([order["id"] for order in project.query_records("Order", **latest)], ["ord-101"])
        self.assertEqual(project.query_totals("Order", **latest), [{"group": {}, "totals": {"count": 1}}])

    def test_query_records_requires_a_project_directory(self):
        with self.assertRaises(lattice.LatticeError) as caught:
            lattice.Project.from_text(SMALL).query_records("Customer")
        self.assertIn("from text", str(caught.exception))

    def test_run_questions_passes_every_shop_question(self):
        report = lattice.Project.open(SHOP).run_questions()
        self.assertTrue(report["passed"])
        self.assertEqual(len(report["questions"]), 5)
        self.assertEqual(report["questions"][0]["number"], 1)
        self.assertTrue(all(question["passed"] for question in report["questions"]))

    def test_run_questions_in_a_folder_without_a_question_file_names_the_file(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "ontology.yaml"
            path.write_text(SMALL, encoding="utf-8")
            with self.assertRaises(lattice.LatticeError) as caught:
                lattice.Project.open(path).run_questions()
            self.assertIn("competency-questions.json", str(caught.exception))


class FileErrorTests(unittest.TestCase):
    def test_a_file_deleted_before_a_write_raises_file_not_found_error(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "ontology.yaml"
            path.write_bytes(SMALL.encode("utf-8"))
            project = lattice.Project.open(path)
            path.unlink()
            with self.assertRaises(FileNotFoundError) as caught:
                project.add_class("Shelf", write=True)
            self.assertIn("ontology.yaml", str(caught.exception))
            self.assertEqual(project.text, SMALL)
            self.assertEqual(project.classes(), ["Customer"])


class ExceptionTests(unittest.TestCase):
    def test_exceptions_are_named_by_the_package_and_survive_pickling(self):
        for exception_class in (
            lattice.LatticeError,
            lattice.ValidationError,
            lattice.ExportError,
        ):
            with self.subTest(exception=exception_class.__name__):
                self.assertEqual(exception_class.__module__, "lattice_ontology")
                copied = pickle.loads(pickle.dumps(exception_class("message")))
                self.assertIs(type(copied), exception_class)


if __name__ == "__main__":
    unittest.main()
