#!/usr/bin/env python3
"""Project explicit IRI mappings from a Lattice JSON Schema export into SSSOM/TSV."""

import argparse
import csv
import io
import json
import re
import sys
from pathlib import Path
from urllib.parse import urlsplit


PREDICATES = {
    "exact": "skos:exactMatch",
    "close": "skos:closeMatch",
    "broad": "skos:broadMatch",
    "narrow": "skos:narrowMatch",
}
PREFIXES = {
    "skos": "http://www.w3.org/2004/02/skos/core#",
    "semapv": "https://w3id.org/semapv/vocab/",
}


def require_iri(value: str) -> str:
    # This prototype accepts HTTP(S) identifiers, without resolving them.
    parsed = urlsplit(value)
    if parsed.scheme not in {"http", "https"} or not parsed.hostname or any(c.isspace() for c in value):
        raise ValueError(f"Expected an absolute HTTP(S) IRI, got {value!r}")
    return value


def contract(iri: str, prefixes: dict[str, str]) -> str:
    require_iri(iri)
    for prefix, base in sorted(prefixes.items(), key=lambda pair: (-len(pair[1]), pair[0])):
        if iri.startswith(base) and len(iri) > len(base):
            suffix = iri[len(base):]
            if ":" not in suffix:
                return f"{prefix}:{suffix}"
    raise ValueError(f"No matching prefix with a usable local identifier for {iri}")


def render(schema: dict, prefixes: dict[str, str], identifier: str, license_iri: str) -> str:
    for prefix, base in prefixes.items():
        if not re.fullmatch(r"[A-Za-z][A-Za-z0-9_.-]*", prefix) or prefix in PREFIXES:
            raise ValueError(f"Invalid or reserved prefix {prefix!r}")
        require_iri(base)
    prefixes = PREFIXES | prefixes
    if len(set(prefixes.values())) != len(prefixes):
        raise ValueError("Each prefix must identify a different namespace")
    mappings = schema.get("x-lattice-mappings")
    if not mappings:
        raise ValueError("The JSON Schema export has no Lattice mappings")

    output = io.StringIO(newline="")
    for key, value in {
        "mapping_set_id": require_iri(identifier),
        "license": require_iri(license_iri),
        "curie_map": prefixes,
    }.items():
        print(f"# {key}: {json.dumps(value, sort_keys=True)}", file=output)
    writer = csv.writer(output, delimiter="\t", lineterminator="\n")
    writer.writerow(["subject_id", "predicate_id", "object_id", "mapping_justification", "comment"])
    for mapping in mappings:
        writer.writerow([
            contract(mapping["from"], prefixes),
            PREDICATES[mapping["match"]],
            contract(mapping["to"], prefixes),
            "semapv:UnspecifiedMatching",
            mapping["evidence"],
        ])
    return output.getvalue()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("schema", type=Path, help="file produced by lattice export jsonschema")
    parser.add_argument("--prefixes", required=True, type=Path, help="JSON object of prefix names and base IRIs")
    parser.add_argument("--mapping-set-id", required=True)
    parser.add_argument("--license", required=True)
    args = parser.parse_args()
    try:
        document = render(
            json.loads(args.schema.read_text(encoding="utf-8")),
            json.loads(args.prefixes.read_text(encoding="utf-8")),
            args.mapping_set_id,
            args.license,
        )
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        parser.error(str(error))
    sys.stdout.buffer.write(document.encode("utf-8"))


if __name__ == "__main__":
    main()
