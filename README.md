<div align="center">
  <img src="assets/brand/lattice-mark-github-dark.svg" width="64" alt="White Lattice mark on GitHub dark background" />
  <h1>Lattice</h1>
  <p><strong>Ontology design in plain YAML.</strong></p>
  <p>
    <a href="https://github.com/0xPolybit/lattice/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/0xPolybit/lattice/actions/workflows/ci.yml/badge.svg?branch=main" /></a>
    <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/github/license/0xPolybit/lattice" /></a>
  </p>
</div>

![Lattice checking a shop ontology and showing the Order class](assets/brand/demo.gif)

Lattice helps you describe the important things in a subject and how they
connect, using a readable YAML file. That structured description is a lightweight
ontology. For example, a shop might have Customers, Products, and Orders; an
Order has a status and points to the Customer who placed it. Lattice checks the
design and exports it for other tools. The Rust core powers the `lattice`
command line and Rust, Python, and Node APIs.

Lattice is schema-first: it authors domain models and validates records under
closed-world application rules. It does not contain a full OWL reasoner or an
enterprise action runtime; standards tools can consume its exports instead.

## What it does

- Describe classes, attributes, relations, enums, inheritance, and supported constraints in `ontology.yaml`.
- Check schemas and get diagnostics with actionable hints.
- Import shared ontologies by relative path, pinned Git revision, or installed npm/PyPI package, with a committed lock file.
- Initialize, inspect, format, edit, and compare schema projects.
- Export OWL/Turtle, SHACL, JSON Schema, Python dataclasses, TypeScript interfaces, Markdown, and LinkML.
- Ingest local text, ChatGPT and Slack exports, Git revisions, PDF text, or an explicit unsandboxed source plugin (`lattice ingest --plugin <path>` with confirmation); generate grounded drafts with heuristics, Ollama, or an OpenAI-compatible model.
- Run a read-only MCP server over stdio for local agent access with `lattice mcp`.

The current product scope includes schema design and export, JSONL record operations, local text-document ingestion, ChatGPT and Slack exports, Git revisions, PDF text, explicit opt-in source plugins (protocol v1, unsandboxed, per-run confirmation; reference package in `plugins/local-wiki/`), heuristic and model-assisted drafts, review of evidence-backed proposals, and a read-only MCP server with six tools. Remote model endpoints require consent on every run. Recursive local ontology imports, pinned Git imports, and installed npm and PyPI ontology packages are supported with one `ontology.lock.json`; Lattice never installs or publishes packages itself. The repository also includes a separate informational landing page in `web/`.

## Quick start

Requirements: a current stable Rust toolchain. Windows source builds for the language bindings also need Microsoft C++ Build Tools.

Install the CLI directly from Git:

```sh
cargo install --git https://github.com/0xPolybit/lattice.git --locked
```

To build from a local checkout instead:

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

The checked-in [clinic example](examples/clinic/) shows a fictional appointment schedule with patients, providers, and five tested questions. It contains no real patient or medical data.

## Try a small example

Classes are kinds of things, such as `Customer`. Attributes are facts about
them, such as a customer's `email`. Relations connect one thing to another,
such as an `Order` belonging to a `Customer`.

In the `shop` folder created above, add a customer and an order, connect them,
then check and find the order:

```sh
lattice add record Customer cust-001 --attrs '{"name":"Ada Lovelace","email":"ada@example.org"}'
lattice add record Order ord-100 --attrs '{"placed_at":"2026-01-15T10:00:00Z","status":"pending"}'
lattice link Order ord-100 customer cust-001
lattice check-data
lattice query Order --where status=pending --follow customer
```

The words `class`, `attribute`, and `relation` are explained with examples in
the [schema guide](docs/04-schema-language.md). The [data guide](docs/05-data-and-storage.md)
explains importing and querying larger files.

## Read-only MCP server

From inside a project folder, `lattice mcp` serves six read-only MCP tools
(`list_schema`, `show_schema`, `check_schema`, `query_records`, `export_schema`,
and `draft_proposals`) over standard input and output. It writes nothing,
exposes no review or write tool, starts no network or model call, and accepts
no project path, consent, or provider arguments. See the
[MCP server guide](docs/20-mcp-server.md) for the tool table, stdio host
configuration, protocol version, and limits.

## Sharing ontology packages

Ontologies can travel in ordinary installed npm or PyPI packages and be pinned in a format 3 `ontology.lock.json`. `lattice pkg add`, `lattice pkg check`, and `lattice pkg update` discover installed packages offline without running package managers or installed package code. The [package and team-sharing guide](docs/21-packages.md) covers authoring metadata, exact and caret constraints, plain imported names, mappings, the committed lock, CI checks, and the offline verification runner; checked-in fictional fixtures live in [`examples/package-share/`](examples/package-share/).

## Optional source plugins

`lattice ingest <input> --plugin <path>` runs one explicit source plugin executable speaking versioned JSON Lines protocol 1 after showing its path, `--describe` name/description, and an unsandboxed warning; scripts pass per-run `--consent-plugin`. Plugins are not sandboxed, Lattice never searches `PATH`, installs them, saves consent, or runs them through MCP. The single separate reference package [`plugins/local-wiki/`](plugins/local-wiki/README.md) reads a local Markdown wiki folder offline using only the Python standard library. See the [sources and plugins guide](docs/09-sources-and-plugins.md) and ADR-022 in [docs/14-decisions.md](docs/14-decisions.md).

## Optional SPARQL query (feature-gated)

