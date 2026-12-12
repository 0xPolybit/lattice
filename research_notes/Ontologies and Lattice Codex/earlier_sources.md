# Earlier research sources — independent reassessment

Researcher: Kimi K3.1 Pro, in the main thread. Checked 2026-12-10. Repositories were read but not run. All seven arXiv PDFs were downloaded and their method/evaluation/limitations sections inspected. Quantitative results below are **author-reported**, not independently reproduced.

## 1. NVIDIA Auto Ontology

Current README and architecture describe a database-centered semantic layer for agentic analytics. It generates terms, mappings, relationships, reviewed SQL metrics, lineage and certification states from catalogs, schemas, sampled values and query history; stores them in Postgres/pgvector; imports/exports Apache Ossie YAML; exposes read-only MCP tools; and answers through a bounded ReAct tool loop.

Important details: inferred semantic foreign keys are confirmed through value/join checks; expert edits are retained except documented join-default reselection; `check_answerable` estimates entity coverage before an agent answers; `run_sql`/`submit` validate names and retrieved tables; answers include SQL and steps. The current README lists a much broader connector set than the earlier blueprint recorded, so “database-only, eleven sources” is stale. It remains SQL/analytics-first, not a general document/chat ontology workbench.

Best lessons: expert certification as a real state, named reviewed calculations, answerability/abstention, data-confirmed inferred links, with/without-ontology accuracy and tool/token cost evaluation. Do not copy its multi-service trust surface or assume its leaderboard claims generalize to Lattice drafting.

Sources: https://raw.githubusercontent.com/NVIDIA/auto-ontology/main/README.md ; https://raw.githubusercontent.com/NVIDIA/auto-ontology/main/docs/architecture.md . License: Apache-2.0.

## 2. Ontexus (Ontology + Nexus)

Ontexus is a Palantir-inspired Python/FastAPI + React platform with two routes: curated pipeline mapping and one-shot LLM extraction. Its vocabulary is object/entity types, link types, logic rules and executable actions. It includes curated-data approval/versioning, link inference, rule/action draft-review-publish, a graph UI, an audit ReAct agent, action approvals and reconciliation of unknown side effects.

Best lessons: curated input before ontology mapping, draft-review-publish for actions, and never blindly replay an action whose outcome is unknown. Those belong to a later operational product, not Lattice's current read/design scope. Its default development credentials and broad fallback/service stack are not models for Lattice. License is PolyForm Noncommercial 1.0.0: ideas may inform the blueprint; do not copy code.

Source: https://raw.githubusercontent.com/jingw2/ontexus/master/README.md .

## 3. HelixDB Foundry

Helix Foundry connects databases, SaaS sources and documents, uses an ontology agent to draft types/links/rules and source mappings, then loads reviewed versions into HelixDB. It retains row/quote provenance and holds conflicting document values for review. Explorer compares loads; Analyst returns queries and cited sources.

The current project is much larger than the earlier summary: Go backend, Next.js site, MySQL/state and object storage, many connectors and agent workflows. The local single-user install has no sign-in and explicitly relies on loopback; telemetry is opt-out. This is a platform, not a small embeddable toolkit.

Best lessons: value-level evidence, conflict review instead of silent winner selection, current-version review, cited answers and clear destructive-operation warnings. Preserve Lattice's no-account/no-telemetry default rather than copying deployment shape.

Sources: https://raw.githubusercontent.com/HelixDB/helix-foundry/main/README.md ; https://raw.githubusercontent.com/HelixDB/helix-foundry/main/backend/README.md . License: Apache-2.0.

## 4. Seven papers: what they actually establish

All seven concern agent memory or knowledge integration, **not how developers author and govern ontologies**. They offer adjacent patterns and anti-patterns, not proof that Lattice needs an agent-memory platform.

### Fortunate Recall (2609.10413v1)

A 10+1 behavioral classification drives deterministic temporal decay, supersession, expiry and routing over LLM-extracted facts. The pre-registered ablation is crucial: generic lifecycle metadata carries the correctness advantage; the behavioral ontology improves calibration/confabulation and a localized contradiction case. Author-reported FR-Bank LifecycleBench pass is 76.9%. Human validation is absent; benchmark co-design, comparison tuning, abstention trade-offs and extraction fragility are disclosed.

