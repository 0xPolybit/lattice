# Ontologies, in plain language — and what Lattice does

*A beginner-friendly guide for developers, domain experts, and technical evaluators*

## 1. Start with a small shop

Imagine a shop that sells products. Customers place orders. An order has a date, a status, and one customer. It may contain several products. We will use this same shop throughout the guide.

An ontology is a named, structured description of the things in a domain, the facts we record about them, and the ways they can relate. It gives people and software a shared model. For the shop, it says what a Customer, Product, and Order mean, that an Order belongs to a Customer, and that an Order has a status.

An ontology is a model, not the shop itself. It does not automatically contain every customer or perform the business work of shipping orders.

## 2. Classes and records

A **class** describes a kind of thing. A **record** describes one particular thing.

| Model (class) | Example record |
|---|---|
| Customer | Customer C17, name “Ravi”, email “ravi@example.test” |
| Product | Product P4, SKU “MUG-4”, price 12 EUR |
| Order | Order O82, placed 2026-04-03, status “paid” |

Think of a class as a form or category and a record as one completed entry. Ontology writers often call the model-level part the **TBox** and the individual-facts part the **ABox**. TBox: what kinds of things and rules exist. ABox: facts about particular things. You can understand the distinction without learning the names.

## 3. Attributes and relations

An **attribute** stores a value on one thing: an Order’s placed_at date or status. A **relation** connects things: Order O82 has customer C17; Order O82 contains Product P4.

In Lattice’s example YAML, `status` is an attribute whose allowed values come from an enum: pending, paid, shipped, or cancelled. `customer` is a relation targeting Customer, and is required, so each Order must point to one customer. `items` points to Product and allows many.

A useful test: if the value is another modeled thing, it is often a relation. If it is text, a number, or a date, it is often an attribute.

## 4. The words around ontology

| Term | Plain meaning | Shop example |
|---|---|---|
| Vocabulary | A set of terms and their intended meanings | “Order” means a purchase, not a request |
| Taxonomy | Categories arranged by broader/narrower type | Drinkware contains Mug |
| Schema | A structure and rules for data | Order requires a date and status |
| Ontology | A model of kinds, properties, relations, and possibly formal logical meaning | Order belongs to Customer |
| Knowledge graph | A collection of entities and links represented as a graph | O82 —customer→ C17 |
| Digital twin | A digital representation of a real asset or process, often updated from operations | A live representation of a warehouse |
| Semantic layer | A named business view over data sources for consistent querying | “Revenue” defined consistently across reports |

These terms overlap in practice, but are not synonyms. An ontology can guide a knowledge graph; a graph does not by itself explain what its links mean. A database schema can be useful without being a formal ontology.

## 5. Axioms, constraints, inference, validation

An **axiom** states a fact or logical rule in a model. A **constraint** says data must pass a check. “Every Order has exactly one Customer” can be a validation rule in an application. In a formal logic, a related statement may instead help describe or infer what must be true; the exact meaning depends on the language and semantics.

**Inference** derives a conclusion from stated facts and rules. If a reasoner knows every Mug is a Product and sees item P4 is a Mug, it may conclude P4 is a Product. **Validation** checks whether supplied data meets requirements, such as whether every Order has a status. A validator reports a problem; it does not need to invent a missing status.

Lattice validates its own supported application rules. Its OWL export is a projection of a supported logical subset; Lattice does not include a full OWL reasoner.

## 6. Open world and closed world

Under an **open-world assumption**, missing information is unknown, not automatically false. If the model does not say whether Order O82 shipped, an OWL reasoner generally cannot conclude that it did not ship.

Under a **closed-world assumption**, an application can treat what is absent from its checked dataset as unavailable or invalid. Lattice’s record checks use closed-world application rules: if a required value is absent, the record fails that check. Its OWL export has OWL’s open-world semantics. Keep the boundary in mind when moving between tools.

## 7. Identity: which thing is this?

Names and identifiers are different. Two customers can both be named “Ravi”; one customer can change their email. A stable record ID such as `customer-17` identifies the record inside a data store. An ontology IRI names a class or property in an export namespace. Neither automatically proves that two records in separate systems describe the same real person.

Identity needs explicit policy: where IDs come from, whether they persist, how duplicates are handled, and how cross-system matches are reviewed. Do not merge records just because their labels look alike.

## 8. Standards, in their proper places

| Name | What it is useful for here |
|---|---|
| RDF | A graph data model for statements about things |
| OWL | A family of ontology languages with formal logical semantics |
| SHACL | Shapes for validating RDF data |
| SPARQL | A query language for RDF graphs |
| JSON-LD | JSON syntax for linked data; Lattice does not currently export it |
| SKOS | A standard for concept schemes, labels, and broader/narrower concepts |
| PROV-O | An OWL vocabulary for describing provenance |

These standards solve different jobs. Lattice currently exports OWL/Turtle and SHACL among six formats. Mentioning a standard does not mean Lattice implements it. External tools can consume exports; unsupported meaning should not be assumed to survive conversion.

## 9. Why evidence and review matter

A model drafted from a document can sound plausible and still be wrong. “Order status” might describe payment, shipping, or both. A source quote lets a reviewer see exactly what supported a proposed class, attribute, or relation. Lattice’s drafting checks that quoted text occurs exactly in the supplied evidence. That proves the quote is present, not that the interpretation is correct.

