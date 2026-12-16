# acme-workforce-ontology

A fictional npm package that shares the Acme employment ontology. Its `package.json` declares
the package name, exact version `0.4.0`, and the relative `lattice` ontology path
`ontology/ontology.yaml`.

The package's dependency on `acme-people-ontology` is declared in `ontology/ontology.yaml` with
the package form:

```yaml
imports:
  - package: acme-people-ontology
    ecosystem: pypi
    version: "^1.2.0"
```

Lattice does not read npm `dependencies` or Python `requires-dist` fields for ontology
resolution. It resolves the flat installed environments: the npm package is under the consumer's
`node_modules`, and the Python package is installed in the selected Python environment.
