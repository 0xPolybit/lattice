# 35 · Ontology impact reports

A change can pass schema and record validation while returning a different answer. The impact report compares two copies of a project and shows whether its previous questions still pass. The [shop pull request workflow](../.github/workflows/ontology-impact.yml) puts the Markdown report on the GitHub Actions run summary and uploads the versioned JSON report.

Use the same Lattice binary for both revisions. Supply two project directories, each with an `ontology.yaml`, its records and a `competency-questions.json`. Prepare any pinned dependencies as you would before running `lattice check`. The report does not fetch dependencies.

```sh
python scripts/ontology_impact.py --binary path/to/lattice --base base/shop --candidate proposed/shop --json impact.json
```

The report shows schema change counts, whether the lock or question file changed, and whether both sets of records validate. It runs the base questions against both copies and runs the candidate questions against candidate records. The two runs of the base suite share the same queries and expectations while each project uses its own records. This catches changes to data as well as to definitions. Updating an expectation can make the candidate suite pass while the base suite still reports a change. Review intentional compatibility changes explicitly.

The shared report identifies failing questions by their one-based position in the relevant fixture. For exact expected and actual values, rerun locally with `--json impact-private.json --details`. That file contains raw command output. Keep it private when working with real records. The Markdown report always contains only check results, counts and question numbers where available.

The script exits 1 if any check fails and 2 if it cannot run the report or write the requested outputs. A failing check still produces the summary. If a question file or query cannot run, use the detailed report to diagnose the underlying error. A failing baseline makes the report fail because it cannot establish a passing comparison.

For another repository, copy the workflow and script, point the workflow at both copies of your project, and use an installed Lattice binary with `test --question-numbers`. Adapt the path filters to include shared ontology files and dependencies. The example workflow builds Lattice from the proposed revision and runs with read-only repository permissions.
