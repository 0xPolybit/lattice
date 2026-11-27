# 11 · Security, privacy, and compliance

> **Status:** draft v0.2 (2026-11-28) · decisions: [ADR-012](14-decision-records.md), [ADR-013](14-decision-records.md), [ADR-014](14-decision-records.md), [ADR-015](14-decision-records.md) · blueprint only

Enterprise controls are part of the core, not an add-on. Access control, provenance, and erasure are designed into the data model, so that a result cannot leave the system without them.

## 11.1 Tenancy

- **Hierarchy:** organization, then workspace, then graphs and modules.
- **Server profile:** every row carries a `tenant_id`. PostgreSQL row-level security enforces it, and so does the application. Each tenant has its own object-store prefix, its own encryption keys, and its own partition identifiers.
- **Embedded profile:** one tenant per file.
- **Strict residency:** one database per region. Each tenant is pinned to a region. A-box data is never replicated across regions.
- **Separation of duties:** the processes that publish, read, connect, and project each run under a separate scoped identity. A system administrator can manage jobs and keys without routine access to source bytes.

## 11.2 Authentication

- OIDC at the gateway. SAML is accepted through a bridge.
- Scoped, expiring API tokens for services and people.
- SCIM group synchronization, which access-control inheritance depends on.
- Secrets are referenced by `secret://` URIs, resolved from environment variables, files, Vault, or cloud secret managers. Secrets never enter modules, logs, or the cache.

## 11.3 Authorization

Authorization uses **Cedar**, through the `cedar-policy` crate. Cedar is Apache-2.0 licensed, and version 4.15.0 is published on crates.io (checked 2026-11-28). Its repository has about 1,900 stars and is not archived.

- **Roles** are `viewer`, `contributor`, `reviewer`, `module-owner`, `admin`, and `auditor`. RBAC covers the verbs a principal may use and the modules it owns.
- **Attributes** are ABAC. They cover the source's access-control list, team membership, classification, purpose, region, and grant expiry. Access-control labels are inherited from the source item: Slack channel membership, Confluence restrictions, Jira project permissions, and repository access.
- **Deny by default.** Unknown inheritance, or a stale source policy, means access is denied until the policy is refreshed.
- **Central decisions.** Every access decision is made by one policy module, which also writes the audit record for it.

**Visibility.** An asserted fact is visible if the caller can see at least one of its evidence items. An **inferred** fact is visible only if the caller can see every premise that produced it. Otherwise a restricted premise could be recovered through a visible conclusion.

**Beliefs and counts.** A Belief is recomputed from visible evidence only. Hidden support never changes a visible confidence. Aggregates and totals follow the same rule.

**Inference.** Entailments are computed per authorization scope, from visible premises and visible schema only ([09](09-storage-query-and-retrieval.md), section 9.7).

**Claims inherit the strictest requirement.** A claim takes on the most restrictive requirements of the evidence that justifies it. A claim with independent proofs in two compartments can be released to a third only if each proof independently entails the claim and the policy allows it. Proof counts are never shown across scopes.

**Absence and completeness.** Absence responses are normalized, so they do not reveal whether an inaccessible source holds a match. A completeness scope can only be declared where full visibility has been certified by policy. A disposition that relies on restricted evidence stays inside that scope. Withdrawing it across scopes requires an explicit, releasable decision.

**Ranking and caches.** Search scoring and graph expansion use only authorized evidence, including corpus statistics for full-text ranking. A cache entry, an evidence URL, a cursor, or a background job is bound to the policy epoch it was created under.

**Revocation.** Revoking access invalidates every affected copy, including exports controlled by revocable grants. The limits of revocation are documented. Data already disclosed to an external party cannot be recalled by the system.

## 11.4 Privacy and PII

- **Detection** at parse time uses regular expressions and checksum rules, plus an optional local named-entity model run through ONNX Runtime bindings (the `ort` crate, licence to confirm). Detection tags spans.
- **Policy** decides what happens to tagged spans. Text can be redacted before a model call and rehydrated after it. A chunk containing PII can be blocked from external providers. Quotes can be encrypted at rest.
- **Classification before model calls.** Personal data is classified and redacted before a model call, unless a recorded purpose and the deployment policy allow the call.
- **Propagation.** PII labels travel from the source to spans, assertions, embeddings, caches, traces, queued outputs, backups, and exports. Each takes the classification of the data underneath it.
- **Training.** Tenant evidence is never used for shared training.
- **Residency testing.** Residency is tested across storage, logs, telemetry, support tooling, and backups.

## 11.5 Erasure

Erasure uses **per-data-subject keys**, which is the crypto-shredding approach ([ADR-015](14-decision-records.md)).

- Each data subject's quotes and literals are encrypted with that subject's key.
- Erasing the subject destroys the key. The ciphertext left in the ledger, in caches, and in backups can no longer be decrypted.
- The ledger stays append-only. The erasure appears as a decision with a content-free tombstone, so nothing is deleted in place.
- A **reverse-dependency index** finds everything that depends on the subject: evidence records, embeddings, derived assertions, caches, and affected exports. Each is purged or invalidated under the retention policy.
- A retained audit event may record that a protected item was erased, using an opaque identifier. It keeps no recoverable content.
- Backups are encrypted under scoped keys. Backup expiry or targeted key destruction handles them. The restore procedure applies any pending erasure and any revocation before the restored environment opens to users.

