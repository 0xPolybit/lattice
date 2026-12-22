# 12 · Examples

These stories were written before the features, to show the intended experience. Not every command or API in them exists: `pip install lattice-ontology` does not work yet, for example. For examples that run, see the [shop tutorial](16-shop-tutorial.md) and [`examples/`](../examples/).

The runnable examples used by the local and CI competency checks are [`examples/shop/`](../examples/shop/) and [`examples/clinic/`](../examples/clinic/). The clinic contains only fictional appointment-scheduling data, with no medical details. The package-sharing fixtures in [`examples/package-share/`](../examples/package-share/) show installed npm and PyPI ontology packages, a committed format 3 lock, and synthetic records checked by `scripts/test_packages.py` ([21](21-packages.md)). That runner's three-clone check is an automated local simulation, not a human team study or registry publication. For optional entailment checks with an external tool after `lattice export owl`, see [22 · External reasoner workflow](22-external-reasoner.md); Lattice does not embed or invoke a reasoner.

These four stories show the intended experience. Each one is written as a user would try it.

## 1 · Design a shop model in five minutes

A developer needs a model for an online shop, to guide an assistant and to type their data.

```bash
pip install lattice-ontology
lattice init shop --template shop
cd shop
lattice check
```

```text
✔ shop 0.1.0: 3 classes, 1 enum, 2 relations. No problems found.
```

Add a class without opening the file:

```bash
lattice add class Invoice
lattice add attr Invoice number:string:required:unique
lattice add rel Invoice order:Order:one:required
lattice check
```

Now make a typo on purpose:

```bash
lattice add rel Invoice customer:Custmer:one
lattice check
```

```text
error[LAT-E002]: relation 'customer' on class 'Invoice' points to 'Custmer', which is not a class.
  --> ontology.yaml:41:14
help: did you mean 'Customer'?
```

Fix the name in `ontology.yaml`, and `lattice check` passes again. Then use the model from Python:

```python
import lattice_ontology as lattice

project = lattice.Project.open(".")
project.add("Customer", id="cust-001", name="Ada Lovelace", email="ada@example.org")
print(project.query("Customer", where={"name": "Ada Lovelace"}))
```

Every record lands in `data/customer.jsonl`, as one line of JSON, which git can show as a plain change.

## 2 · Draft a first ontology from a folder of policies

A human-resources lead has forty policy documents and no model of them. The documents stay on their laptop, so a local model is used.

```bash
lattice init policy-kb
cd policy-kb
cp -r ~/Documents/hr-policies ./policies
lattice ingest ./policies --as documents
lattice draft --from .lattice/ingest/documents.jsonl --provider ollama --model qwen2.5:7b
lattice review draft/
lattice check
```

The draft folder contains a proposal, with the number of documents behind each item:

```yaml
# draft/ontology.yaml · proposed by `lattice draft` · see draft/report.md
classes:
  LeaveRequest:              # support: 4 documents
    attributes:
      start_date: {type: date, required: true}     # support: 3
      days:       {type: decimal}                  # support: 2
  Employee:                  # support: 6
    synonyms: [staff member, worker]
relations:
  LeaveRequest.requested_by: {to: Employee, required: true}   # support: 4
```

The review displays evidence and asks about each eligible item:

```text
class LeaveRequest — supported by 4 document(s)
  policies/leave.md:3  "Requests for leave must be submitted at least ten days in advance."
Choose [a]ccept, [r]eject, or [q]uit: a
```

Lattice checks each accepted item as it is added to a working copy, then asks for confirmation before writing `ontology.yaml`. Run `lattice check` afterward to review the complete project. The draft report names the provider and prompt version, so the draft can be reproduced later.

## 3 · Build on a shared local ontology

A team keeps a small shared human-resources ontology beside its project and extends it. The example files are fictional.

```text
workspace/
├── shared/ontology.yaml
└── my-hr/ontology.yaml
```

`shared/ontology.yaml` defines the class that the project extends:

```yaml
name: shared-hr
version: 1.0.0
classes:
  Employee:
    attributes:
      name: {type: string, required: true}
```

The team's `ontology.yaml` now depends on it:

```yaml
name: my-hr
version: 0.1.0
namespace: https://example.org/my-hr#
imports:
  - path: ../shared/ontology.yaml

classes:
  Contractor:
    is_a: Employee
    attributes:
      agency: {type: string, required: true}
```

```bash
lattice lock my-hr/ontology.yaml   # record the shared ontology's content hash
lattice check my-hr/ontology.yaml  # check the import and the new class
```

The committed `ontology.lock.json` makes a later change to the shared file visible: `lattice check` refuses the stale lock until the team runs `lattice lock` to accept the new content.

## 4 · Fail the build on a breaking change

A maintainer removes an optional field and makes a relation required. The continuous-integration job should stop the release.

```bash
git show origin/main:ontology.yaml > old.yaml
lattice diff old.yaml ontology.yaml --fail-on breaking
```

```text
BREAKING  Order.customer: now required (was optional)
ADDITIVE  Customer.phone: new optional string
1 breaking change. Suggested version: 1.0.0 (currently 0.1.0).
exit code 1
```

The job fails, and the release waits for a major version bump. Adding the `old.yaml` step to a continuous-integration pipeline is one extra line, and the same command works in any CI system.
