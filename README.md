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
</div>

![Lattice checking a shop ontology and showing the Order class](assets/brand/demo.gif)

## Valid data can still give the wrong answer

Order `ord-101` in a shop has already shipped. An update marks it as `pending`. That is an allowed status, so every record still passes validation. But the answer to "Which orders are still waiting for payment?" is now wrong.

Lattice keeps that question with its expected answer, next to a written definition of what an order, a customer, and a status mean. When a change makes the answer wrong, `lattice test` fails, and the [impact report](docs/35-ontology-impact.md) on the pull request shows which questions changed. [Run the shop checks yourself](docs/36-shop-quickstart.md) or [watch the 14-second demo](assets/brand/shop-checks.mp4).

## Who it is for

Engineers and data teams who keep their work in Git and CI, especially teams connecting AI assistants to company data. Lattice runs on your machine, keeps everything in ordinary files, and needs no server, account, or model provider.

**Why it matters, in one paragraph for the people who approve tools:** every company has words like "customer" and "paid order" that teams, reports, and AI tools interpret differently. Lattice is a version-controlled rulebook for those words. It checks the data against the rulebook and re-checks the answers the business depends on whenever something changes. A wrong answer is caught when a change is proposed, not after a customer sees it. The rulebook lives in files the company owns, and every change to it is reviewed.

## Features

- **Test the answers.** Save the questions your business depends on, with their expected answers. `lattice test` checks them locally and in CI, and the pull request impact report shows which questions a change affects.
- **Define what your data means.** Describe the things in your domain, such as customers, orders, and products, along with their fields, links, allowed values, and rules, in one YAML file. Lattice checks every record against it.
- **Start from what you already have.** Draft a first version from documents, CSV, JSON, and JSON Lines tables, and WebVTT transcripts. Drafting runs offline by default or with a model provider you configure. Every suggestion shows its source quote and needs a person's approval before it is applied. Rejected suggestions are remembered.
- **Look at it in a browser.** `lattice explore` shows records as a graph or a table, the ontology, question results, and check findings. It is read-only and stays on your machine ([guide](docs/41-explorer.md); build from source until the next release).
- **Give AI assistants the same definitions.** `lattice mcp` lets an assistant read the schema, query records, and run the saved questions. It cannot change anything.
- **Work with records** using append-only JSONL files, CSV and JSON import (`import --all` repeats a saved list of imports), queries, `show-record` to see one record and what links to it, historical views, and deletion tools. Optional SQLite acceleration is available through a Cargo feature.
- **Reuse and share** definitions through locked local paths, Git revisions, and installed Python or npm packages.
- **Export** to OWL/Turtle, SHACL, JSON Schema, LinkML, Python dataclasses, TypeScript interfaces, and Markdown.

The core is written in Rust and provides a command-line interface and Rust, Python, and Node APIs.

## Installation

**Windows x64** · Install the [v0.1.1 CLI release](https://github.com/0xPolybit/lattice/releases/tag/v0.1.1) from PowerShell. No Rust toolchain is required.

```powershell
& ([scriptblock]::Create((Invoke-RestMethod 'https://raw.githubusercontent.com/0xPolybit/lattice/v0.1.1/scripts/install-windows.ps1'))) -Version v0.1.1
```

You can also [download the ZIP](https://github.com/0xPolybit/lattice/releases/download/v0.1.1/lattice-windows-x64.zip) and verify its [SHA-256 checksum](https://github.com/0xPolybit/lattice/releases/download/v0.1.1/lattice-windows-x64.zip.sha256).

**Source build** · Install the CLI from Git with a current stable Rust toolchain.

```sh
cargo install --git https://github.com/0xPolybit/lattice.git --locked
```

To build from a checkout, run `cargo install --path crates/lattice-ontology --locked` at the repository root. The [installation guide](docs/10-install-and-distribution.md) covers source builds and the Python and Node bindings.

## Quick start

Create a sample shop project, check its schema, and export it:

```sh
lattice init shop --template shop
cd shop
lattice check
lattice show Order
lattice export jsonschema > shop.schema.json
```

An ontology describes classes such as `Customer` and `Order`, attributes such as an order's status, and relations such as the customer who placed an order. The [shop tutorial](docs/16-shop-tutorial.md) walks through building and changing a model. The [clinic example](examples/clinic/) models a fictional appointment schedule.

Add records to the shop project and query their relationships:

```sh
lattice add record Customer cust-001 --attrs '{"name":"Ada Lovelace","email":"ada@example.org"}'
lattice add record Order ord-100 --attrs '{"placed_at":"2026-01-15T10:00:00Z","status":"pending"}'
lattice link Order ord-100 customer cust-001
lattice check-data
lattice query Order --where status=pending --follow customer
```

See the [schema guide](docs/04-schema-language.md) for the YAML format and the [data guide](docs/05-data-and-storage.md) for record operations and import.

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

- **MCP:** Run `lattice mcp` inside a project to expose read-only schema, query, export, drafting, and competency-question tools (`run_questions`) over standard input and output. Configure your host using the [MCP guide](docs/20-mcp-server.md).
- **Document drafting:** Ingest local documents, WebVTT transcripts (`.vtt`), and supported exports, then review evidence-backed suggestions. Parquet files are not read; export them as CSV or JSON Lines first. Hosted model providers require consent for each run. See [AI drafting](docs/08-ai-drafting.md).
- **Source plugins:** `lattice ingest <input> --plugin <path>` runs an explicitly selected, unsandboxed plugin after confirmation. The [source guide](docs/09-sources-and-plugins.md) documents the protocol and the offline [local-wiki example](plugins/local-wiki/README.md).
- **Ontology packages:** Use `lattice pkg add`, `check`, and `update` to discover installed ontology packages and maintain a lock file. See [package sharing](docs/21-packages.md).
- **SPARQL:** Builds with the optional `sparql` feature can run local, read-only queries over the OWL schema export. See the [command guide](docs/07-commands-and-api.md).

Lattice validates data using its documented application rules. For OWL reasoning, export the schema and use an external reasoner as described in the [reasoner guide](docs/22-external-reasoner.md).

## Documentation

- [Documentation index](docs/README.md) and [command reference](docs/07-commands-and-api.md)
- [Schema language](docs/04-schema-language.md) and [data and storage](docs/05-data-and-storage.md)
- [Shop tutorial](docs/16-shop-tutorial.md) and [examples](examples/)
- [Shop interoperability example](examples/shop-interoperability/README.md)
- [Installation and distribution](docs/10-install-and-distribution.md) and [changelog](CHANGELOG.md)

## Contributing

Bug reports, documentation improvements, and code contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) for setup and submission guidance. To run the local Rust and example checks, use `python scripts/test_local.py` from the repository root.

## License

Lattice is available under the [MIT License](LICENSE).
