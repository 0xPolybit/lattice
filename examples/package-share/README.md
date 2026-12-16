# Package-sharing fixtures

These fictional fixtures show two installed ontology packages and a consumer project that
imports both ecosystems. They are read by `scripts/test_packages.py` for offline package-sharing
checks; no registry, publishing, or package code execution is involved. See
[docs/21-packages.md](../../docs/21-packages.md) for the user and team guide.

- `python-package/`: the pure-data Python package `acme-people-ontology` version `1.2.0`. Its
  static `lattice.ontology` entry point names `acme_people/ontology/ontology.yaml`, and the
  adjacent `mappings.yaml` is part of its digest.
- `npm-package/`: the npm package `acme-workforce-ontology` version `0.4.0`. Its `package.json`
  declares the `lattice` ontology path; its `ontology.yaml` imports the Python package by package
  name, ecosystem, and caret version. Lattice reads package dependencies from `ontology.yaml`,
  not from `package.json` dependency fields.
- `consumer/`: a fictional HR onboarding project that imports both packages with plain terms and
  a committed format 3 `ontology.lock.json`, plus synthetic JSONL records for `check-data`, query,
  diff, and export checks.

Generated wheels, tarballs, virtual environments, and `node_modules` are never committed. Run
`python scripts/test_packages.py` from the repository root to build and install local snapshots
into temporary directories and verify the shared locks offline.
