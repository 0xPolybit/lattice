# 16 · Shop tutorial

> **Status:** verified 2026-11-29 on Windows 11, with the command and the bindings built from this repository. Every output below was copied from those runs. Messages show paths with `\` on Windows and with `/` on macOS and Linux.

This tutorial takes you from nothing to a checked, changed, compared, and exported design of a small shop. Then it reads the same design from Python and from Node. It covers the design commands of Phase 0: `init`, `check`, `show`, `add`, `diff`, `export`, and the two bindings. It does not cover Phase 1 record commands; JSONL writes, `check-data`, CSV/JSON import, query, and forget are implemented and documented in [05 · Data and storage](05-data-and-storage.md).

The owner chose AI proxy walkthroughs in place of this phase's planned human tutorial check. The CLI walkthrough and its limits are recorded in [the Phase 1 proxy report](phase1-ai-proxy-evaluation.md). No human completion time is claimed. To share a model as an installed npm or PyPI package, see [21 · Packages and team sharing](21-packages.md). For optional consistency or entailment checks with an external tool after `lattice export owl`, see [22 · External reasoner workflow](22-external-reasoner.md); Lattice does not embed or invoke a reasoner.

## 1 · Install

The packages are not published yet, so install them from a clone of the repository. The commands are for bash. On macOS and Linux, use your terminal; on Windows, use Git Bash.

You need the Rust toolchain, which [rustup](https://rustup.rs) installs. The Python and Node packages compile the Rust core when you install them from a clone, so they need it too. On Windows, those builds also need the MSVC build tools. [10 · Install and distribution](10-install-and-distribution.md) has the details.

Install the command with cargo, from the root of the repository:

```bash
cargo install --path crates/lattice-ontology --locked
lattice --version
```

```text
lattice 0.1.0
```

If you use Python, install the package from the root of the repository:

```bash
pip install ./bindings/python
python -m lattice_ontology --version
```

If you use Node, build the native module once, in the repository. Git ignores that module, so a fresh clone has to build it before the package can load:

```bash
cd bindings/node
npm ci
npm run build
cd ../..
```

Then install the package into your project folder:

```bash
npm install /path/to/lattice/bindings/node
npx lattice --version
```

The bindings call the same Rust core as the command, so they give the same results.

## 2 · Create the project

```bash
lattice init shop --template shop
cd shop
lattice check
```

`init` prints:

```text
Created shop/ from the shop template.
Next: cd shop, then run `lattice check`.
```

`check` prints:

```text
.\ontology.yaml: 0 errors, 0 warnings, 0 hints
```

The folder holds `ontology.yaml`, which is the design, and a `.gitignore`. It also holds `lattice.toml`, a placeholder for project settings that starts as comments. Phase 0 does not read that file, and nothing in this tutorial depends on it. The `data/` folder holds Phase 1 JSONL record logs; the Phase 0 steps in this tutorial leave it empty. `init` puts a placeholder file, `.gitkeep`, in it so that git keeps the folder.

## 3 · Read the design

`show` prints the whole design, and `show` with a class name prints that class:

```bash
lattice show Order
```

```text
Order
  A purchase made by one customer.
  attributes
    placed_at  datetime     required
    status     OrderStatus  required
  relations
    customer  -> Customer  exactly one
    items     -> Product   zero or more
```

## 4 · Add a class, an attribute, and a relation

Keep a copy of the current file, so you can compare against it in step 6:

```bash
cp ontology.yaml ../ontology-before.yaml
lattice add class Refund
lattice add attr Refund reason:string:required
lattice add rel Refund order:Order:one:required
```

```text
Added class Refund to ontology.yaml.
Added attribute reason to Refund in ontology.yaml.
Added relation order to Refund in ontology.yaml.
```

Run `lattice check`:

```text
warning[LAT-W002]: class 'Refund' has no description
  --> .\ontology.yaml:32:3
   |
32 |   Refund:
   |   ^^^^^^
help: add a one-line description; exports and drafts use it

.\ontology.yaml: 0 errors, 1 warning, 0 hints
```

A warning does not stop a check. Do what the hint asks: open `ontology.yaml` and add this line under `Refund:`, indented by four spaces:

```yaml
    description: A request to return part of an order.
