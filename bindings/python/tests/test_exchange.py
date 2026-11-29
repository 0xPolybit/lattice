"""The exit criteria for the exchange formats.

The SHACL export is checked with pySHACL. Sample data that follows the design conforms. When the data breaks one rule
of the design, pySHACL must report exactly one violation, on the focus node, the property, and the constraint that the
design gives that property. A value of the wrong type can break more than one constraint of its property, and the test for
that case says so. A rule that fails for some other reason therefore fails the test. The shapes are also
checked property by property, against the constraints that the design gives each one.

The OWL export is parsed as Turtle with rdflib. Each class, enum individual, and property is checked against the
design: its type, its domain, its range, and whether it holds one value.

Two things are not checked here. SHACL Core cannot state uniqueness, so two products may share a SKU and still conform;
Lattice checks uniqueness itself, and a test records that the SHACL export does not. Opening the OWL export in Protege
is a manual check. The test dependencies are pinned in requirements-test.txt.
"""

import unittest
from pathlib import Path

import lattice_ontology as lattice
import pyshacl
from rdflib import Graph, Literal, Namespace, URIRef
from rdflib.collection import Collection
from rdflib.namespace import OWL, RDF, RDFS, XSD

REPO = Path(__file__).resolve().parents[3]
SHOP = REPO / "examples" / "shop"
NAMESPACE = "https://example.org/shop#"
EX = Namespace(NAMESPACE)
SH = Namespace("http://www.w3.org/ns/shacl#")
SKOS = Namespace("http://www.w3.org/2004/02/skos/core#")

STATUSES = ["pending", "paid", "shipped", "cancelled"]

# The properties of the shop, each with the type that the design gives it: its name, its OWL type, its domain, its
# range, and whether it holds one value (functional) or many.
PROPERTIES = [
    ("Customer.name", OWL.DatatypeProperty, EX.Customer, XSD.string, True),
    ("Customer.email", OWL.DatatypeProperty, EX.Customer, XSD.string, True),
    ("Product.sku", OWL.DatatypeProperty, EX.Product, XSD.string, True),
    ("Product.price", OWL.DatatypeProperty, EX.Product, XSD.decimal, True),
    ("Order.placed_at", OWL.DatatypeProperty, EX.Order, XSD.dateTime, True),
    ("Order.status", OWL.ObjectProperty, EX.Order, EX.OrderStatus, True),
    ("Order.customer", OWL.ObjectProperty, EX.Order, EX.Customer, True),
    ("Order.items", OWL.ObjectProperty, EX.Order, EX.Product, False),
]

SHACL_TEXT = lattice.Project.open(SHOP).export("shacl")
OWL_TEXT = lattice.Project.open(SHOP).export("owl")
SHAPES = Graph().parse(data=SHACL_TEXT, format="turtle")
OWL_GRAPH = Graph().parse(data=OWL_TEXT, format="turtle")


def sample_data():
    """A data graph that follows the design: a customer, a product, and an order that buys the product."""
    data = Graph()
    customer, product, order = EX.customer1, EX.product1, EX.order1
    data.add((customer, RDF.type, EX.Customer))
    data.add((customer, EX["Customer.name"], Literal("Ada")))
    data.add((customer, EX["Customer.email"], Literal("ada@example.org")))
    data.add((product, RDF.type, EX.Product))
    data.add((product, EX["Product.sku"], Literal("MUG-1")))
    data.add((product, EX["Product.price"], Literal("9.50", datatype=XSD.decimal)))
    data.add((order, RDF.type, EX.Order))
    data.add((order, EX["Order.placed_at"], Literal("2026-11-29T10:00:00", datatype=XSD.dateTime)))
    data.add((order, EX["Order.status"], EX["OrderStatus.paid"]))
    data.add((order, EX["Order.customer"], customer))
    data.add((order, EX["Order.items"], product))
    return data


def validate(data):
    """pySHACL's verdict, and each violation as (focus node, result path, constraint component)."""
    conforms, results, _ = pyshacl.validate(data, shacl_graph=SHAPES, inference="none")
    violations = [
        (
            results.value(result, SH.focusNode),
            results.value(result, SH.resultPath),
            results.value(result, SH.sourceConstraintComponent),
        )
        for result in results.subjects(RDF.type, SH.ValidationResult)
    ]
    return conforms, violations


def assert_one_violation(test, data, focus, path, component):
    """The data does not conform, and its only violation is the one that the design gives: the focus node, the property,
    and the constraint."""
    conforms, violations = validate(data)
    test.assertFalse(conforms)
    test.assertEqual(violations, [(focus, path, component)])


def property_shape(path):
    """The property shape whose sh:path is the property."""
    return next(SHAPES.subjects(SH.path, EX[path]))


