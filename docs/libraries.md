# Python, Node, and Rust

The libraries run the same core as the command line, so they give the same answers. [Install them](install.md#python-and-node-libraries) from a clone. The examples use `examples/shop` from the repository.

## Python

```python
import lattice_ontology as lattice

project = lattice.Project.open("examples/shop")
project.is_valid()                      # True
project.classes()                       # ['Customer', 'Product', 'Order']
project.class_info("Order")             # a dict, including inherited members

orders = project.query_records("Order", filters=["status=pending"], follow=["customer"])
by_status = project.query_totals("Order", totals=["count", "sum:items.price"], group_by=["status"])
orders[0]["followed"]["customer"][0]["attrs"]["name"]   # 'Ada Lovelace'

report = project.run_questions()        # the same checks as `lattice test`
assert report["passed"]

print(project.export("typescript"))
```

`ValidationError` means the design has errors, `ExportError` that a format cannot express it, and `LatticeError` any other refusal. The first two have a `diagnostics` list. Decimals are returned as `decimal.Decimal`.

## Node

```js
const { Project } = require('lattice-ontology');

const project = Project.open('examples/shop');
project.isValid();                       // true
project.classes();                       // ['Customer', 'Product', 'Order']

const orders = project.queryRecords('Order', {
  filters: ['status=pending'],
  follow: ['customer'],
  asOf: '2026-12-31T00:00:00Z',
});
const byStatus = project.queryTotals('Order', {
  totals: ['count', 'sum:items.price'],
  groupBy: ['status'],
});

const report = project.runQuestions();   // { passed, questions }
console.log(project.export('owl'));
```

Errors carry a `code`, such as `LATTICE_VALIDATION`, `LATTICE_EXPORT`, or `LATTICE_ERROR`. TypeScript types are included. Calls are synchronous.

## Rust

```toml
[dependencies]
lattice-ontology = { git = "https://github.com/0xPolybit/lattice.git" }
```

```rust
use lattice_ontology::{export::Format, records::QueryOptions, Project};
use std::path::Path;

let project = Project::open(Path::new("examples/shop"))?;
let classes = project.classes()?;
let orders = project.query_records(
    "Order",
    &QueryOptions {
        filters: vec!["status=pending".into()],
        follow: vec!["customer".into()],
        ..QueryOptions::default()
    },
)?;
let types = project.export(Format::TypeScript)?;
let report = project.run_questions()?;
```

## Change an ontology from code

`add_class`, `add_attribute`, and `add_relation` (`addClass` and so on in Node) return the new YAML. Pass `write=True` (Python) or `{ write: true }` (Node) to save it.

```python
project.add_attribute("Order", "note:string", write=True)
```

The libraries read and query records but do not write them; use the [command line](cli.md). A project made from text (`from_text`, `fromText`) has no folder, so it cannot query records or run questions. `find("client")` lists the [terms](schema.md#find-a-term) some words are about. Queries also take [`sort` and `limit`](query.md#sort-and-limit). [Totals](query.md#totals) are `query_totals` in Python and Rust, and `queryTotals` in Node.

The Python and Node packages also install the `lattice` command.
