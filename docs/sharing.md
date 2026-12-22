# Reuse and share ontologies

An ontology can import definitions from another file, a Git commit, or an installed Python or npm package.

## Import a local file

`shared/ontology.yaml`:

```yaml
name: people
version: 1.0.0
classes:
  Person:
    description: A human being.
    attributes:
      name: {type: string, required: true}
```

`clinic/ontology.yaml`:

```yaml
name: clinic
version: 0.1.0
imports:
  - path: ../shared/ontology.yaml
classes:
  Patient:
    description: A person receiving care.
    is_a: Person
    attributes:
      born_on: {type: date, required: true}
```

```sh
cd clinic
lattice lock
lattice check
lattice show Patient
```

```text
Patient (child of Person)
  A person receiving care.
  attributes
    born_on  date  required
  inherited from Person
    attributes
      name  string  required
```

Use imported classes and enums by their plain names. Two sources cannot declare the same name.

## The lock file

`lattice lock` writes `ontology.lock.json` with a hash of everything imported. Commit it. If an imported file changes, `lattice check` fails until you review the change and run `lattice lock` again. To change an imported class, edit its own file.

## Import from Git

```yaml
imports:
  - git: https://example.org/team/shared.git
    rev: 0123456789abcdef0123456789abcdef01234567
    path: ontologies/customer.yaml
```

`rev` must be a full 40-character commit SHA, so an import never changes under you. Only `lattice lock` fetches; other commands use its cache in `.lattice/git`. Do not put credentials in the URL.

## Import a package

Install the package with your usual tool, then add it. The names below are the fictional packages in the repository's `examples/package-share` folder; they are not on PyPI or npm.

```sh
pip install ./examples/package-share/python-package
cd my-project
lattice pkg add acme-people-ontology --constraint "^1.2.0"
lattice pkg check
```

This adds to `ontology.yaml`:

```yaml
imports:
  - package: acme-people-ontology
    ecosystem: pypi
    version: "^1.2.0"
```

| Command | Does |
|---|---|
| `lattice pkg add <NAME>` | Adds the import and updates the lock. Pass `--ecosystem npm` or `pypi` if both have the name. |
| `lattice pkg check` | Verifies installed packages against the lock. Writes nothing. Use it in CI. |
| `lattice pkg update <NAME>` | Refreshes the lock after you upgrade the package |

To remove an import, delete it from `ontology.yaml` and run `lattice lock`.

Versions are exact (`2.1.0`) or caret ranges (`^2.1.0`, which allows later 2.x releases). Lattice reads installed files only: it never installs packages or runs their code. Set `LATTICE_PYTHON` to choose which Python environment it reads. npm packages are read from the project's `node_modules`.

## Publish your own package

A package holds `ontology.yaml`, an optional `mappings.yaml` beside it, and normal package metadata. The package's name and version must match the ones in `ontology.yaml`.

npm, in `package.json`:

```json
{
  "name": "acme-workforce-ontology",
  "version": "0.4.0",
  "lattice": "ontology/ontology.yaml"
}
```

Python, in `pyproject.toml`:

```toml
[project]
name = "acme-people-ontology"
version = "1.2.0"

[project.entry-points."lattice.ontology"]
ontology = "acme_people/ontology/ontology.yaml"

[tool.setuptools.package-data]
acme_people = ["ontology/*.yaml"]
```

Publish it with the ecosystem's own tools. A package may import other packages, but not local or Git files.

## Map terms between ontologies

`mappings.yaml`, beside `ontology.yaml`, records how two terms relate without changing either:

```yaml
mappings:
  - from: Patient
    to: Person
    match: narrow
    evidence: "Every patient is a person; not every person is a patient."
```

`match` is `exact`, `close`, `broad`, or `narrow`, and `evidence` is required.

## Next

[Check ontology changes on pull requests](ci.md).
