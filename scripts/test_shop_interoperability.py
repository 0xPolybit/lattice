#!/usr/bin/env python3
"""Run the shop compatibility and RDF export example with a built Lattice CLI."""

import argparse
import csv
import io
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from rdflib import Graph, Literal, Namespace
from rdflib.namespace import OWL, RDF, RDFS, SKOS, XSD

from export_sssom import render as render_sssom
from test_local import ROOT, capture, run


def check_change(binary: str, project: Path, expected_exit: int) -> None:
    command = [binary, "diff", "--fail-on", "breaking", "before.yaml", "ontology.yaml"]
    result = subprocess.run(command, cwd=project, check=False)
    if result.returncode != expected_exit:
        raise SystemExit(f"Expected compatibility check exit {expected_exit}, got {result.returncode}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    binary = str(parser.parse_args().binary.resolve())
    with tempfile.TemporaryDirectory(prefix="lattice-shop-interoperability-") as temporary:
        project = Path(temporary) / "shop"
        shutil.copytree(ROOT / "examples" / "shop-interoperability", project)
        run([binary, "check"], cwd=project)
        run([binary, "import", "products.csv", "--as", "ShopProduct", "--id-column", "id"], cwd=project)
        run([binary, "import", "offers.json", "--as", "ShopOffer", "--id-column", "id"], cwd=project)
        run([binary, "check-data"], cwd=project)

        graph = Graph().parse(data=capture([binary, "export", "owl"], cwd=project), format="turtle")
        schema_org = Namespace("https://schema.org/")
        shop = Namespace("https://example.org/shop-interoperability#")
        for term, local_class in ((schema_org.Product, shop.ShopProduct), (schema_org.Offer, shop.ShopOffer)):
            if (term, RDF.type, OWL.Class) not in graph:
                raise SystemExit(f"RDF export is missing imported class {term}")
            if (local_class, RDFS.subClassOf, term) not in graph:
                raise SystemExit(f"RDF export is missing superclass {term} for {local_class}")
            if (local_class, SKOS.broadMatch, term) not in graph:
                raise SystemExit(f"RDF export is missing the broad match from {local_class} to {term}")

        sssom = render_sssom(
            json.loads(capture([binary, "export", "jsonschema"], cwd=project)),
            json.loads((project / "prefixes.json").read_text(encoding="utf-8")),
            "https://example.org/shop-interoperability/mappings",
            "https://spdx.org/licenses/MIT.html",
        )
        table = csv.DictReader(io.StringIO(sssom.split("\n", 3)[3]), delimiter="\t")
        triples = {(row["subject_id"], row["predicate_id"], row["object_id"]) for row in table}
        if triples != {
            ("shop:ShopProduct", "skos:broadMatch", "sdo:Product"),
            ("shop:ShopOffer", "skos:broadMatch", "sdo:Offer"),
        }:
            raise SystemExit(f"Unexpected SSSOM triples: {triples}")

        output = project / "shop.jsonld"
        base = "https://example.org/datasets/demo/"
        export = [
            sys.executable, "-B", str(ROOT / "scripts" / "export_shop_jsonld.py"),
            "--binary", binary, "--project", str(project), "--base", base, "--output", str(output),
        ]
        run(export)
        records = Graph().parse(output, format="json-ld")
        product = Namespace(base)["ShopProduct/id-product-1"]
        offer = Namespace(base)["ShopOffer/id-offer-1"]
        if set(records) != {
            (product, RDF.type, shop.ShopProduct),
            (product, shop["ShopProduct.sku"], Literal("BOOK-001")),
            (offer, RDF.type, shop.ShopOffer),
            (offer, shop["ShopOffer.price"], Literal("12.5", datatype=XSD.decimal)),
            (offer, shop["ShopOffer.item"], product),
        }:
            raise SystemExit("Unexpected JSON-LD record graph")

        ontology = project / "ontology.yaml"
        baseline = ontology.read_text(encoding="utf-8")
        shutil.copyfile(ontology, project / "before.yaml")
        ontology.write_text(baseline.replace(
            "sku: {type: string, required: true}",
            "sku: {type: string, required: true}\n      label: {type: string}",
        ), encoding="utf-8")
        check_change(binary, project, expected_exit=0)
        run([binary, "check-data"], cwd=project)

        ontology.write_text(baseline.replace("required: true, min: 0", "required: true, min: 20"), encoding="utf-8")
        check_change(binary, project, expected_exit=1)
        result = subprocess.run([binary, "check-data"], cwd=project, check=False)
        if result.returncode != 1:
            raise SystemExit(f"Expected the stricter price floor to reject existing records, got {result.returncode}")
        previous_output = output.read_bytes()
        if subprocess.run(export, check=False).returncode == 0 or output.read_bytes() != previous_output:
            raise SystemExit("JSON-LD export should reject invalid records and preserve the existing output")

    print("Shop interoperability checks passed.")


if __name__ == "__main__":
    main()
