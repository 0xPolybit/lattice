# 06 · Packages and networks

> **Status:** draft v1 (2026-11-28) · package resolution and commands are planned for Phase 03 · decisions: ADR-004, ADR-015

An ontology can be shared like any other software. It travels in an ordinary package: a PyPI package, an npm package, a Cargo crate, a git repository, or a folder. Other ontologies can depend on it by name and version. The network of ontologies is the graph of those dependencies, plus the mappings between them.

Lattice does not run its own registry. Developers already have tools for installing, versioning, and publishing packages, and Lattice uses those.

## What a package contains

```text
acme-hr-ontology/                 (any package format)
├── <package metadata>            pyproject.toml, package.json, or Cargo.toml
└── ontology/
    ├── ontology.yaml             the schema, as described in 04
    ├── mappings.yaml             optional mappings to other packages
    ├── README.md                 what the ontology is for
    └── examples/                 optional sample records (JSON Lines)
```

Publishing uses the tools each ecosystem already has: `python -m build` and `uv publish` for PyPI, `npm publish` for npm, and `cargo publish` for crates. Lattice does not publish anything.

## How Lattice finds a package

| Ecosystem | How a package declares itself | How Lattice finds it |
|---|---|---|
| **Python (PyPI)** | An entry point in the `lattice.ontology` group, pointing to a function that returns the `ontology/` folder | Through the installed packages in the current Python environment |
| **Node (npm)** | A `lattice` field in `package.json`, naming the ontology file | Through `node_modules` in the project |
| **Rust (crates.io)** | A `[package.metadata.lattice]` table in `Cargo.toml` | Only from a path or a git source in version 1 |
| **Any source** | Nothing needed | From a path, or a git URL with a tag or commit |

A source override in `lattice.toml` takes priority over all of these:

```toml
[sources]
acme-hr-ontology = "git+https://github.com/acme/hr-ontology@v2.1.0"
local-core       = "path:../core-ontology"
```

## Depending on a package

In your `ontology.yaml`:

```yaml
imports:
  acme-hr-ontology: "^2.1"
```

This is the planned package-import form for Phase 03. The current Phase 02 implementation accepts a list of relative local paths and pinned Git files; see [04](04-schema-language.md) and [19](19-phase02-implementation.md).

Then:

```bash
pip install acme-hr-ontology          # or npm install, or add a source override
lattice pkg add acme-hr-ontology      # records the package in lattice.toml and lattice.lock
lattice check                         # resolves names, checks versions, and reports problems
```

Classes from an imported package are named with the package prefix, for example `acme-hr-ontology:Employee`, and can be used as a parent or as a relation target. Classes from a local or pinned Git import use their plain name instead ([19](19-phase02-implementation.md)).

## Resolution rules

1. A package name resolves to exactly one version. Two versions of the same package in one dependency tree is an error, with both paths shown.
2. The version must satisfy the range given in `imports`.
3. Sources are searched in this order: the `[sources]` overrides, the Python environment, then `node_modules`.
4. A package's digest is computed from its canonical ontology files, after normalizing formatting. `lattice.lock` stores the version, the source, and the digest.
5. `lattice pkg check` recomputes the digests and fails if any package has changed since it was locked.

## The lock file

`lattice.lock` is written by the tool and should be committed. This is the package lock, planned for Phase 03. Direct local imports use the separate, implemented `ontology.lock.json` ([19](19-phase02-implementation.md)).

```toml
version = 1

[[package]]
name = "acme-hr-ontology"
version = "2.1.0"
source = "pypi"
digest = "sha256:4f1e…"
```

## Mappings between packages

When two ontologies describe the same things with different names, a `mappings.yaml` file says how they relate:

```yaml
mappings:
  - from: shop:Customer
    to: crm:Client
    kind: same_as
    note: Both describe the paying party.
  - from: shop:Product
    to: catalogue:Item
    kind: broader
```

Allowed kinds are `same_as`, `broader`, `narrower`, and `related`. Lattice checks that both sides exist, that `broader` and `narrower` relations contain no cycles, and it warns when a `same_as` pair has very different attributes. A mapping never changes either ontology. It only describes how they relate.

## The network

`lattice graph` shows the packages and their imports, and the mappings between them, as text or as Graphviz DOT:

```text
shop 0.1.0
├── imports acme-hr-ontology ^2.1   (2.1.0, pypi)
└── imports schema-core ^1.2        (1.2.4, npm)
mappings: shop:Customer same_as crm:Client
```

A network has no central server. Each project's view of the network is the set of packages it can resolve, and `lattice graph` shows that view.

## Versions and breaking changes

Ontology packages follow semantic versioning: `MAJOR.MINOR.PATCH`.

`lattice diff old.yaml new.yaml` compares two versions and classifies each change.

| Change | Class | Why |
|---|---|---|
| Add a class, an optional attribute, or an optional relation | additive | Existing records remain valid |
| Change a description, a synonym, or an example | cosmetic | No data changes |
| Remove a class, attribute, relation, or enum value | breaking | Existing records or code may break |
| Make an attribute or relation required | breaking | Existing records may lack the value |
| Add a required attribute or relation | breaking | Existing records lack it |
| Change a type, or narrow a range or a pattern | breaking | Existing values may become invalid |
| Change a relation's `many` from true to false | breaking | Existing links may no longer fit |
| Change a relation's target class | breaking | Existing links point to the wrong kind of thing |
| Rename anything | breaking | A rename is a removal and an addition |

The version rule that follows:

- any breaking change requires a major bump;
- any additive change requires at least a minor bump;
- cosmetic changes only require a patch bump.

`lattice diff --fail-on breaking` returns an error code when a breaking change is present, so a continuous-integration job can block the release. Version 1 has no aliases for renames. A later version may add them, so that a rename need not be breaking.

## Updating

`lattice pkg update <name>` re-reads the installed package and refreshes `lattice.lock`. Upgrading the package itself is done with the normal tool (`pip install -U`, `npm update`, or `cargo update`). Lattice then warns about any change in the ontology that the new version brings.
