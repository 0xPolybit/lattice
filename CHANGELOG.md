# Changelog

## Unreleased

### Queries

- Filters can leave out a value with `status!=cancelled`, take any of a list with `status=[pending, paid]`, and ask for records with no value or link with `email is missing` and `customer is missing`, or with one with `is present`. They work wherever filters do, on records and on a database.
- `--sort placed_at:desc` orders records, or the groups of a total, and `--limit 10` shows only the first, so one query gives the top ten customers by revenue. Saved questions, `query_records` for assistants, and the Python and Node libraries take `sort` and `limit` too.
- `--total distinct:customer.id` counts different values, such as how many customers ordered, however many orders each has. It also works in a ratio such as `sum:items.price / distinct:customer.id`, in metrics, saved questions, and the libraries, for assistants, and on a database.
- `--having 'sum:items.price<20'` keeps only the groups whose total matches, such as the customers whose orders are worth less than 20. Saved questions, `query_records` for assistants, the web page, and the libraries take `having` too.
- `--count-groups customer.id` counts the groups instead of listing them, so with `--having` one query answers how many customers ordered for less than 20, in all or for each status. It is `count_groups` in the same places as `having`.
- `--latest placed_at --for-each customer.id` keeps the latest order of each customer, for a list or a total. `--where` chooses the records it picks from, and `--then-where status=pending` filters the picked ones, for the customers whose latest order is pending. Saved questions, `query_records` for assistants, the web page, and the libraries take `latest`, `for_each`, and `then_where` too.
- A query on a database says how many links lead to a record that is not there, such as orders that name a deleted customer, because an answer that goes through those links leaves them out.
- `name=[a, b]` used to match that exact text. It now means "a or b".
- In Rust, `QueryOptions` has the new fields `sort`, `limit`, `latest`, `for_each`, and `then_where`, and `TotalsOptions` has `having` and `count_groups`. Code that lists every field needs `..QueryOptions::default()` or `..TotalsOptions::default()`.
- v0.3.1 does not read the new filters, `distinct:`, or `having`, `count_groups`, `latest`, `for_each`, `then_where`, `sort`, and `limit` in saved questions. Upgrade everyone who shares the project before you use them.

### PostgreSQL

