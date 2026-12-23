# Changelog

## Unreleased

- `lattice explore` can now change every part of a project: the ontology, records, links, and questions. Each change is shown before it is saved. A rename updates everything that uses the old name. `--read-only` turns editing off.
- Chat with Claude Code, Codex, or OpenCode in `lattice explore`. The agent reads the project and suggests changes; a person applies them.
- New MCP tools `propose_changes` and `read_questions`, and `lattice mcp [DIR]` takes the project folder.
- Record logs have a new `unset` operation that clears a value. Lattice 0.2.0 and earlier cannot read a log that uses it.
- Fix `lattice mcp` refusing `ping` and `tools/list` requests that carry the standard `_meta` field, which stopped Codex from using it.

## v0.2.0

- Rewrite the documentation as user guides with examples. Plans, research, and decision records are no longer in `docs/`; they remain in Git history.
- Remove research notes, internal reports, experiments, and the drafting evaluation from the repository.
- A new [design system](DESIGN.md) for the website, docs, and explorer: orange on warm neutrals, Manrope, and rounded shapes, with docs search on Ctrl or Command K.
- Add `lattice explore`, a read-only web page over one project that only this machine can reach.
- Check, query, and import records faster and with less memory.
- Rust API change for v0.2.0. `Record.attrs` and `Record.relations` now use sorted `Members`. Use `.get("name")` or `.iter()` for reads and `.to_map()` for an owned `BTreeMap`.
- Polish the website, docs, and explorer: press and touch feedback, 44px touch targets, pinch to zoom, clearer loading, error, and empty states with **Try again**, a status line in the explorer, heading links and better search in the docs, share images, and YAML syntax colours.
- `query`, `show-record`, and `import` suggest the likely name after a typo, and `lattice --help` groups its commands.
- Fix `lattice import` rejecting a value as a duplicate because a subclass that redeclares the attribute already uses it. Unique numbers, dates, and timestamps no longer make large imports slow.

## v0.1.1

- Polish the first-run path: clearer missing-file messages that name the file and fix, ignored example caches, and updated roadmap status.
- Run competency questions from the shared library and language bindings: `Project.run_questions()` in Rust and Python and `Project.runQuestions()` in Node, with the same report as `lattice test`.
- Speed up competency questions in `lattice test` and the read-only MCP `run_questions` tool, `show-record` lookups, large imports, and drafting. Add the command benchmark suite and run it with a time limit in the local check.
- Split the documentation index into current guides, background, and history, and redesign the website with a `/docs/` section rendered from `docs/` and a GitHub Pages workflow.

## v0.1.0

- Rehearse a compiler-free Windows x64 CLI install from a checksummed GitHub release archive.

- Define ontologies in YAML, validate them, and compare schema changes in CI. Export to OWL, SHACL, JSON Schema, LinkML, Python, TypeScript, and Markdown.
- Manage local JSONL records. Import CSV or JSON, validate links and values, query current or historical data, and remove forgotten records from local logs.
- Ingest local documents and supported exports, draft an ontology with offline rules or a model, and review proposals against source evidence before applying them.
- Reuse ontologies through locked local, Git, and installed package imports. Describe stable term identities, deprecations, and evidence-backed mappings.
- Access Lattice through the CLI, Python and Node bindings, or the read-only MCP server. Opt in to local source plugins, the SQLite query cache, or read-only SPARQL over exported schema triples.
