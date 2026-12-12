# Ontology foundations — research notes

Researcher: Kimi K3.1 Pro, in the main thread. Checked 2026-12-10.

## 1. The useful definition

W3C's OWL 2 Primer calls an ontology a computational artifact containing precise descriptive statements about a domain. Those statements define a vocabulary and relationships that reduce human ambiguity and make software behavior consistent. OWL adds formally defined semantics so a reasoner can test consistency and derive implicit statements.

For Lattice, the practical definition is broader but must stay honest: an ontology is a shared, explicit model of the kinds of things in a domain, their meaningful properties and relationships, and—when needed—the logical axioms that constrain their interpretation. A class/attribute/relation YAML file is an ontology in the lightweight domain-modeling sense; it is not automatically an OWL knowledge base or a reasoning system.

## 2. Related artifacts are not interchangeable

| Artifact | Main purpose | Typical semantics | Example |
|---|---|---|---|
| Controlled vocabulary | Agree on names | Names and definitions, little formal structure | `Customer`, `Order` |
| Taxonomy | Classify or navigate | Broader/narrower hierarchy, often informal | Product → Physical product |
| Thesaurus | Find and organize information | Preferred/alternative terms, associative and hierarchical links | `client` use `Customer` |
| Conceptual / ER model | Design a system or database | Entities, attributes, relationships, cardinalities | UML/ER shop model |
| Schema | Prescribe valid data | Closed-world validation and structural constraints | JSON Schema, SQL DDL, SHACL shapes |
| Formal ontology | Share machine-interpretable meaning | Explicit axioms with model-theoretic semantics | OWL classes, properties, individuals |
| Knowledge graph | Store connected facts | Instances and relationships, with or without a formal ontology | Customer C1 placed Order O1 |
| Digital twin | Represent and operate a real system | Current/stateful objects plus behavior, telemetry and actions | Plant equipment and controls |
| Semantic layer | Expose business meaning to apps/analytics | Concepts mapped to physical data, metrics and joins | Revenue mapped to reviewed SQL |

A knowledge graph can exist without an ontology; an ontology can exist without instance data. A graph database is storage, not an ontology. An LLM extraction prompt is not an ontology. A set of JSON records is not automatically a knowledge graph.

## 3. Core modeling distinctions

- **TBox vs ABox:** the TBox defines general terminology and axioms; the ABox asserts facts about individuals. Lattice's `ontology.yaml` is primarily TBox-like; JSONL records are ABox-like instance operations.
- **Class vs instance:** `Customer` is a class; `cust-001` is an instance. A class is a set or category, not a row template with a formal guarantee of identical semantics across every representation.
- **Attribute vs relation:** attributes connect to literal values; relations connect resources. Relations carrying their own facts normally need reification or an intermediate entity.
- **Identity:** a display label is not a stable identifier. RDF uses IRIs with global scope. OWL has no unique-name assumption: two names may denote the same individual unless stated different, and one individual may have several names.
- **Axiom vs constraint:** an OWL axiom supports inference; a SHACL/JSON/SQL constraint judges conformance. OWL `rdfs:domain` does not reject a wrongly typed record—it can infer an unintended class membership instead.
- **Inference vs validation:** inference derives what must hold in every model of the assertions; validation determines whether a particular graph/data record meets specified shapes. They answer different questions and should not share a vague `check` label without explanation.
- **Open vs closed world:** OWL treats missing facts as unknown, not false. Application validation generally treats a required missing value as invalid. Lattice needs both boundaries documented: closed-world record checks in Lattice; open-world semantics only in the generated OWL subset.
- **Monotonic vs non-monotonic change:** classical OWL entailment is monotonic—adding assertions cannot retract previous entailments, though it can create inconsistency. Supersession, last-write-wins, deletion and retraction in operational records are non-monotonic application policies and must not be represented as if OWL supplied them.
- **Syntax vs semantics:** Turtle, RDF/XML, JSON-LD and YAML are serializations or authoring forms, not proof that two systems assign the same meaning to their contents.