- `lattice query`, `lattice test`, and `lattice mcp` answer from a PostgreSQL database with `--database env:SHOP_DB`, where `SHOP_DB` is an environment variable that holds its address. Filters, relations, totals, and metrics give the answers that the same rows give as records, in a read-only transaction. Release builds include it; add `--features postgres` when you build from source. See [PostgreSQL](https://github.com/0xPolybit/lattice/blob/main/docs/tables.md#postgresql).
- `lattice ingest env:SHOP_DB` reads the schema of a PostgreSQL database, so `lattice draft` proposes its classes and `tables.yaml`, with the undeclared links, dates, and allowed values that the rows show. See [databases](https://github.com/0xPolybit/lattice/blob/main/docs/sources.md#postgresql).

### Installing

- The CLI is also built for macOS, on Apple silicon and Intel, and `install.sh` installs it there. The macOS builds are not signed by Apple.
- Debian and Ubuntu have a package, for x64 and ARM64: download `lattice-linux-x64.deb` or `lattice-linux-arm64.deb`, then run `sudo apt install ./lattice-linux-x64.deb`.

### Web page

- In the chat, naming a document that `lattice ingest` read failed on Linux with "has more than one name (a hard link)". It works now.

### Records

- On Linux, a project under a linked folder never got its optional SQLite cache, so repeated queries were slower. It does now.

### Drafting

- Drafting from a database proposes reverse links such as `Customer.orders` alongside `Order.customer`. Both use the same database links.
- `lattice draft` keeps links that it lost or got wrong: a reference to a unique column that is not the primary key, such as `REFERENCES cards (uuid)`, a reference in a column named `id`, and `account_id` beside a column named `account`. A draft made earlier from such a database can have relations that match no records, so draft it again.
- We asked 240 questions of a public benchmark, BIRD Mini-Dev, on ontologies that nobody edited. See [the results](https://github.com/0xPolybit/lattice/blob/main/scripts/BIRD.md).

## v0.3.1

### Upgrading

- v0.3.0 reports `metrics` and `owner` in an ontology as unknown keys. Upgrade everyone who shares the project, and its CI, before you use them.

### Install

- Releases from this one on hold the command line for Linux, on x64 and ARM64, as well as Windows x64. `scripts/install.sh` downloads one, checks its SHA-256, and puts it in `~/.local/bin`. The Linux build needs no particular distribution.

### Database tables

- `lattice query`, `lattice test`, and `lattice mcp` take `--database shop.db` to answer from a SQLite database, opened read-only, without importing it. Filters, relations, totals, and metrics work as they do on records. The SQL comes with each answer, and a table or column that does not exist is reported. See [query the database](https://github.com/0xPolybit/lattice/blob/v0.3.1/docs/tables.md#query-the-database).
- `tables.yaml` says which database table and columns hold each class. `lattice check` reads it, `lattice show` prints it, renames keep it right, and the Apache Ossie export uses it in place of placeholder names. See [name your database tables](https://github.com/0xPolybit/lattice/blob/v0.3.1/docs/tables.md).

### Import

- `lattice import shop.db --table customers` loads records straight from a table or view of a SQLite database, and `imports.json` entries can name a `table`. Release builds include it; add `--features sqlite` when you build from source. See [SQLite](https://github.com/0xPolybit/lattice/blob/v0.3.1/docs/import.md#sqlite).
- `--map` can point a column at a relation, as in `--map customer_id=customer`.

### Drafting

- `lattice ingest shop.db` reads the schema of a SQLite database, so `lattice draft` proposes its classes. It also proposes the keys, links, dates, and allowed values that the rows show and the schema does not declare. See [databases](https://github.com/0xPolybit/lattice/blob/v0.3.1/docs/sources.md#databases).
- Drafting from a database or a `.sql` file writes `tables.yaml` too, and `lattice review` adds the tables of the classes you accept.
- A table of two references and nothing else, such as `order_products`, is drafted as a relation to many records instead of a class.
- `lattice draft` compares the values of your tables to find relations that column names do not show, and to question the ones that do not fit.
- It proposes a list of allowed values for text columns that repeat a few of them.
- It reads the schema of a database from a `.sql` file, such as the output of `pg_dump --schema-only`, with its types, foreign keys, required and unique columns, allowed values, and comments. See [databases](https://github.com/0xPolybit/lattice/blob/v0.3.1/docs/sources.md#databases).
- With a model, it proposes descriptions and synonyms copied from your documents. Table rows are no longer sent to the model.

### Queries

- `lattice query` works out totals with `--total` (`count`, `sum`, `average`, `min`, `max`) and `--group-by`. Saved questions, `query_records` for assistants, and the Python and Node libraries take the same totals.
- Filters can go through relations, as in `--where 'customer.name~Ada'`, and can use the record's `id`.
- Saved answers compare numbers by value, so `20` matches `20.00`.

### Metrics

- Give a total one agreed definition with `metrics` on a class, such as `revenue`: a total, the records that count, a description, and synonyms. Use the name in `lattice query --total`, saved questions, `query_records` for assistants, the libraries, and the Explorer. `lattice diff` reports a changed definition as breaking. See [metrics](https://github.com/0xPolybit/lattice/blob/v0.3.1/docs/schema.md#metrics).
- A total can multiply two fields of a record, as in `sum:quantity * unit_price`, and divide one total or metric by another, as in `revenue / count`. See [calculated metrics](https://github.com/0xPolybit/lattice/blob/v0.3.1/docs/schema.md#calculated-metrics).

### Duplicate records

- `lattice duplicates Customer` lists records that are probably the same, and `lattice merge` keeps one, fills its gaps from the other, and moves every link to it. Importing the same file again keeps the merge. The Explorer lists duplicates under **Checks**, and assistants find them with `find_duplicates`. See [duplicates](https://github.com/0xPolybit/lattice/blob/v0.3.1/docs/records.md#duplicates).

### Finding terms

- `lattice find client` finds `Customer` through its synonyms, and looks at names, allowed values, and descriptions. Assistants get the same search as `find_terms`, and the libraries as `find`.

### Owners and reviews

- Name the `owner` of a class, metric, or enum. `lattice mark-reviewed` records who agreed with a definition, and `lattice check` warns when it changes afterwards. See [owners and reviews](https://github.com/0xPolybit/lattice/blob/v0.3.1/docs/schema.md#owners-and-reviews).

### Export

- `lattice export ossie` writes an [Apache Ossie](https://ossie.apache.org/) semantic model, which moves your classes, links, and metrics into tools such as NVIDIA Auto-Ontology. See [Apache Ossie](https://github.com/0xPolybit/lattice/blob/v0.3.1/docs/export.md#apache-ossie).

### Coding agents

- Two skills teach agents such as Claude Code and Codex to use Lattice: `lattice-query` answers questions, and `lattice-ontology` changes the ontology. See [teach a coding agent](https://github.com/0xPolybit/lattice/blob/v0.3.1/docs/mcp.md#teach-a-coding-agent).

### Chat

- Above an answer in the Explorer, see the searches, filters, and records it rests on. Class, field, and record names link to the project.

### Answers measured

- `scripts/measure_answers.py` compares a model's answers with and without Lattice, on a generated shop or on your own project and questions. See [the results](https://github.com/0xPolybit/lattice/blob/v0.3.1/scripts/ANSWERS.md).

### Website

- Two new pages: [AI assistants](https://0xpolybit.github.io/lattice/assistants/), with a measured comparison and set-up steps, and [Examples](https://0xpolybit.github.io/lattice/examples/), with four projects to copy. The navigation shows them and the docs.
- The home page has a background: the grid of the Lattice mark behind the first and last sections, which lights up near the pointer, streaks that run between random points of it, and a grey band behind the explorer section.

## v0.3.0

### Explorer and chat

- Edit classes, fields, relations, enums, records, links, and saved questions in `lattice explore`. Review the diff and its effect on validation and saved answers before applying.
- Connect locally installed Claude Code, Codex, Antigravity, or OpenCode in Settings. Set the default provider, model, and effort for new chats.
- Mention records and schema terms with `@`, attach files or indexed documents, and start common prompts with `/`. Open a separate chat from selected records or schema terms.
- Copy answers or fork a conversation at an answer. Use the branch picker to return to the original conversation.
- Redesigned Explorer pages, landing site, and documentation navigation.

### CLI and integrations

- `lattice mcp [DIR]` accepts a project folder. The new `read_questions` and `propose_changes` tools let assistants read saved questions and submit edits for review in Explorer.
- MCP accepts the standard `_meta` field in `ping` and `tools/list`, fixing discovery in Codex.
- Record logs support `unset` to clear an attribute. Use v0.3.0 or later to read any log that contains this operation.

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
