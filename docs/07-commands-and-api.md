# 07 · Commands and library API

> **Status:** draft v1 (2026-11-28) · blueprint only · the names here are proposals

Every feature is available from the command line. The Python, Node, and Rust libraries offer the same operations as functions. The examples below show the intended shape of each one.

## Command line

Usage: `lattice <command> [options]`

| Command | What it does | Example |
|---|---|---|
| `init` | Creates a project, optionally from a template | `lattice init shop --template shop` |
| `check` | Validates the schema and resolves imports | `lattice check` |
| `check-data` | Validates the records against the schema | `lattice check-data` |
| `show` | Prints the classes, attributes, and relations | `lattice show Order` |
| `graph` | Prints packages and mappings | `lattice graph --format dot` |
| `fmt` | Rewrites the schema in canonical form | `lattice fmt` |
| `add` | Adds a class, attribute, or relation without editing the file. Attribute flags are `required`, `unique`, and `many`. A relation takes `one` or `many`, with an optional `required` flag. | `lattice add class Invoice` · `lattice add attr Invoice total:decimal:required` · `lattice add rel Invoice customer:Customer:one` |
| `diff` | Classifies changes between two schemas | `lattice diff old.yaml ontology.yaml --fail-on breaking` |
| `export` | Writes an export format to standard output | `lattice export owl > shop.ttl` |
| `import` | Loads records from a CSV or JSON file | `lattice import customers.csv --as Customer --id-column email` |
| `query` | Filters records and follows relations | `lattice query Order --where status=pending --follow customer` |
| `forget` | Removes every line about one record, after confirmation | `lattice forget Customer cust-001` |
| `ingest` | Reads documents from files, exports, git, or a plugin | `lattice ingest ./policies --as documents` |
| `draft` | Proposes a draft ontology from documents. Hosted providers need `--consent-hosted` on every run. | `lattice draft ./policies --provider ollama --model qwen2.5:7b` |
| `review` | Accepts or rejects each drafted item | `lattice review draft/` |
| `pkg add`, `pkg check`, `pkg update` | Manages ontology packages and the lock file | `lattice pkg add acme-hr-ontology` |
| `doctor` | Checks the installation, the providers, and the project | `lattice doctor` |

Exports are: `owl` (Turtle), `shacl`, `jsonschema`, `python`, `typescript`, and `markdown`.

### Shared options

| Option | Meaning |
|---|---|
| `--project <dir>` | Use this folder instead of the current one |
| `--json` | Print machine-readable output, for scripts |
| `--quiet` | Print only errors |
| `--as-of <timestamp>` | Read the records as they were at this time ([05](05-data-and-storage.md)) |

### Exit codes

| Code | Meaning |
|---|---|
| 0 | Success, with no errors |
| 1 | Errors were found in the schema, the records, or the diff |
| 2 | The command was used incorrectly, a file could not be read, or the output could not be written |
| 3 | An external step failed, such as an unreachable model provider |

### Settings and their order

Settings come from four places, in this order of priority:

1. Command-line options.
2. Environment variables, named `LATTICE_*`.
3. `lattice.toml` in the project.
4. Built-in defaults.

Secrets, such as model API keys, come only from environment variables. Lattice never writes them to a project file or to a log.

## Python

```python
import lattice_ontology as lattice

project = lattice.Project.open(".")        # reads lattice.toml and ontology.yaml
project.check()                            # raises an error with the same messages as the command line

project.add("Customer", id="cust-001", name="Ada Lovelace", email="ada@example.org")
project.link("Order", "ord-100", "customer", "cust-001")

rows = project.query("Order", where={"status": "pending"}, follow=["customer"])
print(rows[0]["customer"]["name"])

project.export("python", out="models.py")  # typed dataclasses for your application
```

A package is loaded by name:

```python
ontology = lattice.load_package("acme-hr-ontology")
print(ontology.classes["Employee"].attributes.keys())
```

## Node

```js
import { Project } from "lattice-ontology";

const project = await Project.open(".");
await project.check();

await project.add("Customer", { id: "cust-001", name: "Ada Lovelace", email: "ada@example.org" });
const rows = await project.query("Order", { where: { status: "pending" }, follow: ["customer"] });
console.log(rows[0].customer.name);

await project.export("typescript", { out: "models.ts" });
```

## Rust

```rust
use lattice_ontology::Project;

let project = Project::open(".")?;
project.check()?;
project.add("Customer", [("id", "cust-001"), ("name", "Ada Lovelace")])?;
let rows = project.query("Order").where_eq("status", "pending").follow("customer").run()?;
```

## Library rules

- Every function that changes records returns the same error codes as the command line.
- Functions that read large data return results in pages, so memory use stays bounded.
- Each library call is synchronous in Python and Rust. In Node, each call returns a promise.
- No function prints to the terminal, except the command line itself.

## Stability

Version 1 is pre-1.0 while the design settles. Commands and functions may change in a minor release, and every change is listed in the changelog. From version 1.0, the command names, the library functions, and the record format change only in major releases.