```

Run `lattice check` again. It reports `0 errors, 0 warnings, 0 hints`.

## 5 · Make a mistake

`add` refuses a change that would break the design. Try to point a relation at a class that does not exist:

```bash
lattice add rel Refund customer:Custmer:one
```

```text
lattice: there is no class named 'Custmer' to point the relation at
help: did you mean 'Customer'?
The file was not changed.
```

The command exits with code 2 and leaves the file as it was.

A mistake made by hand is reported by `check`. Suppose you type `Custmer` in the `customer` relation of `Order`:

```text
error[LAT-E002]: relation 'customer' on class 'Order' points to 'Custmer', which is not a class
  --> .\ontology.yaml:30:22
   |
30 |       customer: {to: Custmer, required: true}   # exactly one customer
   |                      ^^^^^^^
help: did you mean 'Customer'?

.\ontology.yaml: 1 error, 0 warnings, 0 hints
```

An error makes `check` exit with code 1. Correct the name and check again.

## 6 · Compare two versions

`diff` compares an older design with a newer one. It classifies each change as breaking, additive, or cosmetic:

```bash
lattice diff ../ontology-before.yaml ontology.yaml
```

```text
additive  Refund  class added
1 change: 0 breaking, 1 additive, 0 cosmetic
```

Now make a breaking change: remove the value `cancelled` from `OrderStatus`. Make it in a copy, so the file you are using stays as it is. Copy the file, then open the copy:

```bash
cp ontology.yaml ../ontology-breaking.yaml
```

In `../ontology-breaking.yaml`, change `values: [pending, paid, shipped, cancelled]` to `values: [pending, paid, shipped]`. Then compare the two versions:

```bash
lattice diff ../ontology-before.yaml ../ontology-breaking.yaml
```

```text
breaking  OrderStatus  value removed: cancelled
additive  Refund       class added
2 changes: 1 breaking, 1 additive, 0 cosmetic
```

With `--fail-on breaking`, `diff` exits with code 1 when it finds a breaking change. A build can use that to refuse one:

```bash
lattice diff --fail-on breaking ../ontology-before.yaml ../ontology-breaking.yaml
```

## 7 · Export

`export` writes the design in a format that other tools read, to standard output. The formats are `owl`, `shacl`, `jsonschema`, `python`, `typescript`, `markdown`, and `linkml`:

```bash
lattice export owl > shop.ttl
lattice export python > shop_models.py
lattice export typescript > shop.ts
```

The start of the Python export:

```python
"Models for the shop design, version 0.1.0, written by lattice export python."

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime
from decimal import Decimal
from enum import Enum


class OrderStatus(str, Enum):
    pending = "pending"
```

A design that a format cannot express is refused. The command prints the reason and a fix, writes nothing to standard output, and exits with code 1. The OWL export can be loaded into Protégé or another external tool by the user; [22](22-external-reasoner.md) documents that optional workflow and what the projection omits.

## 8 · Use the design from Python and Node

Python:

```python
from lattice_ontology import Project

project = Project.open("shop")   # a folder with ontology.yaml, or the file itself
print(project.classes())
print(project.show_class("Refund"))
turtle = project.export("owl")   # the same text that lattice export owl writes
```

```text
['Customer', 'Product', 'Order', 'Refund']
Refund
  A request to return part of an order.
  attributes
    reason  string  required
  relations
    order  -> Order  exactly one

```

The methods `add_class`, `add_attribute`, and `add_relation` return the new text. They change the file only when you pass `write=True`.

Node:

```js
const { Project } = require('lattice-ontology');

const project = Project.open('shop');   // a folder with ontology.yaml, or the file itself
console.log(project.classes());
console.log(project.showClass('Refund'));
```

```text
[ 'Customer', 'Product', 'Order', 'Refund' ]
Refund
  A request to return part of an order.
  attributes
    reason  string  required
  relations
    order  -> Order  exactly one

```

Both snippets run from the folder that holds `shop`. Each prints a blank line after the design, because `print` and `console.log` add one.

## 9 · Limits in Phase 0

- The packages are not published. Install them from the repository, as in step 1. The Node package needs its build step first.
- `lattice fmt` refuses a file that has comments, because it cannot keep them yet. The shop template has comments, so `fmt` refuses it. Use the other commands on it.
- `lattice.toml` is not read yet. The commands read only `ontology.yaml`.
- Record commands are part of Phase 1, not this Phase 0 tutorial. JSONL writes, `check-data`, CSV/JSON import, query, and forget are implemented. [05 · Data and storage](05-data-and-storage.md) documents their behavior. Query examples in [12 · Examples](12-examples.md) are illustrative.
