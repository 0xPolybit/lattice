# Palantir Foundry Ontology and AIP — research notes

Researcher: Kimi K3.1 Pro, in the main thread. Official docs checked 2026-12-10.

## 1. Scope and terminology

The request's “both Palantir Foundry systems” is treated as (1) the Foundry Ontology operational layer and (2) AIP's agent/workflow layer built over it. They are not two independent ontologies. Gotham is a separate product surface and should not be conflated with Foundry's Ontology; Foundry object types can integrate with Gotham, but that does not change Lattice's scope.

## 2. Foundry Ontology: operational, not just descriptive

Palantir defines its Ontology as an operational layer over datasets, virtual tables and models, connecting digital assets to real-world counterparts. It includes **semantic elements** (objects, properties, links) and **kinetic elements** (actions, functions and dynamic security). It can serve as an organizational digital twin.

- **Object types and properties:** business objects with typed fields and rich metadata, mapped to backing data.
- **Link types:** relationships between objects.
- **Interfaces:** reusable shapes and capabilities that provide object-type polymorphism.
- **Action types:** a transaction that changes one or more objects/properties/links under defined parameters, rules and side effects. The intent is to capture a business operation rather than arbitrary cell edits.
- **Functions:** arbitrary business logic, including function-backed actions and edits.
- **Applications and OSDK:** the same object/action model powers Explorer, Workshop and custom applications. TypeScript, Python and Java SDKs are generated from the selected ontology subset and scoped tokens.

This is not presented as an OWL/RDF description-logic system. Its center of gravity is governed operations over an organization's data, not open-world entailment. Calling it merely a knowledge graph misses actions, writeback, security and app execution; calling it merely a schema misses object instances and operational behavior.

Sources: https://www.palantir.com/docs/foundry/ontology/overview/ ; https://www.palantir.com/docs/foundry/action-types/overview/ ; https://www.palantir.com/docs/foundry/ontology-sdk/overview/ .

## 3. Data, edits and consistency

Actions immediately modify the indexed object view and are persistently captured through Foundry-managed pipelines/writeback. Object Storage v2 tracks modification offsets. The documentation distinguishes ephemeral indexes from durable datasets. Conflict strategies include user-edits-win and most-recent-value; deletion behavior and object recreation are explicitly defined.

The important architectural lesson is that source data, user edits, materialized views and persistent history are different layers with explicit reconciliation. A naive `ontology.yaml + records` design should not pretend to offer Foundry's consistency, distributed transactions or external side-effect guarantees.

OSv2 has deliberately bounded consistency: actions check a limited subset of object versions, not every object read. This is a useful reminder that production systems document trade-offs rather than claiming universal serializability.

Source: https://www.palantir.com/docs/foundry/object-edits/how-edits-applied/ .

## 4. Governance is part of the model

- Separate authorization for ontology resources (schema) and objects/links (data).
- Granular read/write controls and scoped OSDK tokens; read-time controls do not automatically protect downstream application payloads.
- Global Branching supports isolated ontology development, protected resources, proposals, required reviews, rebasing and merge checks. Object types, action types, link types, interfaces and shared property types can be protected.
- Ontology changes and application/data pipelines are operationally linked rather than treated as unrelated YAML edits.

Sources: https://www.palantir.com/docs/foundry/object-permissioning/overview/ ; https://www.palantir.com/docs/foundry/ontologies/branching-ontology/ ; https://www.palantir.com/docs/foundry/ontology-sdk/overview/ .

## 5. Pro-code direction: SuperRepo

SuperRepo (Beta) supports Ontology-as-code in TypeScript, co-versioned functions and applications, local preview with an embedded ontology, generated OSDK bindings, reproducible artifacts, CI and Marketplace deployment. Imported ontology metadata is locked for code generation.

This validates Lattice's text-first, generated-types, diffable-package direction more strongly than an enterprise-server direction. The distinction is scale: Palantir compiles code definitions into a governed hosted control plane; Lattice compiles a small YAML model into portable artifacts and local records.

Source: https://www.palantir.com/docs/foundry/superrepo/core-concepts/ .

## 6. AIP adds agents, evaluation and observability

AIP connects models to Ontology data and operations through Logic, Chatbot Studio, Agent Stack, Evals and related tools. Agent Stack models work as sessions containing typed context items, events and state transitions; multiple participants can contribute and review. Agent Manager exposes event history, context and traces.

AIP Evals provides suites with inputs, expected outputs and evaluation functions, compares targets/models and examines variance across runs. Ontology/AIP observability includes success/failure counts, P95 duration, 30-day execution history, distributed traces, logs, prompts/token usage where permitted, and log export.

Ontology-augmented generation guidance explicitly says there is no single best retrieval method, suggests starting without search when the full context fits, and recommends starting basic before adding HyDE, query augmentation or hybrid RRF. This supports Lattice's baseline-first posture rather than graph retrieval as a default.

Sources: https://www.palantir.com/docs/foundry/aip/overview/ ; https://www.palantir.com/docs/foundry/aip/agent-stack/ ; https://www.palantir.com/docs/foundry/aip-evals/overview/ ; https://www.palantir.com/docs/foundry/aip-observability/overview/ ; https://www.palantir.com/docs/foundry/ontology/ontology-augmented-generation/ .

## 7. What is genuinely distinctive

The differentiator is the **integrated operational contract**: one governed object model connects source pipelines, current instances, actions and business logic, applications, AI tools, permissions, reviews, evaluation and telemetry. Objects + links alone are conventional. AIP alone is an agent builder. The value is the control plane around shared meaning and behavior.

## 8. Implications for Lattice

**Adopt now:** typed SDK/export generation; small explicit semantic contract; reviewable change sets; competency questions and evaluation suites; evidence/citations; transparent execution reports; begin with simple retrieval.

**Adapt later:** read-only agent/MCP access to schemas, records and draft proposals; declarative action definitions only if users need portable workflow contracts; migration previews and blast-radius reports after package reuse exists.

**Defer/reject:** multi-tenancy, granular security, hosted writeback, distributed transactions, autonomous side effects, observability infrastructure, a Marketplace, an organizational digital twin and a general agent runtime. These require a control plane and conflict with local-first scope. Do not copy Foundry vocabulary without its execution semantics.
