# Phase 2 · Drafting evaluation protocol

> **Status:** protocol only · no domains or results selected yet · written before the evaluation runs

This protocol compares Lattice's heuristic and model-assisted drafts with independent designs made by people. It measures whether a draft names the concepts in its source documents, whether its evidence supports those proposals, and how much review the draft needs. It does not treat exact quote matching as proof that a proposal is true.

## Domain and source selection

The owner selects three domains. For each domain, keep a fixed source set and record its origin, date, file list, and SHA-256 hashes. Use documents that may be evaluated and, if a hosted provider is selected, shared with that provider after the normal per-run consent. Do not include private or personal data in a hosted run.

Before generating any draft, a domain expert writes and checks a gold `ontology.yaml` from the source set. The gold author must not see model or heuristic output. A separate person then creates a first design from the same sources without seeing the gold or draft outputs. Keep both files and their authorship dates outside the model's input folder.

For each domain, run these conditions on the same frozen source files:

1. **Heuristic:** `lattice draft --provider none --min-support 1`.
2. **Model:** the selected provider and model, with the same sources and `--min-support 1`.
3. **First human design:** the independently authored design, checked with `lattice check`.

Use fresh project directories for each run. Ingest only the selected source directory, not the project root. The fixed support threshold avoids the default changing with the number of documents. Record the Lattice commit, prompt version, provider, model identifier and version when available, endpoint host (never credentials), support threshold, run date, and whether a hosted call was made.

## Scoring

Score classes, attributes, and relations separately. Normalize case and separators only. A class matches its gold name or a synonym recorded in the gold before scoring. An attribute is identified by its class and name. A relation is identified by its source class, relation name, and target class. Do not count an attribute with the wrong owner or a relation with the wrong target as a match. Record disagreements and the reason for each.

For each construct type and each condition, report true positives, false positives, false negatives, precision, recall, and F1. Report the three domains separately and also show their unweighted mean; do not pool all constructs into one micro-average. Report type, required/optional, uniqueness, and relation cardinality correctness separately from construct-name precision and recall.

Review every emitted proposal and label its evidence as:

- **Exact:** the quote is an exact, single-line source excerpt. The automated draft and review checks should enforce this.
- **Supports:** the quote gives enough context to support the proposed construct.
- **Unclear** or **unsupported:** the quote is present but does not establish the proposal.

Report textual grounding failures separately from semantic support failures. The first should be zero for accepted proposals; a quote can still be irrelevant or misleading. Include automatically rejected proposals and their reasons as a separate count.

For the manual review, record each proposal as accepted unchanged, edited then accepted, or rejected. Measure review time from the first proposal prompt to the final confirmation, excluding setup and source reading. Report total minutes, minutes per accepted item, and the three decision counts. A reviewer must not see which provider produced a proposal until decisions are recorded.

The human first design is an independent condition, not the gold itself. Score it against the gold with the same construct matching rules. Report its author time and any differences from the gold.

## Report contents

For each domain, publish:

- source-set identifier, dates, file count, and hashes (omit source text when it cannot be shared);
- the gold ontology and the human-first design, when publication rights allow;
- Lattice commit, prompt version, provider/model details, support threshold, run date, and cache status;
- per-construct confusion counts, precision, recall, F1, and schema-field correctness;
- exact-grounding, semantic-support, and automatic-rejection counts;
- accepted, edited, and rejected proposal counts and review time;
- failures, exclusions, and a short explanation of ambiguous matches.

When the provider exposes token usage or cost, include it. Do not estimate missing usage. If a condition was not run or a measure could not be collected, label it **not measured**. Do not claim results until the fixed runs and reviews are complete.

## Still needed before execution

- The owner selects the three domains and approves the source sets.
- Each domain needs a checked, independently authored gold ontology and a separate human-first design.
- The owner selects any model/provider used for the model condition and approves hosted use when applicable.
- A reviewer records proposal decisions and review time for each draft.

The execution script belongs in `scripts/`, not in the CLI. It should consume the selected fixed datasets, run the conditions in fresh temporary projects, and write machine-readable counts plus a report. It must not invent domain data or present unmeasured fields as zero.
