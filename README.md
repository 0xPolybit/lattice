<div align="center">
  <img src="assets/brand/lattice-mark-github-dark.svg" width="64" alt="Lattice mark" />
  <h1>Lattice</h1>
  <p><strong>Tests for what your data means.</strong></p>
  <p>Lattice is an open-source ontology toolkit. An ontology is a written definition of the things your business deals with,<br />such as customers, orders, and products, and how they relate.</p>
  <p>Write yours in YAML, check every record against it, and catch wrong answers before they ship.</p>
  <p>
    <a href="https://github.com/0xPolybit/lattice/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/0xPolybit/lattice/actions/workflows/ci.yml/badge.svg?branch=main" /></a>
    <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/github/license/0xPolybit/lattice" /></a>
  </p>
  <p><a href="https://0xpolybit.github.io/lattice/#demo">Live demo</a> · <a href="docs/quickstart.md">Quickstart</a> · <a href="docs/README.md">Documentation</a> · <a href="CHANGELOG.md">Changelog</a></p>
</div>

## Valid data can still give the wrong answer

Order `ord-101` in a shop has already shipped. An update marks it as `pending`. That is an allowed status, so every record still passes validation. But the answer to "Which orders are still waiting for payment?" is now wrong.

Lattice keeps that question with its expected answer, next to a written definition of what an order, a customer, and a status mean. When a change makes the answer wrong, `lattice test` fails, and the [impact report](docs/ci.md#impact-report) on the pull request shows which questions changed. [Run the shop checks yourself](docs/quickstart.md).

## Explore a shop project

Run `lattice explore examples/shop` from the repository root to open the shop graph. Select `ord-100` to see who placed the order and what it contains. Open **Questions** to see the expected answer for orders waiting for payment.

You can edit records and their definitions from the browser, then review the diff and affected checks before saving. You can connect a locally installed assistant in **Settings → Providers** and select **Ask** on a record to start a separate conversation with that record attached. See the [Explorer guide](docs/explorer.md) and the [changelog](CHANGELOG.md).

## Features

- **Test the answers.** Save the questions your business depends on, with their expected answers. `lattice test` checks them locally and in CI, and the pull request impact report shows which questions a change affects.
- **Define what your data means.** Describe the things in your domain, such as customers, orders, and products, along with their fields, links, allowed values, and rules, in one YAML file. Lattice checks every record against it.
- **Start from what you already have.** Draft a first version from documents, a SQLite or PostgreSQL database, other database schemas (`.sql`), CSV, JSON, and JSON Lines tables, and WebVTT transcripts. Drafting runs offline by default or with a model provider you configure. Every suggestion shows its source quote and needs a person's approval before it is applied. Rejected suggestions are remembered.
- **Look at it and change it in a browser.** `lattice explore` shows records as a graph or a table, the ontology, question results, and check findings. You can edit all of them, and every change is shown before it is saved. It stays on your machine ([guide](docs/explorer.md)).
- **Work with your AI assistant.** Chat with Claude Code, Codex, Antigravity, or OpenCode in that page, or connect any assistant with `lattice mcp`. [Two skills](docs/mcp.md#teach-a-coding-agent) teach coding agents to use the commands. It reads the schema, queries records, and suggests changes; only you can apply them. In [our test](scripts/ANSWERS.md) on a shop with 5,000 orders, a small model got 36 of 36 answers right with Lattice and 33 of 36 from plain tables, for about an eighth of the cost.
- **Work with records** using append-only JSONL files, CSV and JSON import (`import --all` repeats a saved list of imports), queries, `show-record` to see one record and what links to it, historical views, and deletion tools. The releases can also import from SQLite and keep a SQLite cache for repeated queries.
- **Query your database where it is.** Name its [tables](docs/tables.md), then use the same filters, totals, and metrics on SQLite with `--database shop.db`, or on PostgreSQL with `--database env:SHOP_DB`. Each answer comes with the SQL that gave it.
- **Reuse and share** definitions through locked local paths, Git revisions, and installed Python or npm packages.
- **Export** to OWL/Turtle, SHACL, JSON Schema, LinkML, Apache Ossie, Python dataclasses, TypeScript interfaces, and Markdown.

The core is written in Rust and provides a command-line interface and Rust, Python, and Node APIs.

## Installation

**Windows x64** · The prebuilt [v0.3.1 CLI release](https://github.com/0xPolybit/lattice/releases/tag/v0.3.1) installs from PowerShell without a Rust toolchain.

```powershell
& ([scriptblock]::Create((Invoke-RestMethod 'https://raw.githubusercontent.com/0xPolybit/lattice/v0.3.1/scripts/install-windows.ps1'))) -Version v0.3.1
```

You can also [download the ZIP](https://github.com/0xPolybit/lattice/releases/download/v0.3.1/lattice-windows-x64.zip) and verify its [SHA-256 checksum](https://github.com/0xPolybit/lattice/releases/download/v0.3.1/lattice-windows-x64.zip.sha256).

**Linux x64 and ARM64** · One script picks the build for your machine, checks it, and puts it in `~/.local/bin`.

```sh
curl -fsSL https://raw.githubusercontent.com/0xPolybit/lattice/v0.3.1/scripts/install.sh | sh -s -- v0.3.1
```

**Source build** · Install the CLI from Git with a current stable Rust toolchain.

```sh
cargo install --git https://github.com/0xPolybit/lattice.git --locked
```

To build from a checkout, run `cargo install --path crates/lattice-ontology --locked` at the repository root. The [installation guide](docs/install.md) covers source builds and the Python and Node bindings.

## Quick start

Create a sample shop project, check its schema, and export it:

```sh
lattice init shop --template shop
cd shop
lattice check
lattice show Order
lattice export jsonschema > shop.schema.json
```

An ontology describes classes such as `Customer` and `Order`, attributes such as an order's status, and relations such as the customer who placed an order. The [tutorial](docs/tutorial.md) walks through building and changing a model. The [clinic example](examples/clinic/) models a fictional appointment schedule.

Add records to the shop project and query their relationships:

```sh
lattice add record Customer cust-001 --attrs '{"name":"Ada Lovelace","email":"ada@example.org"}'
lattice add record Order ord-100 --attrs '{"placed_at":"2026-01-15T10:00:00Z","status":"pending"}'
lattice link Order ord-100 customer cust-001
lattice check-data
lattice query Order --where status=pending --follow customer
```

See the [schema language](docs/schema.md) for the YAML format, [records](docs/records.md) for record operations, and [import](docs/import.md).

To try a shop project that reuses Schema.org Product and Offer, follow the [shop interoperability walkthrough](examples/shop-interoperability/README.md).

## Python and Node

Build the bindings from a checkout. Python installs the package and CLI:

```sh
python -m pip install ./bindings/python
```

For Node, build the native module, then install the local package in your project:

```sh
cd bindings/node
npm ci
npm run build
# In your application directory:
npm install /path/to/lattice/bindings/node
```

See the [Python guide](bindings/python/README.md) and [Node guide](bindings/node/README.md) for API examples and requirements.

## Integrations

- **MCP:** Run `lattice mcp` inside a project to expose schema, query, export, drafting, and competency-question tools (`run_questions`) over standard input and output, and `propose_changes` to suggest a change. Configure your host using the [MCP guide](docs/mcp.md).
- **Document drafting:** Ingest local documents, WebVTT transcripts (`.vtt`), and supported exports, then review evidence-backed suggestions. Parquet files are not read; export them as CSV or JSON Lines first. Hosted model providers require consent for each run. See [drafting](docs/drafting.md).
- **Source plugins:** `lattice ingest <input> --plugin <path>` runs an explicitly selected, unsandboxed plugin after confirmation. The [source guide](docs/sources.md) documents the protocol and the offline [local-wiki example](plugins/local-wiki/README.md).
- **Ontology packages:** Use `lattice pkg add`, `check`, and `update` to discover installed ontology packages and maintain a lock file. See [package sharing](docs/sharing.md).
- **SPARQL:** Builds with the optional `sparql` feature can run local, read-only queries over the OWL schema export. See the [export guide](docs/export.md#sparql).

Lattice validates data using its documented application rules. For OWL reasoning, export the schema and use an external reasoner as described in the [export guide](docs/export.md#owl-reasoners).

## Documentation

The [documentation](docs/README.md) has a [quickstart](docs/quickstart.md), a [tutorial](docs/tutorial.md), guides, and a reference for the [schema language](docs/schema.md), the [command line](docs/cli.md), and the [libraries](docs/libraries.md). See also the [examples](examples/), the [shop interoperability example](examples/shop-interoperability/README.md), and the [changelog](CHANGELOG.md).

## Contributing

Bug reports, documentation improvements, and code contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) for setup and submission guidance. To run the local Rust and example checks, use `python scripts/test_local.py` from the repository root.

## License

Lattice is available under the [MIT License](LICENSE).