class ShaclShapeTests(unittest.TestCase):
    """The shapes state each class and each property, with the constraints that the design gives them."""

    CONSTRAINTS = {
        "Customer.name": {SH.datatype: XSD.string, SH.minCount: Literal(1), SH.maxCount: Literal(1)},
        "Customer.email": {
            SH.datatype: XSD.string,
            SH.minCount: Literal(1),
            SH.maxCount: Literal(1),
            SH.pattern: Literal("^[^@]+@[^@]+$"),
        },
        "Product.sku": {SH.datatype: XSD.string, SH.minCount: Literal(1), SH.maxCount: Literal(1)},
        "Product.price": {
            SH.datatype: XSD.decimal,
            SH.minCount: Literal(1),
            SH.maxCount: Literal(1),
            SH.minInclusive: Literal(0),
        },
        "Order.placed_at": {SH.datatype: XSD.dateTime, SH.minCount: Literal(1), SH.maxCount: Literal(1)},
        "Order.customer": {SH["class"]: EX.Customer, SH.minCount: Literal(1), SH.maxCount: Literal(1)},
        "Order.items": {SH["class"]: EX.Product},
    }

    def test_each_class_has_a_node_shape_that_targets_it(self):
        for name in ("Customer", "Product", "Order"):
            with self.subTest(name=name):
                shape = EX[name + "Shape"]
                self.assertIn((shape, RDF.type, SH.NodeShape), SHAPES)
                self.assertIn((shape, SH.targetClass, EX[name]), SHAPES)

    def test_each_class_has_a_property_shape_for_each_of_its_properties(self):
        expected = {
            "Customer": {"Customer.name", "Customer.email"},
            "Product": {"Product.sku", "Product.price"},
            "Order": {"Order.placed_at", "Order.status", "Order.customer", "Order.items"},
        }
        for name, paths in expected.items():
            with self.subTest(name=name):
                shape = EX[name + "Shape"]
                actual = {SHAPES.value(p, SH.path) for p in SHAPES.objects(shape, SH.property)}
                self.assertEqual(actual, {EX[path] for path in paths})

    def test_each_property_shape_states_its_constraints(self):
        for path, constraints in self.CONSTRAINTS.items():
            with self.subTest(path=path):
                shape = property_shape(path)
                for predicate, value in constraints.items():
                    self.assertIn((shape, predicate, value), SHAPES)

    def test_a_relation_with_many_values_has_no_count_limits(self):
        shape = property_shape("Order.items")
        self.assertIsNone(SHAPES.value(shape, SH.minCount))
        self.assertIsNone(SHAPES.value(shape, SH.maxCount))

    def test_the_status_is_one_of_the_enum_individuals_in_order(self):
        shape = property_shape("Order.status")
        values = Collection(SHAPES, SHAPES.value(shape, SH["in"]))
        self.assertEqual(list(values), [EX["OrderStatus." + status] for status in STATUSES])


class ShaclDataTests(unittest.TestCase):
    """Sample data that follows the design conforms, and each rule of the design, when the data breaks it, is the one
    violation that pySHACL reports."""

    def test_sample_data_that_follows_the_design_conforms(self):
        conforms, violations = validate(sample_data())
        self.assertTrue(conforms)
        self.assertEqual(violations, [])

    def test_each_required_attribute_and_relation_is_checked(self):
        cases = [
            (EX.customer1, EX["Customer.name"]),
            (EX.customer1, EX["Customer.email"]),
            (EX.product1, EX["Product.sku"]),
            (EX.product1, EX["Product.price"]),
            (EX.order1, EX["Order.placed_at"]),
            (EX.order1, EX["Order.status"]),
            (EX.order1, EX["Order.customer"]),
        ]
        for focus, path in cases:
            with self.subTest(path=str(path)):
                data = sample_data()
                data.remove((focus, path, None))
                assert_one_violation(self, data, focus, path, SH.MinCountConstraintComponent)

    def test_a_relation_with_many_values_may_be_empty(self):
        data = sample_data()
        data.remove((EX.order1, EX["Order.items"], None))
        self.assertTrue(validate(data)[0])

    def test_a_value_outside_a_pattern_is_reported_on_its_property(self):
        data = sample_data()
        data.remove((EX.customer1, EX["Customer.email"], None))
        data.add((EX.customer1, EX["Customer.email"], Literal("not-an-email")))
        assert_one_violation(self, data, EX.customer1, EX["Customer.email"], SH.PatternConstraintComponent)

    def test_a_value_below_the_minimum_is_reported_on_its_property(self):
        data = sample_data()
        data.remove((EX.product1, EX["Product.price"], None))
        data.add((EX.product1, EX["Product.price"], Literal("-1", datatype=XSD.decimal)))
        assert_one_violation(self, data, EX.product1, EX["Product.price"], SH.MinInclusiveConstraintComponent)

    def test_every_status_of_the_enum_conforms(self):
        for status in STATUSES:
            with self.subTest(status=status):
                data = sample_data()
                data.remove((EX.order1, EX["Order.status"], None))
                data.add((EX.order1, EX["Order.status"], EX["OrderStatus." + status]))
                self.assertTrue(validate(data)[0])

    def test_a_value_outside_the_enum_is_reported_on_its_property(self):
        data = sample_data()
        data.remove((EX.order1, EX["Order.status"], None))
        data.add((EX.order1, EX["Order.status"], EX["OrderStatus.lost"]))
        assert_one_violation(self, data, EX.order1, EX["Order.status"], SH.InConstraintComponent)

    def test_a_customer_that_is_not_a_customer_is_reported(self):
        data = sample_data()
        data.remove((EX.order1, EX["Order.customer"], None))
        data.add((EX.order1, EX["Order.customer"], EX.product1))
        assert_one_violation(self, data, EX.order1, EX["Order.customer"], SH.ClassConstraintComponent)

    def test_a_second_customer_on_one_order_is_reported_as_too_many(self):
        data = sample_data()
        data.add((EX.customer2, RDF.type, EX.Customer))
        data.add((EX.customer2, EX["Customer.name"], Literal("Grace")))
        data.add((EX.customer2, EX["Customer.email"], Literal("grace@example.org")))
        data.add((EX.order1, EX["Order.customer"], EX.customer2))
        assert_one_violation(self, data, EX.order1, EX["Order.customer"], SH.MaxCountConstraintComponent)

    def test_an_item_that_is_not_a_product_is_reported(self):
        data = sample_data()
        data.add((EX.order1, EX["Order.items"], EX.customer1))
        assert_one_violation(self, data, EX.order1, EX["Order.items"], SH.ClassConstraintComponent)

    def test_a_price_written_as_text_breaks_the_datatype_and_the_minimum(self):
        # Text cannot be compared with a number, so the minimum is violated as well as the datatype. Both are rules
        # of the price, so the test asserts exactly these two violations.
        data = sample_data()
        data.remove((EX.product1, EX["Product.price"], None))
        data.add((EX.product1, EX["Product.price"], Literal("9.50")))
        conforms, violations = validate(data)
        self.assertFalse(conforms)
        self.assertEqual(
            set(violations),
            {
                (EX.product1, EX["Product.price"], SH.DatatypeConstraintComponent),
                (EX.product1, EX["Product.price"], SH.MinInclusiveConstraintComponent),
            },
        )

    def test_two_products_with_one_sku_conform_because_shacl_cannot_state_uniqueness(self):
        data = sample_data()
        data.add((EX.product2, RDF.type, EX.Product))
        data.add((EX.product2, EX["Product.sku"], Literal("MUG-1")))
        data.add((EX.product2, EX["Product.price"], Literal("12.00", datatype=XSD.decimal)))
        self.assertTrue(validate(data)[0])