Keep the source, quote, proposal, and decision connected. A human should accept, edit, or reject a proposal before treating it as the domain model. Remote model use is optional and requires consent on each run according to the project documentation.

## 10. When a graph helps—and when it does not

Graphs are useful when questions depend on links: “Which customers bought products from this supplier through orders?” They can make relationships explicit and support graph queries or reasoning in compatible tools.

For “find the paragraph mentioning order 82,” plain text search may be faster, simpler, and more faithful to the wording. Extracting text into nodes can lose context or exact phrasing. Research notes on agent-memory papers report mixed results, including cases where plain search baselines win. Choose the representation for the task and measure it; a graph is not automatically better because it is a graph.

## 11. How Lattice compares with nearby systems

These systems have different scopes; this is a short orientation, not a ranking.

| System | What it does, at a high level |
|---|---|
| Open Ontologies | Broad Rust RDF/OWL engine with CLI, MCP, SPARQL, SHACL, native reasoning, lifecycle operations, and bounded certificate paths |
| NVIDIA Auto Ontology | SQL analytics semantic layer with physical mappings, joins, reviewed SQL metrics, lineage, certification, and answerability checks |
| Ontexus | Curated pipelines plus LLM extraction, modeled as objects, links, rules, and actions with approval and reconciliation |
| HelixDB Foundry | Reviewed ontology over databases, SaaS, and documents, with row/quote provenance and conflict review |
| Palantir Foundry Ontology + AIP | Governed operational ontology and AIP with semantic/kinetic layers, writeback, permissions, generated SDKs, agent sessions, and evals |
| Seven memory papers (as a group) | Adjacent research on structured memory; results highlight task fit, source wording, lifecycle metadata, and strong search baselines |

The research synthesis treats these as comparison points, not proof that one architecture wins. Lattice’s intended scope is a local-first schema toolkit. It does not aim to reproduce an enterprise platform or claim benchmark superiority. See the references for primary sources and the research synthesis for the precise source boundaries.

## 12. What Lattice does today

Lattice lets you describe classes, attributes, relations, enums, inheritance, and simple constraints in YAML. Friendly diagnostics point to errors and suggest fixes. The shop model is a running example.

It exports six projections: OWL/Turtle, SHACL, JSON Schema, Python dataclasses, TypeScript interfaces, and Markdown documentation. It also stores append-only records in JSONL, validates writes, supports queries, and can ingest local files, exports, Git revisions, and PDF text for drafting.

Drafting can use a heuristic baseline, Ollama, or an OpenAI-compatible model. Proposals include exact source quotes and go through review. The shared core is Rust, with Python and Node bindings and a command-line tool. No server or account is required for the local workflow.

## 13. Limits and recommended direction

Today, packages are unpublished. Lattice has no full OWL reasoning engine and no enterprise action runtime. Exports are projections; there is no lossless round-trip guarantee. Drafting evaluation and human-usability work remain open. Exact quotes help review but do not guarantee a correct model.

The recommended direction is a **schema-first ontology toolkit**: author a model and validate records, rather than reason over the whole world or run enterprise operations. Next, prioritize package reuse, stable identity, and explicit mappings. Let external reasoners handle formal inference. Consider read-only MCP integrations later for inspection, queries, exports, and draft proposals. Keep actions and side effects out of scope until a demonstrated need and controls exist.

## 14. Glossary and references

**ABox:** facts about particular records. **Axiom:** a statement or rule in a formal model. **Class:** a kind of thing. **Constraint:** a rule data must pass. **Inference:** deriving a conclusion from facts and rules. **Ontology:** a structured model of kinds, properties, and relations. **Record:** data about one particular thing. **Relation:** a link between modeled things. **TBox:** the model’s kinds and logical structure.

### Primary sources

- Lattice research synthesis: `reports/Ontologies and Lattice.md`
- Product recommendation: `docs/17-ontology-research-and-product-direction.md`
- Current scope: `README.md`; `docs/00-summary.md`
- YAML language: `docs/04-schema-language.md`
- Drafting and review: `docs/08-ai-drafting.md`
- Running example: `examples/shop/ontology.yaml`
- Palantir Foundry Ontology: https://www.palantir.com/docs/foundry/ontology/overview/
- Open Ontologies: https://github.com/fabio-rovai/open-ontologies
- NVIDIA Auto Ontology: https://github.com/NVIDIA/auto-ontology
- Ontexus: https://github.com/jingw2/ontexus
- HelixDB Foundry: https://github.com/HelixDB/helix-foundry
- W3C RDF 1.1: https://www.w3.org/TR/rdf11-concepts/
- W3C OWL 2 Overview: https://www.w3.org/TR/owl2-overview/
- W3C SHACL: https://www.w3.org/TR/shacl/
- W3C SPARQL 1.1: https://www.w3.org/TR/sparql11-overview/
- W3C JSON-LD 1.1: https://www.w3.org/TR/json-ld11/
- W3C SKOS Reference: https://www.w3.org/TR/skos-reference/
- W3C PROV-O: https://www.w3.org/TR/prov-o/

Third-party benchmarks mentioned in the research were not reproduced for this guide. System descriptions are brief and bounded by the supplied research synthesis; they are not independent evaluations.
