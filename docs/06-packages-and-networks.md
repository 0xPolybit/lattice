# 06 · Packages and networks

> **Status:** implemented 2026-12-16 for installed npm and PyPI packages and the single lock file · decisions: ADR-004, ADR-015, ADR-018 · practical authoring and team workflow: [21 · Packages and team sharing](21-packages.md)

An ontology can be shared like any other software. It travels in an ordinary package: an installed
PyPI or npm package, a local folder, or a pinned Git file. Other ontologies can depend on it by name
and version. The network of ontologies is the graph of those dependencies, plus the mappings between
them.

Lattice has no registry, does not publish packages, does not install or upgrade them, and does not
run `pip`, `npm`, `cargo`, package code, or a package manager. Developers install and update packages
with the tools they already use, and Lattice reads the installed metadata and files offline.

## What a package contains

```text
acme-hr-ontology/                 an npm or PyPI package
├── package.json                  npm: name, version, lattice: "ontology/ontology.yaml"
│   or installed PyPI metadata    entry point in group lattice.ontology -> relative ontology path
└── ontology/
    ├── ontology.yaml             the schema, as described in 04
    ├── mappings.yaml             optional mappings beside the ontology
    ├── README.md                 what the ontology is for
    └── examples/                 optional sample records (JSON Lines)
```

The package's metadata `name` and `version` must match the imported package name and the top-level
`name` and `version` of its `ontology.yaml`. A package may optionally include `mappings.yaml` beside
its ontology. Other files, such as `README.md` and examples, are not part of the package digest.

For **npm**, the package lives under the importing project's `node_modules/<name>` folder as a real
directory with no links. Its `package.json` declares a string `name`, an exact `X.Y.Z` `version`, and
a relative `lattice` path to the ontology file inside the package.

For **PyPI**, Lattice asks the installed Python environment for distribution metadata through
`importlib.metadata`; it never imports package code. The distribution must have exactly one entry
point in the `lattice.ontology` group whose value is a relative file path (not a callable), and its
installed file list (`RECORD`) must list the ontology file and any `mappings.yaml` present. Set
`LATTICE_PYTHON` to choose an interpreter; otherwise `python3` and `python` are tried.

Cargo crates are not resolved as packages in this version; use a path or pinned Git source instead.
Publishing uses the normal ecosystem tools (`python -m build` and `uv publish`, `npm publish`, or
`cargo publish`), never Lattice.

## How Lattice finds a package

Discovery is offline and does not fall back to a registry or search parent folders:

| Ecosystem | Where Lattice looks | What must match |
|---|---|---|
| **npm** | `node_modules/<name>` under the project folder | `package.json` name, exact version, and relative `lattice` ontology path; real files only |
| **pypi** | Installed distribution metadata in the selected Python environment | Metadata name and version, one `lattice.ontology` entry point, ontology and mappings in the installed file list |
| **local or Git** | A relative path or pinned Git file entry in `imports` | See [19](19-phase02-implementation.md) |

`lattice pkg add <NAME>` infers the ecosystem only when the package is installed in exactly one of
npm and PyPI. If both are installed, pass `--ecosystem npm` or `--ecosystem pypi`. With `--ecosystem`,
Lattice reads only that ecosystem.

## Importing a package

In your `ontology.yaml`, a package import is a list entry:

```yaml
imports:
  - package: acme-hr-ontology
    ecosystem: pypi
    version: "^2.1.0"
```

`ecosystem` is `pypi` or `npm`. `version` is an exact `X.Y.Z` version or a caret range with one to
three numeric components, such as `^2`, `^2.1`, `^2.1.0`, or `^0.2.3`. Ordinary semver caret rules
apply, including `0.x` ranges. Prereleases, build metadata, wildcards, unions, comparisons, tags, Git
versions, and whitespace are refused. The older map form (`imports: { name: "^1.0" }`) is refused
with LAT-E009; write the list form explicitly.

A package may import only other packages, not local files, pinned Git files, or the legacy map form.
Import cycles are refused and named. A package name must use one ecosystem everywhere in the graph,
and resolves to exactly one installed version with all version constraints compatible; conflicting
constraints and wrong installed versions are errors naming both sides.

Imported classes and enums use their **plain names**; there is no package prefix or package-qualified
name such as `acme-hr-ontology:Employee`. Classes and enums are separate namespaces, as they are in a
single file. If two imported or local sources declare the same class name, or the same enum name, the
check reports the collision and names both sources.

```bash
npm install acme-hr-ontology          # or: pip install acme-hr-ontology
lattice pkg add acme-hr-ontology      # inserts the import and writes ontology.lock.json
lattice check                         # resolves installed packages and verifies the lock
```

## Commands

- `lattice pkg add <NAME> [--constraint <RANGE>] [--ecosystem pypi|npm]` discovers the installed
  package offline, validates the package and complete dependency graph, adds a list-form import to
  `ontology.yaml` without rewriting unrelated text or comments, and writes `ontology.lock.json` in
  format 3. Without `--constraint` it records the installed exact version; with `--constraint` it
  records the given exact or caret constraint. Adding a package that is already imported is refused.
  If validation or either write fails, neither file changes. The command never installs or upgrades a
  package.
