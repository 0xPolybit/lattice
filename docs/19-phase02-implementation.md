# 19 · Phase 02 implementation notes

This page records the Phase 02 implementation from [18](18-development-plan.md). All Phase 02 exit
checks are implemented and verified; Phase 03 adds offline package imports and package commands on
the same `ontology.lock.json` file ([06](06-packages-and-networks.md), [07](07-commands-and-api.md)).

## Imports

An importing project uses a local path or a pinned Git file:

```yaml
imports:
  - path: ../shared/ontology.yaml
  - git: https://example.org/team/shared.git
    rev: 0123456789abcdef0123456789abcdef01234567
    path: ontologies/customer.yaml
```

Local paths are relative to the file that names them. They must be relative. An imported ontology may
import other ontologies, so `lattice` resolves the whole graph from the root's imports. The authored
files are never rewritten. A cycle is refused with a diagnostic that names the cycle, such as
`../a/ontology.yaml -> ../b/ontology.yaml -> ../a/ontology.yaml`.

A Git import names the repository URL, a full lowercase 40-character commit SHA, and a file path
inside the repository. A branch, a tag, a short SHA, or an uppercase SHA is refused before any
repository is read. The URL must use `https`, `http`, `ssh`, `git`, or `file`, and it must not carry
an embedded user name or password, because the URL is written to the lock and printed in diagnostics;
an SSH login name such as `git@` is accepted. Transport helpers such as `ext::` are refused. Git is
called with argument arrays, never with a shell string, and `--` precedes user-supplied URLs and paths.

`lattice lock` clones the repository into `<project>/.lattice/git/<hash of the URL>` on first use,
fetches it thereafter, and checks out the exact commit. Every other command reads the cached
repository and never clones or fetches: when the cache or the pinned revision is missing, it refuses
and asks for `lattice lock`. The cache and its folders must be real folders inside the project; a link,
or a folder that resolves outside the project, is refused. Lattice reads the named file from the
commit's blob rather than from the working tree, so the hash covers the exact committed bytes. The
path is relative to the repository root, with no root, prefix, `..`, or `.` component, and it must
name a regular file: a symbolic link or a submodule is refused. A Git-pinned ontology cannot itself
import another ontology yet.

Imported classes and enums are available to file-based project operations such as `check`, `show`,
`export`, `diff`, `fmt`, `review`, and `Project::open`, once `lattice lock` has cached a Git import.
File-based `add` can refer to imported classes and enums while editing local definitions, and it
refuses to add a member to an imported class or to reuse an imported class's name, because those terms
belong to the imported file. Two classes with the
same name, or two enums with the same name, across local and imported sources are an error; class and
enum names remain separate as they do in a single schema. Text-only APIs have no source path to resolve
imports, and `Project::add_text` reports that it needs a file-based project.

## The lock file

The project lock file is `ontology.lock.json`; commit it with the project. `lattice lock` writes the
lock explicitly and records every file in the import graph, not only the root's imports. Its format is
versioned. Format 2 (local and pinned Git imports only) records each file's location and a BLAKE3 hash
of the exact imported bytes: the bytes read from disk for a local file, and the blob at the pinned
commit for a Git file. Format 3 is used whenever installed package imports are present and adds the
`packages` list described in [06](06-packages-and-networks.md); the `imports` list is the same.

```json
{
  "format": 2,
  "imports": [
    { "path": "../shared/ontology.yaml", "blake3": "<64 hex digits>" },
    {
      "git": "https://example.org/team/shared.git",
      "rev": "0123456789abcdef0123456789abcdef01234567",
      "path": "ontologies/customer.yaml",
      "blake3": "<64 hex digits>"
    }
  ]
}
```

Format 3 uses the same `imports` entries and adds a name-sorted `packages` list with `name`,
`ecosystem`, `version`, and `digest` entries. Package entries are verified by `lattice check` and
`lattice pkg check`; `lattice pkg add` and `lattice pkg update` refresh them offline without
installing or running packages. The package contract is in [06](06-packages-and-networks.md).

A local entry's `path` is relative to the root ontology's folder, so a depth-two import such as
`../base/ontology.yaml` is recorded once even when it is reached through another import, and its
`blake3` is the hash of the exact bytes read. Entries are written in traversal order, so the same
graph writes the same bytes; no entry holds an absolute machine path. A lock that would need one, such
as a local import that resolves to another volume, is refused. `lattice check` requires the lock to
match every file in the graph and refuses a changed, missing, added, or stale entry anywhere in it. The
diagnostic names the file that changed. A lock that lists imports which the ontology no longer declares
is stale too, and `lattice lock` removes it when no imports remain. A user updates it by running
`lattice lock` after intentionally changing an import or its contents.

Diagnostics carry the file they point into: a mapping finding names `mappings.yaml` and its line, and a
transitive import finding names the importing file rather than the root.

## Identity, mappings, and LinkML

Terms may carry an optional IRI and a free-text deprecation note. Classes, attributes, relations, enums,
and enum values accept these fields. Enum values may remain plain scalars or use a mapping when metadata
is needed:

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

The optional `mappings.yaml` sits beside `ontology.yaml`. Each entry has `from`, `to`, `match` (`exact`,
`close`, `broad`, or `narrow`), and non-empty `evidence` fields. Endpoints may identify schema terms by
name or IRI. Lattice checks references and evidence, preserves authored order when loading, and projects
the mappings into LinkML. `fmt` does not rewrite this sidecar file.

The `linkml` export is one-way. It flattens resolved terms, writes available class/slot/enum IRIs and
mapping predicates, and emits representable constraints. It does not preserve Lattice's full semantics:
deprecation notes become booleans, mapping evidence stays in `mappings.yaml`, and constraints without a
LinkML field are omitted. The export declares the `linkml` prefix and imports `linkml:types`. On
2026-12-14, LinkML 1.12.1's `linkml-lint` loaded the shop export with no errors; its remaining
recommendation warnings are not conformance failures. The ignored Rust test
`the_shop_export_passes_the_linkml_linter` reruns this check when `LATTICE_LINKML_LINT` names the linter.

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

## Cross-language parity

`examples/shared-imports/` holds one shared ontology and two projects that import it with committed
locks. The Rust, Python, and Node tests open both projects and compare their `show` and LinkML output
with the same golden files in `examples/shared-imports/expected/`.

## Remaining

None of the Phase 02 exit criteria remain. Package imports and the package commands now use the same
single lock file described above; the external-reasoner workflow and JSON-LD/PROV-O design note remain
documentation work outside these exit checks.
