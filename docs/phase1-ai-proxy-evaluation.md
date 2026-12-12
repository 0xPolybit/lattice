# Phase 1 · AI proxy walkthroughs

> **Status:** completed 2026-12-12 · AI proxy only · no human completion time measured

The owner chose AI evaluations as proxies for the tutorial and draft-review checks. This report records one AI-guided walkthrough and the commands exercised locally with Lattice `0.1.0` on Windows 11, using core commit `c0a8cc8`. It does not represent independent participants, and the elapsed work is not a human-time estimate.

## Shop tutorial

I read the shop tutorial as a first-use guide, then exercised its CLI path in a fresh temporary project with the local release binary:

1. Initialize the shop template and run `lattice check`.
2. Inspect `Order` and its required single Customer relation.
3. Add `Refund`, a required `reason` attribute, and a required one-valued relation to `Order`.
4. Try a misspelled target (`Custmer`), then compare the changed schema and export Markdown.

All valid commands succeeded. The invalid target exited 2, suggested `Customer`, and left the ontology unchanged. The diff showed the additive class, and the export contained `Refund`.

**AI proxy observations:** the tutorial uses copyable commands, shows expected output, and explains how to fix an error. The relation `many`/`required` combinations still require reading the schema guide, as the four earlier AI first-use runs also observed. The walkthrough used an already-built local CLI; it did not time Rust setup or exercise fresh Python/Node package installs. No claim is made that a person completes the full tutorial in under ten minutes.

## Draft-review flow

In a separate temporary project, I ingested the synthetic product-catalog source set, ran the offline draft with `--min-support 2`, and reviewed it with `lattice review draft/ --accept-all`. The command displayed the proposals and evidence, requested final confirmation, wrote the accepted changes only after `y`, and the resulting schema passed `lattice check`.

**AI proxy observations:** `a`/`r`/`q`, proposal support, evidence locations, full change descriptions, and the final confirmation are understandable from the prompt and [drafting guide](08-ai-drafting.md). The check validates syntax and constraints; it does not make the drafted schema semantically complete. In the three-domain run, the heuristic found all expected names but missed most types, required flags, uniqueness, and relation cardinalities. `--accept-all` is therefore appropriate only for this disposable flow check, not as a recommended way to approve real drafts.

## Conclusion

The tested CLI path is coherent and gives useful correction guidance. The proxy surfaced two concepts that deserve attention in human evaluation: relation cardinality is a schema-guide lookup, and reviewers must distinguish a valid schema from a complete domain model. This is qualitative AI feedback, not a usability result. Human review decisions and completion times remain **not measured**.
