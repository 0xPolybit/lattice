# 08 · Validation and evaluation

> **Status:** draft v0.2 (2026-11-28) · decisions: [ADR-008](14-decision-records.md), [ADR-009](14-decision-records.md), [ADR-019](14-decision-records.md) · blueprint only

Validation decides whether a change may be published. Evaluation decides whether the system is good enough, and whether it stays that way. Both are deterministic wherever they can be.

## 8.1 Deterministic validators

These run on every write batch and on every release, and they work offline.

- RDF syntax, IRI validity, and datatype lexical checks.
- Shape syntax, checked separately from data conformance.
- SHACL Core, over the focus nodes affected by a write batch. It runs incrementally on each batch. Before a release, a full check runs over the impacted partitions, which is necessary whenever a shape targets arbitrary paths.
- Functional slots, checked over interval intersections, so that two accepted values in one slot cannot overlap silently.
- Key uniqueness within each declared scope.
- No cycles in supersession chains.
- OWL 2 RL consistency: the materialized closure is checked for members of `owl:Nothing`, for disjointness violations, and for functional-property clashes within overlapping valid time.
- Import closure: no cycles, no layer violations, no dangling references, no use of deprecated terms, and valid SSSOM rows.
- Provenance: every evidence record resolves, and access labels are present.
- Computation limits. A rule or dataset that exceeds its limit is rejected, with a diagnostic that names the offending scope.

A successful check establishes consistency under the declared profile. It does not establish consistency under any larger profile.

## 8.2 Reasoning

- **OWL 2 RL** is implemented as Datalog materialization. The RL rule set is finite and published by W3C. The candidate Datalog engine is `ascent` (MIT, crate 0.8.1, source at `github.com/s-arash/ascent`, both checked 2026-11-28). A custom engine over the same rules is the alternative. Phase 0 chooses between them.
- **SHACL** uses one of two engines. The first candidate is `rudof` (Apache-2.0 or MIT, crate 0.1.12, checked). It is early-stage, so it must be tested against Lattice's own shapes before it is pinned. The fallback is a validator for the SHACL Core subset that Lattice uses.
- **Full DL reasoning is not in the core** ([ADR-008](14-decision-records.md)). Axioms beyond the RL profile pass through unreasoned, and an export lets an external reasoner check them. If a customer needs DL reasoning, a sidecar can be offered. Openllet's license text refers to AGPL-3.0 terms, so Openllet may not be bundled, and users must install it separately after legal review. HermiT's license has not been checked yet.

S6 shows the practical value of small OWL models with SHACL, rather than maximal expressivity [S6]. Lattice follows that lesson.

## 8.3 Competency-question tests

A competency question (CQ) is a question the network must answer correctly. Each module has its CQ file, `tests/*.cq.yaml`:

```yaml
- id: CQ-legal-007
  question: "Which active contracts renew in the next 90 days, with their owner?"
  sparql: "tests/cq007.rq"              # or an LQ JSON query
  as_of: {valid: "2026-12-01"}
  expect: {kind: rows_superset, rows: [["acme:id/contract/01JDZ5…", "acme:id/person/01J…"]]}
  tags: [supersession, temporal]
```

The expectation kinds are `ask_true`, `ask_false`, `rows_equal`, `rows_superset`, `count_between`, `answerable`, and `unanswerable`. The last two follow S1's `check_answerable` idea [S1].

The CQ suite covers current values, absence within declared coverage, complete sets, negation, supersession, cross-module joins, and historical answers. Every change proposal runs the suite against a frozen fixture snapshot. Production runs it nightly. A proposal that turns a passing CQ into a failing one is breaking, by definition.

The fixtures also include adversarial cases:

- edits and deletions arriving in a different order;
- duplicate pages;
- a replayed cutover between schemas;
- an expired reviewer lease;
- quoted commands;
- OCR date confusions;
- reused identifiers.

Structural tasks follow S6's categories (completeness, negation, supersession) [S6]. Lifecycle tasks follow S4's and S5's categories [S4][S5]. Raw-text baselines are included for questions that need verbatim evidence, following S7 [S7]. Every benchmark run records whether the retrieval it plans to use actually ran. A configuration failure can otherwise look like a quality difference. This check is Lattice's own design requirement; the papers do not state it.

