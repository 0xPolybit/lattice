# 21 · Packages and team sharing

> **Status:** implemented 2026-12-16 · offline fixtures and automated team-sharing verification · CI passed on commit `f680466` ([run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557)) · decisions: ADR-003, ADR-008, ADR-018 · verification record: [23](23-phase03-verification.md)

This guide is for authors and small teams sharing ontologies as ordinary Python or npm packages. It
shows how package metadata, imports, the committed format 3 lock, `pkg add/check/update`, package
mappings, and CI fit together. The formal contract is in [06 · Packages and networks](06-packages-and-networks.md);
this page is the practical workflow with a checked-in example.

Lattice has no registry server and never installs, upgrades, or publishes packages. It reads
installed metadata and files offline. Developers still use their normal tools (`pip`, `npm`, and
their release tooling) to install and distribute packages. No install or publish command is run by
Lattice itself, and publishing Lattice or any example package remains an owner-gated release step.

## Worked fixture

The fictional fixtures live in [`examples/package-share/`](../examples/package-share/):

```text
examples/package-share/
├── python-package/                 acme-people-ontology 1.2.0 (pypi)
│   ├── pyproject.toml              [project] metadata and static lattice.ontology entry point
│   ├── README.md
│   └── acme_people/
│       ├── __init__.py             data-only package marker; Lattice never imports it
│       └── ontology/
│           ├── ontology.yaml       Party, Person, Organization, PartyKind
│           └── mappings.yaml       Person -> Party and Organization -> Party mappings
├── npm-package/                    acme-workforce-ontology 0.4.0 (npm)
│   ├── package.json                name, version, and lattice: "ontology/ontology.yaml"
│   ├── README.md
│   └── ontology/ontology.yaml      Employment; imports acme-people-ontology (pypi ^1.2.0)
└── consumer/                       acme-hr-consumer 0.1.0
    ├── ontology.yaml               imports both packages and adds Onboarding
    ├── ontology.lock.json          committed format 3 lock for both package entries
    ├── package.json
    ├── .gitignore                  ignores node_modules/ and .lattice/
    └── data/                       synthetic records for check-data, query, diff, and export
```

The npm package depends on the Python package, and the consumer imports both ecosystems. Lattice
resolves the package-to-package dependency offline from the flat installed environments. The npm
package's `package.json` has no cross-ecosystem dependency field; its dependency is the package
import in `ontology/ontology.yaml`. Lattice reads package dependencies from `ontology.yaml` and
does not interpret npm `dependencies`, Python `requires-dist`, or other package-manager dependency
metadata for ontology resolution.

## Authoring a package

A package contains an ontology file, an optional `mappings.yaml` beside it, and ordinary package
metadata. Other files such as README files and examples are allowed but are not part of the package
digest. The metadata name and exact version must match the top-level `name` and `version` of the
package's `ontology.yaml`.

### Python package

Use ordinary PEP 621 metadata and declare exactly one static `lattice.ontology` entry point whose
value is a relative file path, not a callable:

```toml
[project]
name = "acme-people-ontology"
version = "1.2.0"
description = "Shared people and organization terms for the fictional Acme HR team."
readme = "README.md"
requires-python = ">=3.9"

[project.entry-points."lattice.ontology"]
ontology = "acme_people/ontology/ontology.yaml"

[tool.setuptools]
packages = ["acme_people"]

[tool.setuptools.package-data]
acme_people = ["ontology/*.yaml"]
```

When installed, Lattice asks the selected Python environment's `importlib.metadata` for the
distribution metadata; it never imports or runs package code. The distribution's installed file
list (`RECORD`) must contain the declared ontology path and, when present, the adjacent
`mappings.yaml`. Set `LATTICE_PYTHON` to choose the interpreter; otherwise `python3` and `python`
are tried.

### npm package

An npm ontology package is a real directory under the consumer's `node_modules/<name>` with a
`package.json` that declares a string `name`, an exact `X.Y.Z` `version`, and a relative `lattice`
path:

```json
{
  "name": "acme-workforce-ontology",
  "version": "0.4.0",
  "description": "Shared employment terms for the fictional Acme HR team.",
  "license": "MIT",
  "lattice": "ontology/ontology.yaml"
}
```

The `lattice` path must stay inside the package and must not traverse `..`, use a drive prefix, or
pass through a symbolic link or junction. Lattice reads only the installed package metadata and
files.

