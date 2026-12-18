#!/usr/bin/env python3
"""Export current records from the shop interoperability example as JSON-LD."""

import argparse
import json
import sys
from decimal import Decimal
from pathlib import Path
from urllib.parse import quote, urlsplit

from test_local import capture, run


SHOP = "https://example.org/shop-interoperability#"
CONTEXT = {
    "@version": 1.1,
    "ShopProduct": f"{SHOP}ShopProduct",
    "ShopOffer": f"{SHOP}ShopOffer",
    "sku": f"{SHOP}ShopProduct.sku",
    "price": {"@id": f"{SHOP}ShopOffer.price", "@type": "http://www.w3.org/2001/XMLSchema#decimal"},
    "item": {"@id": f"{SHOP}ShopOffer.item", "@type": "@id"},
}


def export_shop(binary: str, project: Path, base: str) -> dict:
    parts = urlsplit(base)
    if (parts.scheme not in {"https", "http"} or not parts.hostname or parts.username is not None
            or "?" in base or "#" in base or any(c.isspace() for c in base)
            or not base.endswith("/")):
        raise ValueError("The dataset base must be an absolute HTTP(S) IRI ending in '/', without credentials, query, or fragment")

    def identifier(class_name: str, record_id: str) -> str:
        return f"{base}{class_name}/id-{quote(record_id, safe='')}"

    def query(class_name: str) -> list:
        # Keep the exported decimal value as text in JSON-LD, without a float round trip.
        return json.loads(capture([binary, "query", class_name, "--format", "json"], cwd=project),
                          parse_float=Decimal)

    run([binary, "check-data"], cwd=project)
    products = query("ShopProduct")
    offers = query("ShopOffer")
    product_ids = {row["id"] for row in products}
    graph = []
    for row in products:
        node = {"@id": identifier("ShopProduct", row["id"]), "@type": "ShopProduct"}
        if "sku" in row["attrs"]:
            node["sku"] = row["attrs"]["sku"]
        graph.append(node)
    for row in offers:
        node = {"@id": identifier("ShopOffer", row["id"]), "@type": "ShopOffer"}
        if "price" in row["attrs"]:
            node["price"] = format(Decimal(row["attrs"]["price"]), "f")
        targets = row["relations"].get("item", [])
        if len(targets) > 1 or any(target not in product_ids for target in targets):
            raise ValueError(f"Offer {row['id']!r} has an invalid product link")
        if targets:
            node["item"] = identifier("ShopProduct", targets[0])
        graph.append(node)
    return {"@context": CONTEXT, "@graph": graph}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--project", required=True, type=Path)
    parser.add_argument("--base", required=True, help="stable absolute dataset IRI ending with /")
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    try:
        document = export_shop(str(args.binary.resolve()), args.project.resolve(), args.base)
        args.output.write_text(json.dumps(document, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    except (OSError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
