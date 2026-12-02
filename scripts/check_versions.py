"""Ensure every published Lattice package uses the workspace version."""

from __future__ import annotations

import json
import tomllib
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


def read_toml(path: Path) -> dict:
    with path.open("rb") as stream:
        return tomllib.load(stream)


versions: list[tuple[str, str]] = []


def add(label: str, version: object) -> None:
    if not isinstance(version, str) or not version:
        raise SystemExit(f"{label}: missing version")
    versions.append((label, version))


cargo = read_toml(ROOT / "crates/lattice-ontology/Cargo.toml")
add("Cargo.toml", cargo["package"].get("version"))

cargo_lock = read_toml(ROOT / "Cargo.lock")
locked_crates = [p["version"] for p in cargo_lock["package"] if p["name"] == "lattice-ontology"]
if len(locked_crates) != 1:
    raise SystemExit(f"Cargo.lock: expected one lattice-ontology package, found {len(locked_crates)}")
add("Cargo.lock", locked_crates[0])

python = read_toml(ROOT / "bindings/python/pyproject.toml")
add("bindings/python/pyproject.toml", python["project"].get("version"))

node_path = ROOT / "bindings/node/package.json"
node = json.loads(node_path.read_text(encoding="utf-8"))
add("bindings/node/package.json", node.get("version"))

lock_path = ROOT / "bindings/node/package-lock.json"
node_lock = json.loads(lock_path.read_text(encoding="utf-8"))
add("bindings/node/package-lock.json", node_lock.get("version"))
add("bindings/node/package-lock.json root package", node_lock.get("packages", {}).get("", {}).get("version"))

for manifest in sorted((ROOT / "bindings/node/npm").glob("*/package.json")):
    package = json.loads(manifest.read_text(encoding="utf-8"))
    add(manifest.relative_to(ROOT).as_posix(), package.get("version"))

expected = versions[0][1]
mismatches = [(label, version) for label, version in versions if version != expected]
if mismatches:
    detail = "\n".join(f"  {label}: {version}" for label, version in versions)
    raise SystemExit(f"Package versions must all match {expected}:\n{detail}")

print(f"All {len(versions)} package version entries match {expected}.")
