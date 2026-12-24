# lattice-ontology for Python

The Python library for Lattice. It reads, checks, queries, changes, and exports an ontology design written in plain YAML. It is a thin layer over the Rust core, so each call gives what the `lattice` command gives.

```python
import lattice_ontology as lattice

project = lattice.Project.open("examples/shop")  # a folder, through its ontology.yaml, or a file
project.is_valid()                               # True when the design has no errors
project.classes()                                # ["Customer", "Product", "Order"]
project.class_info("Order")                      # the class, with the members it inherits
project.query_records("Order", filters=["status=pending"], follow=["customer"])
print(project.export("owl"))                     # owl, shacl, jsonschema, python, typescript, markdown, linkml, ossie
project.add_attribute("Order", "total:decimal:required", write=True)  # changes ontology.yaml
```

A design with errors refuses the operations with `ValidationError`, whose `diagnostics` attribute lists each finding with its code, line, column, and hint. A valid design that a format cannot express refuses `export` with `ExportError`, whose `diagnostics` attribute lists each problem in the same way. Any other refusal raises `LatticeError`. A file that cannot be read or written raises `OSError`, or the subclass that Python uses for the failure, such as `FileNotFoundError`.

The package also installs the `lattice` command, with the same commands and exit codes as the Rust binary, so `lattice check` and `lattice export owl` work after `pip install`. `python -m lattice_ontology` runs the same command, and `run_cli` runs it in the current process. The output goes to `sys.stdout` and `sys.stderr`, so a redirect or a capture sees it in order, and `run_cli` returns the exit code. A closed output stream makes the exit code 2.

`Project.from_text` checks text that is already in memory. Its `add_*` methods return the new text unless `write=True` is given, which changes the file as the command does. A number written as a whole number is an `int`, and any other number is a `Decimal`, so no digit is lost.

Record queries are available on a `Project.open` instance. Filters use `field=value`, `field~text`, or comparisons such as `age>=18`; `follow` includes one level of related records, and `as_of` takes an RFC 3339 timestamp. Decimal record values are returned as `decimal.Decimal`.

`run_questions()` runs the competency questions in `competency-questions.json` beside the design, as `lattice test` does, and returns a dictionary with `passed` and `questions`. Each question has its `number` from 1, `question`, `passed`, and the `expected` and `actual` rows. It needs a design opened from a file or folder; `Project.from_text` has no question file to read.

## Build and test

From the repository root:

```sh
pip install ./bindings/python                          # builds the Rust core with maturin
pip install -r bindings/python/requirements-test.txt   # pySHACL and rdflib, for the exchange tests
python -m unittest discover -s bindings/python/tests
```

The tests read the golden files of the Rust crate, so they need a checkout of the repository.
