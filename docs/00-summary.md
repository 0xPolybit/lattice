# 00 · Summary

Lattice is an open-source ontology toolkit: tests for what your data means. An [ontology](what-is-an-ontology.md) is a written definition of the things your business deals with and how they relate.

## What you can do with it

- **Define** classes, attributes, relations, allowed values, and simple rules in one YAML file.
- **Check** the design and every record against it, with messages that say what to fix.
- **Test** the answers your business depends on, locally and in CI.
- **Look** at records and the ontology in a browser with [`lattice explore`](41-explorer.md).
- **Draft** a first design from documents and tables, and review each proposal against its source.
- **Share** definitions through locked local paths, Git revisions, and installed npm or Python packages.
- **Export** to OWL, SHACL, JSON Schema, LinkML, Python, TypeScript, and Markdown.
- **Connect** an AI assistant through a read-only [MCP server](20-mcp-server.md).

The core is Rust, with a command line and Python and Node libraries. Records are JSON Lines files in your project, so Git tracks them.

## Who it is for

Engineers and data teams who keep their work in Git and CI, especially teams connecting AI assistants to company data.

## What it is not

- Not a server or a hosted product. There are no accounts, and nothing runs unless you start it.
- Not a database. Export your records if you need one.
- Not an OWL reasoner. Run an [external reasoner](22-external-reasoner.md) on the OWL export. Exports are documented projections, not lossless round trips.

## Where it stands

A Windows x64 command line is released. Python and Node packages build from source and are not published yet. See [install](10-install-and-distribution.md), then follow the [shop quickstart](36-shop-quickstart.md).
