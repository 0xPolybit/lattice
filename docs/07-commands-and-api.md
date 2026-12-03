# 07 · Commands and library API

> **Status:** full-version blueprint · Phase 1 is in progress. Record writes, `check-data`, and CSV/JSON import are implemented; query and forget remain in progress. Phase 0 status is tracked in [13](13-roadmap-and-decisions.md#current-phase-0-status).

The long-term goal is to make each feature available from the command line and the Rust, Python, and Node libraries. The Phase 0 section describes the current schema API. Phase 1 record writes, checks, and CSV/JSON import are available from the CLI; query, forget, and SDK record APIs remain in progress.

## Command line

Usage: `lattice <command> [options]`

| Command | What it does | Example | Phase |
|---|---|---|---|
| `init` | Creates a project, optionally from a template | `lattice init shop --template shop` | 0 |
| `check` | Validates the schema | `lattice check` | 0 |
| `check-data` | Validates live records against the schema and their links | `lattice check-data` | 1 · implemented |
| `show` | Prints the classes, attributes, and relations | `lattice show Order` | 0 |
| `graph` | Prints packages and mappings | `lattice graph --format dot` | 3 |
| `fmt` | Rewrites the schema in canonical form | `lattice fmt` | 0 |
| `add` | Adds a class, attribute, or relation to the schema, or creates or updates a record. | `lattice add class Invoice` · `lattice add attr Invoice total:decimal:required` · `lattice add rel Invoice customer:Customer:one` · `lattice add record Customer cust-001 --attrs '{"name":"Ada"}'` | 0 / 1 · record writes implemented |
| `link`, `unlink`, `delete` | Adds or removes a relation target, or hides and clears a record. | `lattice link Order ord-100 customer cust-001` · `lattice delete Customer cust-001` | 1 · implemented |
| `diff` | Classifies changes between two schemas | `lattice diff old.yaml ontology.yaml --fail-on breaking` | 0 |
| `export` | Writes an export format to standard output | `lattice export owl > shop.ttl` | 0 |
| `import` | Loads records from a headered CSV or JSON array | `lattice import customers.csv --as Customer --id-column email --map display_name=name` | 1 · implemented |
| `query` | Filters records and follows relations | `lattice query Order --where status=pending --follow customer` | 1 |
| `forget` | Removes every line about one record, after confirmation | `lattice forget Customer cust-001` | 1 |
| `ingest` | Reads documents from files, exports, git, or a plugin | `lattice ingest ./policies --as documents` | 2 |
| `draft` | Proposes a draft ontology from documents. Hosted providers need `--consent-hosted` on every run. | `lattice draft ./policies --provider ollama --model qwen2.5:7b` | 2 |
| `review` | Accepts or rejects each drafted item | `lattice review draft/` | 2 |
| `pkg add`, `pkg check`, `pkg update` | Manages ontology packages and the lock file | `lattice pkg add acme-hr-ontology` | 3 |

Exports are: `owl` (Turtle), `shacl`, `jsonschema`, `python`, `typescript`, and `markdown`.

`import` accepts `--as CLASS`, `--id-column COLUMN`, repeatable `--map COLUMN=ATTRIBUTE`, and `--on-error fail|skip`. It validates each row and its relation links together, then publishes accepted rows as one class-log update. See [05 · Data and storage](05-data-and-storage.md#importing) for type conversion, relation fields, source metadata, and failure behavior.

### Planned shared options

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

### Planned settings and their order

Settings come from four places, in this order of priority:

1. Command-line options.
2. Environment variables, named `LATTICE_*`.
3. `lattice.toml` in the project.
4. Built-in defaults.

Secrets, such as model API keys, come only from environment variables. Lattice never writes them to a project file or to a log.

## Phase 0 library APIs

The current bindings synchronously load and check a schema. The Node API follows the same shape as Rust and Python; it does not return promises.

### Python

```python
import lattice_ontology as lattice

project = lattice.Project.open("examples/shop")
assert project.is_valid()
print(project.classes())
print(project.class_info("Order"))
models = project.export("python")
updated_text = project.add_attribute("Order", "total:decimal:required")
```

### Planned Phase 3 package loading

The current bindings do not resolve packages. A later-phase API may load one by name:

```python
ontology = lattice.load_package("acme-hr-ontology")
print(ontology.classes["Employee"].attributes.keys())
```

### Node

```js
import { Project } from "lattice-ontology";

const project = Project.open("examples/shop");
if (!project.isValid()) throw new Error('The design has errors');
console.log(project.classes());
console.log(project.classInfo("Order"));
const types = project.export("typescript");
const updatedText = project.addAttribute("Order", "total:decimal:required");
```

### Rust

```rust
use lattice_ontology::{export::Format, Project};
use std::path::Path;

let project = Project::open(Path::new("examples/shop"))?;
let classes = project.classes()?;
let order = project.class("Order")?;
let types = project.export(Format::TypeScript)?;
```

## Library rules

- Planned record-changing functions return the same error codes as the command line.
- Planned functions that read large data return results in pages, so memory use stays bounded.
- Phase 0 calls are synchronous in Rust, Python, and Node. Each reads one schema capped at 1 MiB and performs schema operations. Revisit the Node API if Phase 1 record I/O needs asynchronous operations.
- No function prints to the terminal, except the command line itself.

## Stability

Version 1 is pre-1.0 while the design settles. Commands and functions may change in a minor release, and every change is listed in the changelog. From version 1.0, the command names, the library functions, and the record format change only in major releases.