- `lattice pkg check [PATH]` is read-only focused verification. With no path it uses the current
  project; `PATH` may be the project folder or the `ontology.yaml` file. It resolves the installed
  packages and checks constraints, graph validity, metadata, single versions, package versions, and
  digests against the committed `ontology.lock.json`, and detects changed installed ontologies or
  mappings. It exits 0 when everything matches, 1 for a package, graph, digest, or lock mismatch, and
  2 for usage or I/O failures. It writes nothing.
- `lattice pkg update <NAME> [PATH]` requires `NAME` to be a direct package import. It re-reads the
  installed package and requires its installed version to satisfy the authored constraint, then
  refreshes `NAME` and its transitive package entries (version and digest) in `ontology.lock.json`
  while preserving unrelated lock entries and the import text. It reports the old and new version and
  digest, notes when nothing changed, refuses a version outside the constraint, and never edits
  `ontology.yaml` or its version constraint. It does not diff the old package contents or claim a
  semantic diff.
- There is no `pkg remove`. Remove the import from `ontology.yaml` manually and run `lattice lock`
  to refresh or remove the lock.
- `lattice mcp` exposes no package commands. Its six tools remain read-only and resolve installed
  packages through the same shared read-only verification without writing, fetching, or running
  package managers ([20](20-mcp-server.md)).

Lattice may name the expected install command in an error about a missing package, but it never runs
it.

## Resolution and digests

1. A package name resolves to one installed version across the whole graph. Two versions of the same
   package, or constraints that do not overlap, are errors that name the importing files.
2. The installed version must satisfy every authored constraint for that package, and the installed
   metadata name and version must match the package ontology's top-level `name` and `version`.
3. Sources are read from the installed npm package under the project's `node_modules` or the
   installed Python distribution metadata. There are no source overrides, registry downloads, or
   package-manager calls.
4. A package digest is a BLAKE3 digest of its canonical authored ontology and canonical mappings
   (`from`, `to`, `match`, `evidence` in authored order), with a domain tag and length prefixes.
   Formatting, comments, key order, line endings, README files, examples, and other unreferenced
   package files do not change the digest.
5. `lattice pkg check` and `lattice check` recompute the digests and fail if an installed package has
   changed since it was locked. `lattice pkg update <NAME>` refreshes one direct package and its
   transitive dependencies.

## The lock file

There is one lock file, `ontology.lock.json`, beside `ontology.yaml`. Commit it with the project. It
records the whole import graph: local and pinned Git files in traversal order, and packages sorted by
name.

```json
{
  "format": 3,
  "imports": [
    { "path": "../shared/ontology.yaml", "blake3": "<64 hex digits>" }
  ],
  "packages": [
    {
      "name": "acme-hr-ontology",
      "ecosystem": "pypi",
      "version": "2.1.0",
      "digest": "blake3:<64 hex digits>"
    }
  ]
}
```

Format 2 is still used for a project with only local or pinned Git imports and no packages. Format 3
is written whenever packages are present, and `lattice lock` upgrades a format 2 lock to format 3
when package imports exist. A format 2 lock that would contain package entries, an unknown format
version, malformed JSON, a changed digest or version, a missing entry, or a stale entry is refused by
`lattice check` / `lattice pkg check`. When there are no imports at all, `lattice lock` removes the
unused lock file. Lock bytes are deterministic JSON with a final line break. The local and pinned Git
lock contract is in [19](19-phase02-implementation.md); the exact format 3 package entry fields are
`name`, `ecosystem`, `version`, and `digest`.

## Mappings

The optional `mappings.yaml` beside an ontology records correspondences between terms, including
terms named by imported plain names or IRIs:

```yaml
mappings:
  - from: Order
    to: Customer
    match: exact
    evidence: "The shop glossary defines both terms."
  - from: Product
    to: Item
    match: broad
    evidence: "Catalogue item is the wider term."
```

Each mapping has `from`, `to`, `match` (`exact`, `close`, `broad`, or `narrow`), and non-empty
`evidence`. Lattice checks that both sides exist, allows mapping endpoints by term name or IRI, and
preserves authored order when loading. A mapping never changes either ontology; it only describes how
they relate. Package mappings are part of that package's digest.

## The network

There is no central server and no registry. A project's network is the set of installed packages and
imports it can resolve, recorded by `ontology.lock.json` and checked locally. `lattice graph` is not
implemented; the lock file, `lattice show`, and the exports show the resolved design.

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

`lattice diff --fail-on breaking` returns an error code when a breaking change is present, so a
continuous-integration job can block the release. Version 1 has no aliases for renames. A later
version may add them, so that a rename need not be breaking.

## Updating

Install or upgrade the package with the normal ecosystem tool (`pip install -U`, `npm update`, or
your package manager of choice). Lattice never runs those tools. Then run `lattice pkg update <name>`
for a direct import to re-read the installed package and refresh its and its transitive lock entries;
if the installed version falls outside the authored constraint, the command refuses and changes
nothing. Use `lattice lock` to refresh the whole graph after editing imports or local/Git files.