### Package imports and dependencies

A package that depends on another package declares it in its own `ontology.yaml` using the package
list form:

```yaml
imports:
  - package: acme-people-ontology
    ecosystem: pypi
    version: "^1.2.0"
```

Packages may import only other packages, not local files, pinned Git files, or the legacy map form.
A package name must use one ecosystem everywhere in the graph and resolves to one installed
version. Import cycles are refused and named. The dependency is installed at the consumer's top
level with the normal ecosystem tools; Lattice does not create nested installations or fetch
dependencies.

### Optional mappings

An adjacent `mappings.yaml` records correspondences between terms by plain name or IRI. Every entry
needs `from`, `to`, `match` (`exact`, `close`, `broad`, or `narrow`), and non-empty `evidence`:

```yaml
mappings:
  - from: Person
    to: Party
    match: narrow
    evidence: "The Acme people glossary defines every person as a party."
```

Lattice checks that both endpoint terms exist, preserves authored order, and projects mappings into
LinkML. A mapping describes a relationship; it never changes either ontology. Package mappings are
part of that package's digest.

## Importing packages

In a consumer `ontology.yaml`, use the list form:

```yaml
name: acme-hr-consumer
version: 0.1.0
imports:
  - package: acme-people-ontology
    ecosystem: pypi
    version: "^1.2.0"
  - package: acme-workforce-ontology
    ecosystem: npm
    version: "^0.4.0"

classes:
  Onboarding:
    attributes:
      start_date: {type: date, required: true}
      status: {type: OnboardingStatus, required: true}
    relations:
      employment: {to: Employment, required: true}
      buddy: {to: Person}
```

Imported classes and enums use their **plain names**: `Person`, `Party`, `Employment`, and
`PartyKind` are referenced directly. There is no package prefix or package-qualified name such as
`acme-people-ontology:Person`. Classes and enums are separate namespaces as they are in a single
file. If two sources declare the same class name, or the same enum name, the check reports the
collision and names both sources.

### Version constraints

`version` is an exact `X.Y.Z` version or a caret range with one to three numeric components.
Ordinary semver caret rules apply, including `0.x` ranges:

| Constraint | Accepts | Refuses |
|---|---|---|
| `2.1.0` | `2.1.0` only | any other version |
| `^2` | `2.0.0` up to `<3.0.0` | `3.0.0` |
| `^2.1` | `2.1.0` up to `<3.0.0` | `2.0.9`, `3.0.0` |
| `^2.1.3` | `2.1.3` up to `<3.0.0` | `2.1.2`, `3.0.0` |
| `^0.2.3` | `0.2.3` up to `<0.3.0` | `0.3.0` |
| `^0.0.3` | `0.0.3` only | `0.0.4` |
| `^0.2` | `0.2.0` up to `<0.3.0` | `0.3.0` |
| `^0` | `0.0.0` up to `<1.0.0` | `1.0.0` |

Prereleases, build metadata, wildcards (`*`, `x`), unions (`||`), comparisons (`>=`, `~`), tags
such as `latest`, Git versions, and whitespace are refused. The older map form
(`imports: { name: "^1.0" }`) is refused with `LAT-E009`; write the list form explicitly.

## Installing locally

Install packages with the normal ecosystem tools. Lattice never runs these commands:

```sh
# From the fixture directory: install the shared Python package into your environment,
# or install a locally built wheel without an index.
python -m pip install ./examples/package-share/python-package
python -m pip install --no-index --no-deps dist/acme_people_ontology-1.2.0-py3-none-any.whl

# Install the npm package or a locally packed tarball into the consumer project.
npm install ./examples/package-share/npm-package
npm install --offline --ignore-scripts acme-workforce-ontology-0.4.0.tgz
```

Then select the Python environment if it is not the default `python3`/`python`:

```sh
LATTICE_PYTHON=/path/to/env/bin/python lattice pkg check
```

If a package is installed in both npm and PyPI, pass `--ecosystem npm` or `--ecosystem pypi` to
`pkg add`; otherwise Lattice infers the ecosystem only when it is installed in exactly one.

## Lock file and digests

Commit `ontology.lock.json` beside `ontology.yaml`. The fixture consumer's lock is format 3:

