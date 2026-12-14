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

`lattice check` requires the lock to match every direct import and rejects missing, added, or changed imports. A user updates it by running `lattice lock` after intentionally changing an import or its contents.

Imported classes and enums are available to file-based project operations such as `check`, `show`, `export`, `diff`, `fmt`, `review`, and `Project::open`. File-based `add` can refer to imported classes and enums while editing local definitions, and it refuses to add a member to an imported class or to reuse an imported class's name, because those terms belong to the imported file. Importing never rewrites the source files. Two classes with the same name, or two enums with the same name, across local and imported sources are an error; class and enum names remain separate as they do in a single schema. An imported ontology must pass its own checks and cannot itself import another ontology in this first slice. Text-only APIs have no source path to resolve local imports, and `Project::add_text` reports that it needs a file-based project.

## Implementation order

1. Parse and format the local path-list form while keeping the existing unsupported package form clearly rejected.
2. Add the lock-file writer and shared file-based loader. Prove a root ontology can use an imported class, and that changing an imported file makes `check` refuse the stale lock.
3. Add recursive local and pinned Git imports, cycle detection, stable term IRIs, deprecation replacements, and evidence-backed mappings. Keep source ontologies separate from the resolved view.
4. Update `diff` to match terms by IRI and classify IRI removal as breaking; update consumers, formatters, and existing exports to use the resolved view without flattening authored files.
5. Add LinkML export and cross-language parity fixtures, then complete the Phase 02 guide and verification matrix in [18](18-development-plan.md).

The first slice does not add package commands, a network resolver, or an embedded reasoner. The remaining design choices are handled when their implementation step begins, rather than adding compatibility paths before a supported source format needs them.