Two limits must be documented and not hidden. First, content that mixes several data subjects needs a key for each subject it names, and the model does not always know those subjects. Second, copies disclosed to external parties outside the system are beyond its reach. Legal holds and contractual retention take precedence over erasure only as an operator-defined policy.

## 11.6 Audit

- Audit records are append-only and hash-chained, with BLAKE3 over the previous entry. Periodic signed checkpoints are exported to an independently controlled write-once destination.
- The audit log records sensitive reads, approvals, policy decisions, release hashes, model runs, exports, and erasures. Each record holds the actor, the action, the policy decision, the resource identifiers, the release hash, and the result.
- Audit records keep minimal personal data and never record secrets or raw content.
- The audit log exports as JSON Lines.

## 11.7 Air-gapped operation

- **Models.** Local OpenAI-compatible servers are supported: vLLM, llama.cpp, Ollama, and LM Studio. Hosted providers (Anthropic, Azure OpenAI, and Amazon Bedrock) are also supported, but they are blocked in air-gapped mode. Embeddings can run in-process through ONNX.
- **Egress.** Model calls, connectors, registries, and webhooks use egress allowlists. In on-premises mode, egress to model providers is blocked by default. Only explicitly configured regional providers are permitted.
- **Offline bundle.** It holds signed binaries and images, the parser and OCR dependencies, the models the operator has acquired, the schemas, the connectors, an OCI registry mirror, and an optional replay cache.
- **Testing.** Ingestion, validation, and query are tested with the network sealed. Manual and deterministic paths keep working when a provider is down.
- **Telemetry** is off by default in every profile.
- **Governance is unchanged.** Air-gapping changes where things run, not the rules they run under. Local models must pass the same acceptance suite as hosted ones ([08](08-validation-and-evaluation.md)).

## 11.8 Threat model

| Threat | Example | Primary controls |
|---|---|---|
| Prompt injection | A document tells the extractor to set a review state | Data envelope; no tools during extraction; content cannot set control fields; injection classifier; review ([06](06-ingestion-and-extraction.md), section 6.12) |
| Malicious connector configuration | A source URL points at an internal address | Allowlists, DNS and IP checks, redirect limits, download caps |
| Cross-tenant leakage | A cached embedding is served to another tenant | Scope in every cache and index key; authorization before retrieval |
| Inference leakage | A visible conclusion reveals a restricted premise | Visible-premise inference; per-scope materialization |
| Count and ranking leakage | A total or a search ranking reveals hidden evidence | Aggregates computed over visible evidence only; authorized corpus statistics |
| Sensitive egress | Personal data sent to a hosted model | Classification before calls; residency and egress policy; local-model profile |
| Unsafe query | Generated SPARQL writes data or runs without limits | Read-only; parameterized; time, memory, and row limits; authorization before execution |
| Supply chain | A compromised parser or crate | Pinned lockfiles; `cargo deny`, `cargo audit`, and `cargo vet`; SBOM; signed releases; sandboxed parsers |
| Insider misuse | A steward approves their own change | Two-person rules; audit trail; extractors never review their own output |
| Erasure gaps | Deleted content persists in a backup | Crypto-shredding; documented limits; restore applies erasure before opening |

## 11.9 Supply chain

- Dependencies and container images are pinned. Artifacts are signed with sigstore. An SBOM is generated in CycloneDX format. Builds are reproducible.
- SLSA provenance is generated. Publication to PyPI and npm uses trusted publishing.
- CI runs `cargo-deny`, `cargo-audit`, and `cargo-vet`.
- Connectors are feature-gated, so a deployment compiles only the connectors it uses.
- Plugins, external models, schemas, and parsers are reviewed before they are used.

## 11.10 Licences and dependency policy

This section applies [ADR-013](14-decision-records.md), using the licence findings recorded in [15](15-references.md).

- The core accepts permissive licences only: MIT, Apache-2.0, BSD, and ISC. Weak copyleft needs review. GPL, LGPL, AGPL, SSPL, and noncommercial licences are excluded from the core.
- Ontexus (S2) is licensed under PolyForm Noncommercial 1.0.0. No code, test, or dependency is reused from it. Its ideas may inform requirements, and this blueprint proposes independent implementations.
- S7's code repository has no licence, so no code is reused from it.
- MOOSE, the engine behind S6, is proprietary. Only the patterns from S6 are used, not its engine.
- Optional components with stronger licences are separate programs, never bundled. Openllet's licence text refers to AGPL-3.0 terms, so it falls into this category. `horned-owl` is LGPL-3.0 and is excluded from the core unless a legal review clears it.
- Apache Tika is Apache-2.0 but depends on a JVM. It is an optional sidecar, not part of the default build.

## 11.11 Lessons from the landscape

- **S1's README** says its ingestion endpoints have no authentication of their own, and that its API trusts a forwarded identity header. Lattice's internal services authenticate every request. The gateway's identity header is signed, not trusted by convention.
- **S2's quickstart** uses default administrator credentials. Lattice refuses to start with default secrets outside a development profile.
- **S3's local mode** has no sign-in and is bound to loopback. S3 also has telemetry on by default, with an opt-out [S3]. Lattice's local mode states its single-user boundary explicitly, warns when it is bound to a non-loopback address, and keeps telemetry off.
