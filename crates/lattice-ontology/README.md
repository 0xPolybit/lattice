# lattice-ontology

The Rust library and command line for Lattice. Lattice describes the important
things in a subject, the facts about them, and how they connect in a checked
YAML file called `ontology.yaml`.

For example, a shop can have `Customer`, `Product`, and `Order` classes. A
customer has a name and email. An order points to the customer who placed it.
These classes, facts, and connections are the ontology.

## Try the example

From the repository root:

```sh
cargo run -p lattice-ontology -- check examples/shop
```

To show a class or export a format, run the commands from the project folder:

```sh
cd examples/shop
cargo run -p lattice-ontology -- show Order
cargo run -p lattice-ontology -- export jsonschema
cd ../..
```

To create a project you can edit, first install the command:

```sh
cargo install --path crates/lattice-ontology --locked
lattice init my-shop --template shop
cd my-shop
lattice check
```

`lattice check` tells you whether the design is valid. If it finds a problem,
it shows where the problem is and suggests a fix. `lattice show Order` prints
one class. `lattice --help` and `lattice <command> --help` explain the other
commands.

## Add and find records

Records are examples of the things in your design. In `my-shop`, add one
customer and one order, connect them, then check and query the data:

```sh
lattice add record Customer cust-001 --attrs '{"name":"Ada Lovelace","email":"ada@example.org"}'
lattice add record Order ord-100 --attrs '{"placed_at":"2026-01-15T10:00:00Z","status":"pending"}'
lattice link Order ord-100 customer cust-001
lattice check-data
lattice query Order --where status=pending --follow customer
```

The `data/` folder stores records as readable JSON Lines files. See
[the data guide](../../docs/05-data-and-storage.md) for import, query, history,
and deletion behavior.

To ingest text documents and create a grounded ontology draft, run `lattice ingest ./policies`, then choose a provider:

```sh
lattice draft --provider none
lattice draft --provider ollama --model llama3.1
lattice draft --provider openai-compatible --model your-model --consent-hosted
```

Remote model endpoints require consent for each run. Set `LATTICE_API_KEY` in the environment when the OpenAI API requires it.
Markdown, text, CSV, JSON, and JSONL files are read recursively into
`.lattice/ingest/documents.jsonl`. Run `lattice review` to inspect its source
quotes and confirm which proposals to add to `ontology.yaml`.

## Use it from Rust

```rust
use std::path::Path;

use lattice_ontology::{export::Format, Project};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let project = Project::open(Path::new("examples/shop"))?;
    println!("{}", project.show()?);

    let order = project.class("Order")?;
    let typescript = project.export(Format::TypeScript)?;
    println!("{} attributes", order.attributes.len());
    println!("{typescript}");
    Ok(())
}
```

`Project::open` reads and checks a project. Its schema methods return owned
values, including inherited attributes and relations. Record queries are
available from an opened project; record writes through the Rust, Python, and
Node libraries are not implemented yet.

## Export formats

`lattice export FORMAT` writes to standard output. The available formats are
`jsonschema`, `owl`, `shacl`, `python`, `typescript`, and `markdown`. Some
formats cannot express every Lattice rule; those exports explain what they
cannot represent and refuse to produce incomplete output.

See the [export format reference](../../docs/export-formats.md) for what each
format includes, what it leaves out, and the limits it checks.

## Build and test

From the repository root:

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all -- --check
```

Python and Node packages build the same Rust core from this checkout. Read the
[Python guide](../../bindings/python/README.md) and
[Node guide](../../bindings/node/README.md) for installation and API examples.
The packages are not published yet.

## More help

- [Shop tutorial](../../docs/16-shop-tutorial.md): create and change a schema.
- [Schema language](../../docs/04-schema-language.md): classes, attributes,
  relations, and constraints.
- [Command and API reference](../../docs/07-commands-and-api.md): CLI options
  and library examples.
- [Roadmap](../../docs/13-roadmap-and-decisions.md): what is implemented and
  what is planned.

Local files, ChatGPT and Slack exports, Git revisions, and PDF text can be
ingested with `lattice ingest`. Heuristic and model-assisted drafting and
evidence-backed proposal review are available through `lattice draft` and
`lattice review`. Direct local ontology imports are supported with `lattice
lock`; package imports remain planned.