Primary sources: OWL 2 Primer sections 2–4 and 4.6 (https://www.w3.org/TR/owl2-primer/); RDF 1.1 Concepts (https://www.w3.org/TR/rdf11-concepts/); RDF 1.2 Concepts sections 1.1–1.9 (https://www.w3.org/TR/rdf12-concepts/).

## 4. Standards have different jobs

| Standard | Role | Do not mistake it for |
|---|---|---|
| RDF | Subject–predicate–object data model, IRIs, literals, graphs and datasets | A formal domain ontology by itself |
| RDFS | Vocabulary for classes, subclasses, properties, domains and ranges with simple entailment | Data validation |
| OWL 2 | Rich, declarative class/property/individual axioms and formal reasoning | A document schema or database constraint language |
| SKOS | Sharing taxonomies, thesauri and other knowledge organization systems | A formal ontology of the domain those concepts describe |
| SHACL | Shapes and constraints for validating RDF data graphs | An OWL reasoner or complete replacement for OWL |
| SPARQL | Query and graph-pattern matching over RDF datasets | A storage engine or validation language |
| JSON-LD | JSON-based Linked Data serialization with contexts, IRIs and graph/dataset support | Ordinary JSON validation or a UI schema |
| PROV-O | OWL representation of entities, activities, agents and their provenance | A complete audit ledger or trustworthy evidence by itself |

Version posture on 2026-12-10: RDF 1.2 Concepts is a Candidate Recommendation Draft and SPARQL 1.2 Query is a Working Draft. RDF 1.1, SPARQL 1.1, OWL 2, SHACL, SKOS, JSON-LD 1.1 and PROV-O are the safe stable interoperability baseline. Do not advertise RDF/SPARQL 1.2 conformance yet. RDF 1.2's triple terms and reifiers may help future statement-level provenance, but support should wait for the ecosystem and actual requirements.

Sources: https://www.w3.org/TR/rdf12-concepts/ ; https://www.w3.org/TR/sparql12-query/ ; https://www.w3.org/TR/shacl/ ; https://www.w3.org/TR/skos-reference/ ; https://www.w3.org/TR/json-ld11/ ; https://www.w3.org/TR/prov-o/ .

## 5. Engineering method that matters more than feature count

1. **Scope and competency questions:** write the questions the model must answer and the decisions it must support before adding constructs. Include negative questions and cases where the model should abstain.
2. **Choose semantics per workflow:** use simple schema validation for app records; introduce OWL axioms only when shared logical meaning or inference solves a demonstrated problem.
3. **Reuse before minting:** prefer established vocabularies and stable identifiers; document local deviations. Reuse is a design activity, not an import-count target.
4. **Define identity and naming:** stable IRIs, labels, synonyms, version policy, deprecation and mappings are separate concerns.
5. **Keep modules coherent:** small, independently checkable modules with explicit imports and mappings are easier to own than one unbounded graph.
6. **Review changes:** semantic diff, affected consumers, breaking/additive/cosmetic classification, approval and migration belong in the same lifecycle.
7. **Evaluate:** test structural validity, competency-question answers, export conformance, extraction precision/recall, review effort and downstream performance against simpler baselines.
8. **Preserve provenance and evidence:** source, locator, extractor, timestamps and review status are necessary for trust but do not make a claim true. PROV-O is an interchange vocabulary, not an audit guarantee.
9. **Govern ownership:** every module needs an owner and acceptance criteria. Human review is a workflow, not a decorative `approved` flag.

## 6. LLM boundary

Good LLM tasks: candidate discovery, synonym suggestions, summaries, mapping candidates, draft schema/metrics, query assistance and explanation in plain language. Required deterministic controls: strict output schemas, exact source-span verification, duplicate/cycle/reference checks, export validation, provenance, and human acceptance. Required evaluation: with/without ontology and model, heuristic or BM25 baseline, hand-authored gold model, task-specific set completeness/negation/supersession cases, and measurement of review time and downstream accuracy/cost.

Do not infer truth from fluency, a confidence field or an exact quote alone. A quote verifies presence, not whether the model interpreted it correctly. Keep original documents alongside extracted records because graph abstraction loses surface form. Do not add temporal decay or lifecycle taxonomies without a concrete user job; they are application policies, not mandatory ontology features.

## 7. Minimum coherent developer product

The smallest useful product is: readable domain model + unambiguous semantic contract + structural diagnostics + stable identities + validated records + useful exports + reviewable diffs + optional evidence-backed drafting. Package reuse and mappings come next. A reasoner, SPARQL engine, graph server, actions runtime, formal proof system, enterprise permissions, agent memory scheduler and hosted collaboration platform are separate products or integrations, not prerequisites.
