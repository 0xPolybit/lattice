# 19 · Phase 02 implementation notes

This page records the Phase 02 implementation order from [18](18-development-plan.md), including the contract for the first local-import slice.

## First slice · Local imports

**First-slice status:** direct local imports, the explicit `lock` command, file-based resolution and lock validation, and focused regression and integration tests are implemented. The later steps below remain planned.

The current schema accepts a package-name/version-range mapping under `imports`, but package resolution is not implemented. Phase 02 replaces that unsupported form with a list of local ontology paths. Existing mapping-form imports remain invalid and get a migration diagnostic; Lattice will not guess whether an old value means a path or a package version.

An importing project uses:

```yaml
imports:
  - path: ../shared/ontology.yaml
```

Paths are relative to the file that names them. They must be relative paths. This first slice supports direct local imports only; Git sources and imports inside an imported ontology follow in later steps.

The project lock file is `ontology.lock.json`; commit it with the project. `lattice lock` writes the lock explicitly. Its format is versioned and each entry records the authored path and a BLAKE3 hash of the exact imported file bytes:

```json
{
  "format": 1,
  "imports": [
    { "path": "../shared/ontology.yaml", "blake3": "<64 hex digits>" }
  ]
}
```

`lattice check` requires the lock to match every direct import and rejects missing, added, or changed imports. A lock that lists imports which the ontology no longer declares is stale too, and `lattice lock` removes it when no imports remain. A user updates it by running `lattice lock` after intentionally changing an import or its contents.

Imported classes and enums are available to file-based project operations such as `check`, `show`, `export`, `diff`, `fmt`, `review`, and `Project::open`. File-based `add` can refer to imported classes and enums while editing local definitions, and it refuses to add a member to an imported class or to reuse an imported class's name, because those terms belong to the imported file. Importing never rewrites the source files. Two classes with the same name, or two enums with the same name, across local and imported sources are an error; class and enum names remain separate as they do in a single schema. An imported ontology must pass its own checks and cannot itself import another ontology in this first slice. Text-only APIs have no source path to resolve local imports, and `Project::add_text` reports that it needs a file-based project.

## Identity, mappings, and LinkML slice

**Status:** the identity and projection slice is implemented and has focused Rust tests plus Python and Node query-shape coverage. This does not finish Phase 02; the remaining exit checks are listed in [18](18-development-plan.md).

Terms may carry an optional IRI and a free-text deprecation note. Classes, attributes, relations, enums, and enum values accept these fields. Enum values may remain plain scalars or use a mapping when metadata is needed:

```yaml
classes:
  Person:
    iri: https://example.org/people/Person
    deprecated: Use Human instead.
    description: A person.
```

```yaml
enums:
  Status:
    values:
      - name: old
        iri: https://example.org/status/old
        deprecated: Use current instead.
      - current
```

The optional `mappings.yaml` sits beside `ontology.yaml`. Each entry has `from`, `to`, `match` (`exact`, `close`, `broad`, or `narrow`), and non-empty `evidence` fields. Endpoints may identify schema terms by name or IRI. Lattice checks references and evidence, preserves authored order when loading, and projects the mappings into LinkML. `fmt` does not rewrite this sidecar file.

The `linkml` export is one-way. It flattens resolved terms, writes available class/slot/enum IRIs and mapping predicates, and emits representable constraints. It does not preserve Lattice's full semantics: deprecation notes become booleans, mapping evidence stays in `mappings.yaml`, and constraints without a LinkML field are omitted. The LinkML CLI and Python module were unavailable in the 2026-12-14 verification environment, so interoperability is not yet verified.

## Verification matrix

The table-driven test in `crates/lattice-ontology/tests/phase02_matrix.rs` runs twenty import and
identity change cases through `diff --fail-on breaking`. Each row is the expected category of the
change and the command's outcome. A stale lock stops the comparison before any category is produced.

| # | Change | Expected category | `diff --fail-on breaking` |
| --- | --- | --- | --- |
| 1 | class created | additive | exit 0 |
| 2 | enum created | additive | exit 0 |
| 3 | attribute created | additive | exit 0 |
| 4 | class renamed with a stable IRI | cosmetic | exit 0 |
| 5 | attribute renamed with a stable IRI | cosmetic | exit 0 |
| 6 | enum value renamed with a stable IRI | cosmetic | exit 0 |
| 7 | rename that loses the IRI | breaking (removed, then added) | exit 1 |
| 8 | IRI changed | breaking | exit 1 |
| 9 | IRI added | additive | exit 0 |
| 10 | deprecation note added | cosmetic | exit 0 |
| 11 | deprecation note changed | cosmetic | exit 0 |
| 12 | deprecation note removed | cosmetic | exit 0 |
| 13 | mapping added | additive | exit 0 |
| 14 | mapping removed | breaking | exit 1 |
| 15 | mapping evidence changed | cosmetic | exit 0 |
| 16 | mapping match changed | breaking | exit 1 |
| 17 | import added | additive | exit 0 |
| 18 | import removed | breaking | exit 1 |
| 19 | import changed | breaking (removed, then added) | exit 1 |
| 20 | stale lock | no category; the lock error stops the comparison | exit 1 |

The matrix did not expose a diff rule that needed a change.

## Implementation order

1. Parse and format the local path-list form while keeping the existing unsupported package form clearly rejected.
2. Add the lock-file writer and shared file-based loader. Prove a root ontology can use an imported class, and that changing an imported file makes `check` refuse the stale lock.
3. Remaining: add recursive local and pinned Git imports with cycle detection. Keep source ontologies separate from the resolved view.
4. Implemented for local projects: `diff` matches terms by IRI and classifies IRI removal as breaking; consumers, query APIs, formatters, and existing exports carry identity metadata.
5. Implemented: add LinkML output and focused metadata tests. Remaining: validate it with LinkML's own tools, add cross-language shared-import parity fixtures, complete the 20-case verification matrix, and finish the Phase 02 guide in [18](18-development-plan.md).

The first slice does not add package commands, a network resolver, or an embedded reasoner. The remaining design choices are handled when their implementation step begins, rather than adding compatibility paths before a supported source format needs them.