Lattice lesson: deterministic lifecycle policy over model metadata; do not import the 10+1 taxonomy or claim typing inherently improves correctness.

### APEX-MEM (2604.14362v1)

A 35-class temporal event ontology, append-only property graph and multi-tool retrieval agent preserve evolving facts and resolve conflicts at query time. Facts include temporal intervals, confidence and evidence. GraphSQL is restricted to read-only whitelisted SELECT statements. Author reports 88.88% LOCOMO and 86.2% LongMemEval; limitations include extraction cost, propagated entity-resolution errors, model/tool dependence and noisy-document performance.

Lattice lesson: preserve evidence/history and make agent query access read-only. Do not treat reported QA accuracy as ontology-authoring quality.

### MOOSEDev (2608.13662v1)

Two small OWL ontologies (9 and 11 classes) plus SHACL type decisions/lessons/constraints/rationales with provenance/lifecycle/supersession, exposed through MCP. On one 835-record public corpus, typed graph scores 1.00/0.98/0.98 on set-completeness/negation/supersession versus mem0's 0.18/0.06/0.27; simple relevance and token costs are broadly comparable. The mem0 store has 553 entries, and large completeness answers can cost much more. Correct capture is the adoption bottleneck; one agent family and proprietary engine limit generality.

Lattice lesson: structure pays for set-complete, absence and traversal queries; small ontologies can be enough. Validate judge and tool execution, and do not assume graph superiority for ordinary relevance.

### Selective Forgetting (2608.28978v1)

Nine node labels and attributed edges, two-hop retrieval and importance-based pruning. The graph **loses** to flat vector retrieval: F1 0.417 vs 0.468, and judged correctness 0.607 vs 0.911 on prior-assistant-turn recall. Abstraction discards surface form. Pruning removes 9.8% nodes and 9.5% bytes with unchanged F1 but a small judged-correctness reduction; one extractor/benchmark and no matched random-pruning control limit conclusions.

Lattice lesson: retain verbatim sources, compare with a plain baseline, and never make graph-only retrieval mandatory.

### Grounded Memory System (2505.06328v1)

Combines VLM captions/entity labels, MemoryNote text, graph + vector storage, semantic search/PageRank/text2cypher and an agent that chooses retrieval tools. Evaluation is a worked real-world example, not large-scale accuracy evidence; authors explicitly defer scaling and evaluation.

Lattice lesson: graph and raw notes can coexist and sources should be inspectable. Do not use the example as proof of extraction or QA quality.

### MemOS (2507.03724v4)

Treats plaintext, activation and parameter memories as managed resources. MemCube wraps payload with identifiers, origin, semantic type, access/lifecycle/storage policy, usage signals and version chain. It is a broad memory operating-system architecture, not an ontology-engineering method.

Lattice lesson: content + provenance + version metadata is a useful package boundary. Parameter/activation memory is out of scope.

### MeMo (2605.15156v2)

Trains a separate memory model per corpus while leaving the executive LLM unchanged. It targets retrieval robustness and cross-document relationships, with upfront training cost, representational-capacity limits and potentially obscured provenance. This is model-weight memory, not an ontology framework.

Lattice lesson: none for the current core; keep it out of scope and prefer explicit inspectable evidence.

## 5. Cross-source verdict

**Adopt now:** competency/answerability checks, certification/review status, exact evidence and original-source retention, plain baselines, read-only query tools, with/without evaluations, conflict review.

**Adapt later:** named metrics/mappings, versioned modules, semantic diff and blast radius, optional read-only MCP, temporal validity only when a user job requires it.

**Avoid:** autonomous actions/replay, graph-only retrieval, confidence-as-probability, broad memory taxonomies, parameter memory, a general Palantir clone, and copying Ontexus code.

Earlier landscape statements requiring correction: Rust is now crowded by Open Ontologies; NVIDIA's connector scope has expanded; the “no reviewed source combines…” white-space claim must be bounded to the small reviewed set and rechecked against Open Ontologies before reuse.