```json
{
  "format": 3,
  "imports": [],
  "packages": [
    {
      "name": "acme-people-ontology",
      "ecosystem": "pypi",
      "version": "1.2.0",
      "digest": "blake3:e43d6eee6089ee450f0157a7a92eb83d59155f25e3b420aec6c1e5a8ba6515a8"
    },
    {
      "name": "acme-workforce-ontology",
      "ecosystem": "npm",
      "version": "0.4.0",
      "digest": "blake3:b14dfc61a6c0d291fc11f0bdc5e130ebfa65f79a5fa8cfc6d2d6d10cc2711769"
    }
  ]
}
```

Format 2 is the local and pinned Git-only format. Format 3 is written whenever packages are
present and adds the name-sorted `packages` list with `name`, `ecosystem`, `version`, and `digest`;
`lattice lock` upgrades format 2 to format 3 when package imports exist. An unknown format, a
format 2 lock carrying packages, malformed JSON, a changed digest or version, a missing entry, or a
stale entry is refused. Lock bytes are deterministic JSON with a final line break. The lock records
the whole graph, so transitive package dependencies have their own entries even when only the direct
packages are named in `ontology.yaml`.

A package digest is BLAKE3 over the package's canonical authored ontology and canonical mappings
(`from`, `to`, `match`, `evidence` in authored order), with a domain tag and length prefixes.
Formatting, comments, key order, line endings, README files, examples, and other unreferenced
package files do not change the digest. Semantic ontology changes and mapping changes do change it.
If the installed package changes while its version stays the same, `pkg check` reports the changed
content and exits 1 until the lock is intentionally refreshed.

## Commands

### `lattice pkg add`

```sh
lattice pkg add acme-people-ontology
lattice pkg add acme-workforce-ontology --constraint "^0.4.0" --ecosystem npm
```

`pkg add <NAME> [--constraint <RANGE>] [--ecosystem pypi|npm]` discovers the installed package
offline, validates the package and complete dependency graph, inserts a list-form import into
`ontology.yaml` without rewriting unrelated text or comments, and writes `ontology.lock.json` in
format 3 atomically. Without `--constraint` it records the installed exact version; with
`--constraint` it records the given exact or caret constraint. Adding a package that is already
imported is refused. If validation or either write fails, neither file changes. The command never
installs or upgrades a package.

### `lattice pkg check`

```sh
lattice pkg check
lattice pkg check path/to/ontology.yaml
```

`pkg check [PATH]` is read-only focused verification. It resolves the installed packages and checks
constraints, graph validity, metadata, single versions, package versions, and digests against the
committed lock, including changed installed ontologies or mappings. It exits 0 when everything
matches (for example, `Package check passed: 2 package import(s) match ontology.lock.json ...`), 1
for a package, graph, digest, or lock mismatch, and 2 for usage or I/O failures. It writes nothing.
`lattice check` and other file-based commands also verify the same lock.

### `lattice pkg update`

After intentionally installing a newer package within the authored constraint:

```sh
lattice pkg update acme-workforce-ontology
```

`pkg update <NAME> [PATH]` requires `NAME` to be a direct package import. It re-reads the installed
package and requires its installed version to satisfy the authored constraint, then refreshes
`NAME` and its transitive package entries (version and digest) in `ontology.lock.json` while
preserving unrelated lock entries and the import text. It reports old and new version and digest,
notes when nothing changed, and refuses a version outside the constraint. It never edits
`ontology.yaml` or its version constraint and does not claim a semantic diff of the old package
contents.

### Removing or refreshing imports

There is no `pkg remove`. Remove the package import from `ontology.yaml` manually and run
`lattice lock` to refresh or remove the lock. When the ontology has no imports, `lattice lock`
removes the unused lock file. Use `lattice lock` after editing imports or local/Git files; use
`pkg update` when only an installed package's contents or version changed for an existing direct
import.

## Checking in CI

Commit `ontology.yaml`, `ontology.lock.json`, and the package metadata sources (or published
package references) with the project. A CI job installs the packages with the normal ecosystem
tools, points `LATTICE_PYTHON` at the isolated Python environment if needed, and runs `lattice pkg
check`. This works with local artifacts and needs no Lattice registry or server:

```yaml
- name: Install ontology packages offline from local artifacts
  run: |
    python -m pip install --no-index --no-deps dist/acme_people_ontology-1.2.0-py3-none-any.whl
    npm install --offline --ignore-scripts acme-workforce-ontology-0.4.0.tgz
- name: Verify committed package lock
  env:
    LATTICE_PYTHON: ${{ env.PYTHON_EXECUTABLE }}
  run: lattice pkg check
```

The command is read-only, so it cannot repair a changed installation; fail the job and refresh the
lock deliberately with `lattice pkg update` or `lattice lock`.

## Offline team-sharing verification

Run the standard-library runner from the repository root:

```sh
python scripts/test_packages.py
# Optional: point at a specific binary or host Python interpreter with pip.
python scripts/test_packages.py --binary /path/to/lattice --python /path/to/python
```

The runner needs Python 3.11 or newer with pip available on the host, npm, git, and a built
`lattice` binary (or Cargo to build the default target). It builds a pure-data wheel with the
Python standard library and an npm tarball with a deterministic tar shape, then installs both into
isolated temporary environments using local files only (`--no-index` for pip and `--offline
--ignore-scripts` for npm). It sets `LATTICE_PYTHON` to each isolated interpreter so package
discovery sees only the fixture environment. It performs no global installs and removes its
temporary directories when it exits; any failed assertion returns nonzero.

The runner verifies:

1. The consumer fixture resolves both ecosystems and the npm package's dependency on the Python
   package offline with the committed format 3 lock. It also exercises `check`, `check-data`,
   `show` (plain imported names), `export markdown`, `diff`, `query`, a lock refresh matching the
   committed bytes, and an unchanged `pkg update`.
2. Three separate local Git clones of the consumer fixture at a local commit (`team-a`, `team-b`,
   and `team-c`) each receive the shared local package snapshot in their own isolated Python
   environment and `node_modules`. `pkg check` passes in all three.
3. Only `team-a`'s installed Python package ontology is changed while its version stays the same;
   `team-a`'s `pkg check` exits 1 with the changed-content diagnostic, while `team-b` and `team-c`
   still pass. After restoring, the same mutation check is repeated for the installed
   `mappings.yaml`. Failed checks leave the lock unchanged.
4. A fresh clean clone (`ci-clean`) matching the fixture checkout installs the local snapshots
   offline and passes `pkg check` both before and after the other clone is mutated.

This three-clone test is an **automated local simulation** of three team members sharing a package
through Git. It is **not a human team study**, does not run GitHub Actions or any remote service,
and is **not registry publication**. `scripts/test_local.py --ci-core` invokes the same runner as
part of the core CI job. The current CI gate runs on Windows only (`windows-latest`); Linux and macOS
CI checks are deferred to be added later. The Phase 03 change passed that core job historically on
Linux, macOS, and Windows in [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557)
on commit `f680466`; future changes are verified when their own workflow run completes. The runner
itself requires no external network and no registry access.

## Limits

- **Flat environment:** one installed version per package name across the whole graph. Lattice
  looks under the consumer's `node_modules/<name>` and the selected Python environment's installed
  metadata; it does not search parent folders or resolve nested versions. Conflicting constraints,
  two required versions, or two installed versions of one package are errors.
- **No source overrides:** imports come from the declared package metadata, local paths, or pinned
  Git files; there is no `lattice.toml` source override mechanism and no separate lock file.
- **No registry server:** Lattice does not host, search, fetch, install, upgrade, or publish
  packages. Registry installs and publishing are external release actions.
- **No package-qualified names:** imported classes and enums use plain names with collision
  checks; there is no `package:Name` syntax or prefixing.
- **No package-manager calls or package code:** Lattice never runs `pip`, `npm`, `cargo`, a
  package manager, or installed package code. Its Python discovery uses `importlib.metadata` only,
  and npm metadata is read from JSON and files.
- **Packages import only packages:** local files, pinned Git files, and the legacy import map form
  are refused inside packages. Cargo crates are not resolved as ontology packages in this version;
  use a path or pinned Git source instead.
- **No `pkg remove` or semantic update diff:** remove an import manually and run `lattice lock`.
  `pkg update` refreshes lock entries and reports versions and digests; it does not compute a
  semantic diff of prior installed package contents.
- **Read-only MCP:** `lattice mcp` exposes no package commands and resolves installed packages
  through the same read-only verification without writing, fetching, or running package managers.