class OwlTests(unittest.TestCase):
    def test_the_ontology_and_its_classes_are_declared_with_their_labels(self):
        self.assertIn((URIRef(NAMESPACE), RDF.type, OWL.Ontology), OWL_GRAPH)
        self.assertIn((URIRef(NAMESPACE), OWL.versionInfo, Literal("0.1.0")), OWL_GRAPH)
        for name in ("Customer", "Product", "Order", "OrderStatus"):
            self.assertIn((EX[name], RDF.type, OWL.Class), OWL_GRAPH, name)
        self.assertIn((EX.Customer, SKOS.altLabel, Literal("client")), OWL_GRAPH)
        self.assertIn((EX.Customer, SKOS.altLabel, Literal("buyer")), OWL_GRAPH)
        self.assertIn(
            (EX.Customer, RDFS.comment, Literal("A person or company that buys from the shop.")), OWL_GRAPH
        )

    def test_the_export_declares_exactly_the_properties_of_the_design(self):
        declared = set(OWL_GRAPH.subjects(RDF.type, OWL.DatatypeProperty)) | set(
            OWL_GRAPH.subjects(RDF.type, OWL.ObjectProperty)
        )
        self.assertEqual(declared, {EX[name] for name, *_ in PROPERTIES})

    def test_each_property_has_its_type_domain_range_and_functionality(self):
        for name, kind, domain, range_, functional in PROPERTIES:
            with self.subTest(property=name):
                prop = EX[name]
                self.assertIn((prop, RDF.type, kind), OWL_GRAPH)
                self.assertIn((prop, RDFS.domain, domain), OWL_GRAPH)
                self.assertIn((prop, RDFS.range, range_), OWL_GRAPH)
                self.assertEqual((prop, RDF.type, OWL.FunctionalProperty) in OWL_GRAPH, functional)

    def test_the_enum_is_the_one_of_list_of_its_individuals(self):
        equivalent = OWL_GRAPH.value(EX.OrderStatus, OWL.equivalentClass)
        one_of = OWL_GRAPH.value(equivalent, OWL.oneOf)
        self.assertEqual(list(Collection(OWL_GRAPH, one_of)), [EX["OrderStatus." + s] for s in STATUSES])
        individuals = set(OWL_GRAPH.subjects(RDF.type, EX.OrderStatus))
        self.assertEqual(individuals, {EX["OrderStatus." + s] for s in STATUSES})
        for status in STATUSES:
            self.assertIn((EX["OrderStatus." + status], RDF.type, OWL.NamedIndividual), OWL_GRAPH)

    def test_the_unique_notes_are_comments_because_owl_cannot_state_uniqueness(self):
        for name in ("Customer.email", "Product.sku"):
            self.assertIn(
                (EX[name], RDFS.comment, Literal("Unique: no two records may share a value.")), OWL_GRAPH
            )


if __name__ == "__main__":
    unittest.main()