## 8.4 LLM as judge

Judges are used only where deterministic checks cannot decide: whether an extraction is faithful to its span, and the quality of an answer to an open question. They follow these rules.

- A judge must agree with a human-labelled set before it is used. The entry bar is a Cohen's κ of at least 0.7. For quality tracking in production, the target is agreement of at least 0.90 with adjudicated gold labels.
- The judge model is pinned. Where possible it comes from a different model family than the extractor.
- Transcripts are immutable, so that grades can be recomputed.
- Ground truth comes from primary sources, never from the graph under test.
- The check that the retrieval tool actually fired is mandatory for every agent evaluation.

S4's own limitations matter here. All of its verdicts came from LLM judges, and the planned human-labelled slice of 100 verdicts "has not yet been run" [S4]. No absolute accuracy claim may rely on judge output alone.

## 8.5 Benchmark suites

| Suite | Content | Primary metrics |
|---|---|---|
| **LX-Extract** | About 2,000 annotated chunks across chat, PDF, tickets, wiki, and code. Synthetic company data plus licensed public data. | Assertion precision, recall, and F1 (exact and relaxed-object); grounding rate; temporal normalization accuracy; cost per 1,000 chunks; span precision and recall |
| **LX-Resolve** | Gold entity clusters over the same corpus | B³ precision and recall; pairwise F1; false-merge and false-split counts |
| **LX-Induce** | A corpus generated from a hidden gold ontology, with 20% of its terms withheld | Precision and recall of induced terms against the withheld terms; placement accuracy (the correct parent); reviewer acceptance rate |
| **LX-Lifecycle** | Questions on supersession, negation, complete sets, event-time validity, knowledge updates, and verbatim recall | Accuracy per category; confabulation rate; abstention rate; citation entailment; current-versus-stale answer error |
| **LX-Calib** | Held-out reviewed assertions | Expected calibration error; Brier score; sampled error of auto-accepted facts |
| **External** | LongMemEval and LOCOMO, for comparability with agent-memory work | As published. Licenses are checked before redistribution. |
| **Perf** | Load, two-hop queries, time travel, the CQ suite, and incremental SHACL | Throughput; p50, p95, and p99 latency; resident memory; all on recorded hardware |

Operational metrics are also tracked: source latency, scan throughput, bytes retained per claim, reviewer minutes per accepted change, drift false alerts per connector-week, and time to recover from a crash.

## 8.6 Splits and statistics

- Splits are by organization and by time. Gold answers and prompt examples never cross between splits.
- Results are stratified by source family, risk, term rarity, time precision, and visibility. Distributions are reported for each slice before anything is aggregated.
- Differences use paired uncertainty intervals, with a cluster bootstrap over source families.
- Frozen fixtures separate what sources assert from what policy accepts. A fixture that mixes the two cannot show whether the extractor or the policy is at fault.

## 8.7 Baselines

Every retrieval result is compared against the following, at matched retrieval and generation budgets:

- raw-text BM25 retrieval, and raw-text vector retrieval, over the same chunks;
- graph-only retrieval;
- answers with no ontology at all;
- deterministic extraction, schema-conditioned extraction, and schema-free extraction.

Baselines are mandatory because S7 shows that graph memory can lose to a flat baseline [S7]. A graph path that cannot beat its own raw-text baseline does not become the default. Top-line numbers from different papers are not comparable unless the corpus, the model, the retrieval budget, and the scoring all match.

## 8.8 Results to date

The sources provide evidence for some of these claims and none for others. Lattice treats them as follows.

- Lifecycle and temporal mechanisms rest on reasonable evidence: S4's ablation, and S5's append-only comparison (an indirect comparison across systems) [S4][S5].
- Structured-question results rest on one paper, S6, using one corpus of 835 typed records. Its baselines were mem0 and two others. Its own relevance numbers were roughly equal to the vector baseline's [S6].
- Schema induction rests on no source at all. None of the seven papers measures it, so it is treated as experimental until LX-Induce exists [S4][S5][S6][S7][S8][S9][S10].
