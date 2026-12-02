<div align="center">
  <img src="assets/brand/lattice-mark.svg" width="64" alt="Lattice lattice mark" />
  <h1>Lattice</h1>
  <p><strong>Ontology design in plain YAML.</strong></p>
  <p>
    <a href="https://github.com/0xPolybit/lattice/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/0xPolybit/lattice/actions/workflows/ci.yml/badge.svg?branch=main" /></a>
    <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/github/license/0xPolybit/lattice" /></a>
  </p>
</div>

Lattice is a Rust-first toolkit for designing, checking, editing, and exporting ontology schemas written in readable YAML. The Rust core powers the `lattice` command line and matching Rust, Python, and Node APIs.

## What it does

- Describe classes, attributes, relations, enums, inheritance, and supported constraints in `ontology.yaml`.
- Check schemas and get diagnostics with actionable hints.
- Initialize, inspect, format, edit, and compare schema projects.
- Export OWL/Turtle, SHACL, JSON Schema, Python dataclasses, TypeScript interfaces, and Markdown.

The current product scope is schema design and export. Record storage and queries, document or chat ingestion, AI-assisted drafting, and ontology package resolution are planned work. The repository also includes a separate informational landing page in `web/`.

## Quick start

Requirements: a current stable Rust toolchain. Windows source builds for the language bindings also need Microsoft C++ Build Tools.

Clone the repository and install the command:

```sh
git clone https://github.com/0xPolybit/lattice.git
cd lattice
cargo install --path crates/lattice-ontology --locked
```

Create and inspect a starter schema:

```sh
lattice init shop --template shop
cd shop
lattice check
lattice show Order
lattice export jsonschema > shop.schema.json
```

See the [shop tutorial](docs/16-shop-tutorial.md) for the full workflow, including edits, diffs, and use from Python and Node.

## Python and Node

The binding packages compile the Rust core from this checkout. Registry packages have not been published.

Install Python from the repository root:

```sh
python -m pip install ./bindings/python
```

Build Node from the repository root:

```sh
cd bindings/node
npm ci
npm run build
```

Then install the local Node package in a consumer project with `npm install /path/to/lattice/bindings/node`. The package includes the `lattice` command and the `lattice-ontology` library. Read the [Python binding guide](bindings/python/README.md) and [Node binding guide](bindings/node/README.md) for APIs and examples.

## Landing page

The informational site lives in `web/` and uses Vite, React, Tailwind CSS, locally bundled Geist fonts, and source components from [AffectUI](https://github.com/flohoeller/affectui). Run it from the repository root:

```sh
cd web
npm ci
npm run dev
```

Node.js 20.19 or newer is required. Use `npm run build` to make a production build and `npm run preview` to serve it locally. The site previews checked-in schema examples and generated outputs; it does not compile schemas in the browser. See [web/README.md](web/README.md) and the [brand guide](docs/branding.md).

## Development checks

The CI workflow runs the Rust checks, Python and Node binding builds and tests, clean local Node installation, version guard, and website build. Useful local checks include:

```sh
cargo fmt -p lattice-ontology -- --check
cargo clippy -p lattice-ontology --all-targets --locked -- -D warnings
cargo test -p lattice-ontology --locked
python scripts/check_versions.py
```

The full platform matrix and binding commands are defined in [CI](.github/workflows/ci.yml).

## Project status

The Phase 0 schema, command, and binding feature set is implemented. The remaining Phase 0 exit checks include confirmation of the remote CI matrix, registry publication and install verification, and a tutorial exercise with two first-time users. The CLI and language bindings can be built from source today. See the [roadmap status](docs/13-roadmap-and-decisions.md#current-phase-0-status) and [distribution guide](docs/10-install-and-distribution.md).

## Repository map

| Path | Contents |
| --- | --- |
| `crates/lattice-ontology/` | Rust core library and command line |
| `bindings/python/` | PyO3 Python package |
| `bindings/node/` | napi-rs Node package |
| `examples/shop/` | Worked ontology schema |
| `docs/` | Product blueprint, decisions, and tutorial |
| `web/` | Vite landing page |
| `assets/brand/` | Light and dark Lattice marks |

## License

Lattice is licensed under the [MIT License](LICENSE).
