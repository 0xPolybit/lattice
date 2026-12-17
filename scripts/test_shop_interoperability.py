#!/usr/bin/env python3
"""Run the shop compatibility and RDF export example with a built Lattice CLI."""

import argparse
import shutil
import subprocess
import tempfile
from pathlib import Path

from rdflib import Graph, Namespace
from rdflib.namespace import OWL, RDF, RDFS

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

    print("Shop interoperability checks passed.")


if __name__ == "__main__":
    main()
