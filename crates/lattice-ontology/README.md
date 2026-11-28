# lattice-ontology

The Lattice core. It reads `ontology.yaml`, checks it against [docs/04](../../docs/04-schema-language.md), and prints the findings. It is part of Phase 0, after the parser spike ([ADR-011](../../docs/14-decisions.md)).

**Built so far:** the schema reader (with the reader policy from ADR-011), the schema shape checks, the semantic checks, the `lattice check` command, and the `lattice init` command with two starter templates, `blank` and `shop`.

**Not built yet:** `show`, `fmt`, `add`, `diff`, `export`, `check-data`, the Python and Node bindings, and package imports. Imports and references to packages are reported as LAT-E009 until package support exists.

## Run it

```bash
cargo run -p lattice-ontology -- check examples/shop
```

The command reads `ontology.yaml` in the folder, or the file you name. It prints each finding with its code, its position, the line, and a hint, then a count line. Exit codes: `0` means no errors, `1` means the check found errors, and `2` means the command was used wrongly or a file cannot be read.

`lattice init NAME` creates a folder named `NAME` in the current folder. The folder holds `ontology.yaml`, `lattice.toml`, a `.gitignore` that ignores `.lattice/`, and an empty `data/` folder. `--template` picks the starter: `blank` (the default) or `shop`. The name must use lowercase letters, digits, and hyphens. The command never writes into a folder that already has files in it.

## Test it

```bash
cargo test -p lattice-ontology
```

The tests cover every rule in docs/04, the reader policy (nesting of 64 levels in each form, anchors and alias bombs, duplicate keys, NUL bytes, invalid UTF-8, the 1 MiB limit, and positions counted in characters), the exit codes, a golden file for a known report (`tests/golden/shop-typo.txt`), and the starters that `lattice init` writes.

## Where things are

- `src/yaml.rs`: the reader. It builds the tree from saphyr's event parser and enforces the policy.
- `src/schema.rs`: builds the schema model and checks the shape of each value.
- `src/check.rs`: the rules that need the whole schema, such as class references and inheritance cycles.
- `src/report.rs` and `src/main.rs`: the findings, their layout, and the command line.
- `src/names.rs`: naming rules and the suggestions for close matches.
- `src/init.rs` and `templates/`: the starters that `lattice init` writes.

## Limits in this version

- A file is at most 1 MiB.
- Nesting is at most 64 levels, and anchors, aliases, and a second document are rejected.
- Patterns use Rust's regular-expression syntax. The exports may need a simpler form, which the exporters will check.
- The crate is not published yet (`publish = false`). The first release reserves the name ([ADR-014](../../docs/14-decisions.md)).
