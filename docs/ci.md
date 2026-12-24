# Check changes in CI

A pull request can change definitions, records, or both. These commands exit non-zero when something is wrong, so any CI system can run them.

| Command | Catches |
|---|---|
| `lattice check` | A broken ontology |
| `lattice check-data` | Records that break it |
| `lattice test` | Changed answers |
| `lattice diff --fail-on breaking old.yaml ontology.yaml` | Breaking changes to definitions |

## A GitHub Actions job

This assumes the project is at the top of the repository.

```yaml
name: Ontology
on: pull_request

jobs:
  lattice:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0
      - run: cargo install --git https://github.com/0xPolybit/lattice.git --locked
      - run: lattice check
      - run: lattice check-data
      - run: lattice test --question-numbers
      - name: Compare with the base branch
        run: |
          git show "origin/${{ github.base_ref }}:ontology.yaml" > "$RUNNER_TEMP/old.yaml"
          lattice diff --fail-on breaking "$RUNNER_TEMP/old.yaml" ontology.yaml
```

If the ontology has [imports](sharing.md), the old copy cannot resolve them from a temporary folder. Check out the base branch into a second folder and compare the two `ontology.yaml` files.

## What counts as breaking

| Change | Class |
|---|---|
| Add a class, an optional attribute or relation, or a metric | additive |
| Change a description, synonym, example, owner, or review | cosmetic |
| Remove or rename anything | breaking |
| Add a required attribute or relation, or make one required | breaking |
| Change a type, tighten a limit or pattern, or change a relation's target | breaking |
| Change a relation from many to one | breaking |
| Change what a metric works out | breaking |

For shared ontologies, a breaking change needs a new major version, an additive one a minor version, and a cosmetic one a patch version.

## Impact report

The repository includes `scripts/ontology_impact.py`, which compares two copies of a project and reports which questions changed. It needs Python.

```sh
python scripts/ontology_impact.py --binary "$(which lattice)" \
  --base base/shop --candidate proposed/shop --json impact.json
```

Each folder needs `ontology.yaml`, its records, and `competency-questions.json`. The report:

- counts schema changes and says whether the lock or question file changed
- validates both sets of records
- runs the **base** questions against both copies, so editing an expected answer cannot hide a change
- runs the new questions against the new copy

Add `--markdown "$GITHUB_STEP_SUMMARY"` to show it on the run page. The report names failing questions by number only. To see values, run it locally with `--details`, and keep that file private if the records are real.

It exits 1 when a check fails and 2 when it cannot run.

## Try it on the shop

From a clone of the repository, in a Unix shell:

```sh
cp -r examples/shop /tmp/proposed
cd /tmp/proposed
lattice add record Order ord-101 --attrs '{"status":"pending"}'
lattice check-data   # passes: pending is an allowed status
lattice test         # fails: ord-101 now looks unpaid
```

## Next

[Export the ontology](export.md) for the other tools your team uses.
