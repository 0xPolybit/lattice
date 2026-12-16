# Acme HR consumer fixture

A fictional consumer project that imports `acme-people-ontology` (pypi) directly and
`acme-workforce-ontology` (npm), which in turn depends on the Python package. Imported terms use
plain names: `Party`, `Person`, `Organization`, `PartyKind`, and `Employment` are available
without a package prefix.

`ontology.lock.json` is the committed format 3 lock for both package entries. The `data/` logs
contain synthetic records for `check-data`, `query`, `diff`, and `export` examples. Install the
packages locally with your normal Python and npm tools, point `LATTICE_PYTHON` at the Python
environment if needed, and run:

```sh
lattice pkg check
lattice check-data
lattice export markdown
```

The offline verification runner builds local package snapshots, installs them without a registry,
and simulates three independent clones in temporary directories:

```sh
python scripts/test_packages.py
```