SPARQL is off by default. Build the local source binary with the `sparql` Cargo feature and run one read-only `SELECT` or `ASK` query over the current project's OWL/Turtle export projection:

```sh
cargo build --locked -p lattice-ontology --bin lattice --features sparql
lattice sparql --query query.rq
```

Use `--query -` to read the query from standard input. The command writes only SPARQL 1.1 Query Results JSON to standard output on success. It queries only the asserted schema triples from `lattice export owl` (not JSONL records), adds no OWL/RDFS reasoner or inferred triples, and has no network/federation, update, endpoint, graph-store protocol, MCP tool, binding, or `lattice.toml` setting. Update/`LOAD`, `CONSTRUCT`, `DESCRIBE`, `SERVICE`, `FROM`/`FROM NAMED`, `GRAPH`, and custom extension functions are refused before execution. Default limits are 64 KiB query text, a 5-second deadline, 1,000 rows, and 1 MiB of JSON output, with clear non-zero errors and no partial output. Feature-off builds omit the command and have no Oxigraph dependency. See the [commands guide](docs/07-commands-and-api.md), ADR-023 in [docs/14-decisions.md](docs/14-decisions.md), and the [verification record](docs/27-phase04-sparql-verification.md).

## Optional external reasoner

Lattice does not embed an OWL reasoner, run one as a subprocess, or require one for tests or CI. To use an external tool such as Protégé or Open Ontologies, run `lattice check` and `lattice export owl > ontology.ttl`, then load the file into that tool and run its consistency or entailment checks yourself. The [external-reasoner guide](docs/22-external-reasoner.md) lists what the OWL projection omits and why Lattice makes no guarantee that external results match its own checks.

## Python and Node

The binding packages compile the Rust core from this checkout. Registry packages have not been published.

See the [Windows release rehearsal](docs/10-install-and-distribution.md#release-pipeline) for local package verification and the [changelog](CHANGELOG.md) for changes since development began.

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

For a quick local check, use the standard-library runner. It runs the Rust test suite, checks the shop CLI against all six checked-in export goldens, and checks each example's competency questions against expected query results; it does not build the Python or Node bindings:

```sh
python scripts/test_local.py
```

This needs Python 3.10 or newer and a stable Rust toolchain. The first run downloads and builds Rust dependencies.

The full core CI mode is `python scripts/test_local.py --ci-core`; it also runs the example competency questions, ignored Python/TypeScript interoperability tests, package version guard, Clippy, formatting check, clean Cargo install, and the offline package-sharing fixtures through `scripts/test_packages.py`. It needs the Python, Node, TypeScript, npm, and git tools set up as in the [CI workflow](.github/workflows/ci.yml). The package-sharing runner can also run standalone with `python scripts/test_packages.py`; it builds local package snapshots and installs them only into temporary isolated environments. CI then separately builds and tests the Python and Node bindings and builds the website.

## Project status

Phase 01 is in progress. The rebuildable query index meets the warm selective-query target at a `0.446 s` median over one million operations; its first build takes `6.723 s`. Ten shop and clinic competency questions pass locally. A three-domain offline drafting proxy run is published; it matched construct names but exposed missing attribute constraints and relation cardinalities. The owner accepted AI judgments as proxies for the earlier usability checks; none of these reports claim measured human times. See the [benchmark](docs/phase1-benchmark.md), [drafting evaluation](docs/phase2-evaluation.md), [AI proxy walkthroughs](docs/phase1-ai-proxy-evaluation.md), and [development plan](docs/18-development-plan.md).

Phase 03 implementation and verification are complete: local checks passed and remote CI passed on [PR #4](https://github.com/0xPolybit/lattice/pull/4), commit `f680466`, in [GitHub Actions run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557) for Linux, macOS, and Windows; see the [Phase 03 verification record](docs/23-phase03-verification.md). The current CI workflow gate runs on Windows only (`windows-latest`); Linux and macOS CI checks are deferred to be added later. The read-only MCP server, offline package commands, and package-sharing fixtures are implemented. The three-clone package-sharing check is an automated local simulation, not a human team study or registry publication. The optional external-reasoner workflow is documented only; no reasoner is embedded, invoked, or claimed to have run, and declarative metrics and actions remain untriggered because no user workflow trigger exists. Package publication and registry install checks still require a release decision. A separate model-provider comparison and real human usability study remain optional future evidence; Phase 01 uses the clearly labeled AI proxies the owner selected. The CLI and language bindings can be built from source today. See the [development plan](docs/18-development-plan.md), [roadmap](docs/13-roadmap-and-decisions.md), [MCP server guide](docs/20-mcp-server.md), [package guide](docs/21-packages.md), [external-reasoner guide](docs/22-external-reasoner.md), [Phase 03 verification record](docs/23-phase03-verification.md), and [distribution guide](docs/10-install-and-distribution.md).

## Repository map

| Path | Contents |
| --- | --- |
| `crates/lattice-ontology/` | Rust core library and command line |
| `bindings/python/` | PyO3 Python package |
| `bindings/node/` | napi-rs Node package |
| `examples/shop/` | Worked ontology schema, sample records, and checked competency questions |
| `examples/clinic/` | Fictional appointment schedule with sample records and checked competency questions |
| `examples/package-share/` | Fictional npm and PyPI ontology packages and a consumer with a committed format 3 lock |
| `docs/` | Product blueprint, decisions, and tutorial |
| `web/` | Vite landing page |
| `assets/brand/` | Light and dark Lattice marks |

## License

Lattice is licensed under the [MIT License](LICENSE).
