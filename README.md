# Lattice

Lattice is a Rust tool for designing, checking, and exporting ontologies from readable YAML. Its Phase 0 command line and Python and Node bindings share the same Rust core.

**Current scope:** schema design and export. Record storage, document ingestion, AI drafting, ontology package resolution, and the landing site are later roadmap phases. The packages are not published yet.

## Try it from a clone

Install the command line:

```sh
cargo install --path crates/lattice-ontology --locked
```

Then check the example and try the commands:

```sh
cd examples/shop
lattice check
lattice show Order
lattice export jsonschema > shop.schema.json
```

Create a starter project with `lattice init my-domain`; use `--template shop` for the worked example. The [shop tutorial](docs/16-shop-tutorial.md) walks through checking, editing, comparing, and exporting a design, then using it from Python and Node.

## Python and Node

Both bindings compile the Rust core from this checkout:

```sh
python -m pip install ./bindings/python
```

```sh
cd bindings/node
npm ci
npm run build
```

After building Node, install `bindings/node` into a consumer project with `npm install /path/to/lattice/bindings/node`. The local package is linked to the checkout, so the compiled native module is available there.

## Phase 0

Phase 0 includes the YAML reader and checker, `init`, `check`, `show`, `fmt`, `add`, `diff`, and `export`, plus the Rust, Python, and Node APIs. Exports are OWL/Turtle, SHACL, JSON Schema, Python, TypeScript, and Markdown. See the [blueprint](docs/README.md) and [current Phase 0 status](docs/13-roadmap-and-decisions.md#current-phase-0-status).

The [CI workflow](.github/workflows/ci.yml) builds and installs from the repository across Linux, macOS, and Windows. It does not publish packages or verify registry installs.
