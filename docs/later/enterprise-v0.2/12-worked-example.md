# 12 · Worked examples

> **Status:** draft v0.2 (2026-11-28) · **all data is fictional** · blueprint only

Three scenarios show different parts of the design. Example A shows alignment and release pinning. Example B shows schema induction, ACL inheritance, and time travel. Example C shows access compartments and late corrections.

## Example A · Procurement: a renewal cap and a non-equivalent alignment

Northwind Europe wants to know which supplier contracts need action this quarter. The sources are a Slack `#procurement` export, an old Confluence policy page, a Jira ticket, and a scanned contract. The example uses the T-box mappings described in [05](05-ontology-network.md).

### A.1 Sources

| Date | Source | Statement |
|---|---|---|
| 2026-02-03 | Slack `#procurement`, message 4411 (speaker: Mira) | "The annual supplier cap should go from €200,000 to €220,000, pending approval." |
| 2026-02-04 | Jira PROC-482, comment 3 | Status approved. Approved cap €220,000. |
| 2026-02-04 | Confluence "Supplier policy", version 7 | Annual cap €200,000. Superseded by PROC-482. |
| undated | Contract with Contoso Ltd (PDF; page 7 scanned) | Page 3, native text: "Annual Charges: EUR 240,000", contract year 2025-07-01 to 2026-06-30. Page 7 (OCR) repeats the figure. |

### A.2 Extract

Page 7 is a scan, so its text comes from OCR. The OCR output has low-confidence digits. The same amount appears on page 3, in the native text layer, and the two agree. That agreement raises the confidence of the page 7 candidate. Had they disagreed, the candidate would have gone to review.

| Claim | Subject | Predicate | Value | Valid time | Status | Evidence |
|---|---|---|---|---|---|---|
| C1 | Supplier-cap policy | `approvedCap` | €200,000 | up to 2026-02-04 | accepted, superseded by C3 | Confluence v7, section 2 |
| C2 | Supplier-cap policy | `proposedCap` | €220,000 | from 2026-02-03 | proposed (speaker: Mira) | Slack message 4411 |
| C3 | Supplier-cap policy | `approvedCap` | €220,000 | from 2026-02-04 | accepted | Jira PROC-482, comment 3 |
| C4 | Contoso Ltd contract | `annualValue` | €240,000 | 2025-07-01 to 2026-06-30 | accepted | Contract, page 3 (and page 7) |
| C5 | Contoso Ltd contract | `renewalDate` | 2026-06-30 | from 2025-07-01 | accepted | Contract, page 3 |
| C6 | Contoso Ltd contract | `paymentTerms` | Net 45 | from 2025-07-01 | accepted | Contract, page 4 |

Three rules are visible in the table.

- **Attribution.** C2 is a statement by Mira. It is recorded as a proposal, not as a fact about the cap ([ADR-014](14-decision-records.md)).
- **Supersession.** C3 supersedes C1, because both occupy the same slot: the supplier-cap policy, the `approvedCap` predicate, and the EUR currency. The predicate is single-valued in the shapes, so the slot is derived from the schema ([04](04-ontology-meta-model.md), section 4.5). C1 is closed, not deleted.
- **Two clocks.** Each claim has a valid time, which is when it holds in the world, and a ledger position, which is when the system recorded it. Both are kept. The earlier cap can therefore still be explained later.

### A.3 Resolve

The Jira ticket carries the supplier key `SUP-0417`. The contract names "Contoso Ltd". The Slack message says "Contoso". The key matches the enterprise party record exactly, because it is issuer-qualified. The name matches by alias, with a stated confidence. Both links resolve to `party:contoso-ltd`. Nothing is merged silently. Each link is an assertion with evidence, and a split would close it ([06](06-ingestion-and-extraction.md), section 6.9).

### A.4 Align

The extractor proposes `team:SupplierContract` as a subclass of `procurement:Contract`. It also proposes an alignment between `enterprise/finance`'s `Counterparty` and `domain/procurement`'s `Supplier`. The first proposal was an `owl:equivalentClass` assertion. A steward rejected it, because not every counterparty is a supplier: customers are counterparties too. The approved mapping is `skos:closeMatch`. Its evidence and reviewer are recorded.

### A.5 Review and release

The change proposal has this semantic diff:

- one additive class, `team:SupplierContract`;
- four assertions added, C4, C5, C6 and the party link;
- one supersession, C3 over C1;
- one `closeMatch` mapping, and no equivalence;
- no breaking change to any import.

SHACL requires a currency on every monetary value. The first draft of C4 lacked one. The fix came from the same evidence, the "EUR" on page 3, so the proposal was corrected before review. Nothing was patched after publication.

A domain steward and the module owner approve the new class and the mapping. That meets the two-approver rule for imports and mappings ([07](07-governance-and-evolution.md)). The policy auto-accepts only the Jira approval, since its structure is deterministic and its precision was measured on held-out data. The other facts go to review.

The release `NR-2026-04-01` pins these module releases:

| Module | Release |
|---|---|
| upper/core | 1.2.0 |
| domain/procurement | 2.1.0 |
| enterprise/finance | 4.0.0 |
| enterprise/identity | 3.3.0 |
| team/eu-procurement | 1.7.0 |
| alignment/procurement-finance | 0.6.0 |
| alignment/party-organization | 0.9.0 |

### A.6 Agent query

A procurement agent receives this question: *which active EU supplier contracts renew in the next 90 days, exceed the currently approved cap, and what supports the answer?*

1. The agent resolves "next 90 days" against the query date, 2026-04-01. The window is 2026-04-01 to 2026-06-30.
2. It runs a SPARQL query over release `NR-2026-04-01`, asking for the complete set rather than the first few results. Complete sets are the structural case where typed, graph-based answers are strongest ([09](09-storage-query-and-retrieval.md), section 9.8).
3. It filters by valid time and by ledger position, so the answer reflects what was known on the query date.
4. It joins each contract to the approved cap and to the supplier party.
5. Authorization runs before any of this. The principal's EU scope limits the result set.

The answer:

> **Contoso Ltd**: annual value €240,000, which is €20,000 above the currently approved cap of €220,000. Renews 2026-06-30. Payment terms Net 45.
> **Sources:** contract page 3 (native text) and page 7 (OCR, agreeing); Jira PROC-482, comment 3.
> **Historical, not used:** the Confluence policy showing €200,000 was superseded on 2026-02-04. It is shown as history, not merged into the current value.
> **Release:** `NR-2026-04-01`, ledger position 4117. **Query context:** valid at 2026-04-01.

If the query returned no contracts, the agent could say that no matching contract exists within the release's declared coverage. It could not say that no contract exists anywhere. An absence within a complete, scoped result is a different claim from a global negation, and the network can only support the first.

## Example B · Acme renews Globex: induction, ACL inheritance, and time travel

**Sources.** A Slack export of `#deals-globex` (1,840 messages, a private channel with 9 members), the Confluence space `SALESOPS` (62 pages), the Jira project `LEGAL` (310 issues), and `globex-msa.pdf` (24 pages, signed 2026-02-27).

**Setup.** `lattice init acme --template enterprise` creates the modules `acme-core`, `acme-legal`, and `acme-sales` from templates, with `lx-core` pinned. Each source is then added with its graph and its access labels. `lattice ingest --all --estimate` reports about 2.1 million input tokens, with 38% removed by chunk deduplication. The run then proceeds.

**Extraction.** PDFium parses the contract. Three pages with little text go to OCR. The contract gives `renewalDate` 2029-02-28 on page 3, with a calibrated confidence of 0.94, and counterparty Globex Inc. Jira gives `LEGAL-212`, "Globex amendment #1, move renewal to 2027-04-01", marked Done on 2026-11-21. A Slack message from Priya on 2026-11-22 reads "Globex signed the amendment, renewal is now April 1 2027". Confluence records "Account owner: Priya Raman" as of 2026-06-10.

**Resolution.** "Globex", "Globex Inc.", and the domain `globex.com` resolve to one organization, on domain blocking with a score of 0.98. The Slack user "Priya" resolves to Priya Raman through SCIM, which links the Slack ID to an email address. That match is deterministic.

**Conflict.** `renewalDate` is a slot, because its shape has `sh:maxCount 1`. The contract, with authority rank 1, says 2029-02-28. Jira, at rank 3, and Slack, at rank 5, say 2027-04-01. Authority would keep the contract. But the later sources cite an *amendment*, a type the ontology does not have, so the conflict goes to review with all three quotes. Meanwhile, unmapped triples such as `(Amendment-1, amends, Globex MSA)` accumulate.

**Induction.** The weekly job clusters 27 unmapped occurrences of "amendment" and "amends" from three sources. It opens change proposal CP-0042. The proposal adds `al:Amendment` and `al:amends`, and an authority rule under which a signed amendment that sets `renewalDate` outranks the contract it amends. The diff is minor and additive. All 41 existing competency questions pass, and two new ones are proposed. The legal ontology owner approves the pull request, and `acme-legal` 1.4.0 is released, signed, and locked.

**Backfill.** Fourteen matching chunks are re-extracted. The amendment PDF, now in scope, yields `Amendment-1 amends Globex MSA`, with `renewalDate` 2027-04-01 and signed 2026-11-20. Under the new rule, that assertion is auto-accepted: its confidence of 0.95 is above the class threshold of 0.92, its shapes pass, and its cell's precision bound holds on the held-out sample. The earlier assertion is closed and marked superseded. It is not deleted. The review item closes with a link to CP-0042.

**Agent query.** A sales agent connected through MCP asks: *"When does Globex renew and who owns it? Has that changed?"*

- Classification: temporal and history. Entities: Globex, the contract, and its renewal.
- The `ContextPack`, abridged:

  ```text
  FACT     Globex MSA renewalDate 2027-04-01   [accepted, confidence 0.95, valid from 2026-11-20]
           evidence: amendment-1.pdf p.1 "…the Renewal Date is amended to April 1, 2027…"
  HISTORY  superseded 2029-02-28 (globex-msa.pdf p.3), by Amendment-1 under the CP-0042 rule
  FACT     Globex account owner = Priya Raman   [accepted, confidence 0.90]
           evidence: Confluence SALESOPS/Accounts (2026-06-10)
  NOTE     1 Slack evidence item is hidden from this caller; confidence is computed without it
  ```

- The agent answers with citations. A user who is in `#deals-globex` sees the same facts, plus the Slack quote, and a slightly higher belief.
- Time travel with `{ recorded: 2026-11-01 }` returns 2029-02-28. That is what the organization believed on that date.

**What this example exercised:** ACL inheritance, slot supersession derived from a cardinality constraint, authority rules, conflict review, induction through a change proposal and a semantic release, backfill, bitemporal history, and cited context.

## Example C · An amendment that changes a notice period, seen through two compartments

Acme asks: *"During PAY-217, how much notice did we owe Bluebird Payments, and which clause supports that?"*

**Ingestion.** Bluebird's signed contract gives 24 hours of notice on page 12, section 7. Review creates `obl:7` under agreement C-842 and service SVC-19. Confluence links the Payments Gateway to SVC-19. Jira records PAY-217 at noon on April 5, local time. A Slack reply estimates 12 hours. That estimate is recorded as reported speech and never as a contractual fact.

**First release.** Release R17 is published on April 7 with ledger position 410. It joins the Jira incident to the obligation through SVC-19 and the agreement scope.

**Late correction.** On April 9 a scanned amendment arrives. OCR on page 3 and the extractor propose 48 hours, effective April 1. A reviewer compares the scan, checks the signature and its applicability, and sees the conflict with the legal slot. On April 10, ledger commit 414 accepts the amendment. It closes the 24-hour assertion for dates from April 1 onward, and it leaves that assertion as the value for earlier dates. The original commit is not rewritten. Release R18 is published with the same schema pins and a new ledger position. Both releases remain, within retention policy.

**Two compartments.**

- A legal reader on R17 sees 24 hours, from section 7, as of ledger position 410.
- The same incident date on R18 yields 48 hours, from the amendment's page 3, as of ledger position 414.
- An engineering caller has no contractual compartment access. The agent returns that an authorized answer is unavailable to this caller.
- A steward may later release a reviewed derivative to that compartment. The agent may then return that derivative with its permitted citation.
- The Slack estimate never determines the legal answer.

**Tests that this example requires.** Reordered deliveries; duplicate webhooks; revocation of access; both clocks; and the inverse query, which lists the incidents that are subject to a notice period, within an authorized and complete scope.

## Summary

| Mechanism | Where it appears |
|---|---|
| Statements attributed to speakers | A-2 (C2, Mira's proposal); C-Slack estimate |
| Evidence on every assertion | Every claim in A-2, B-extraction, and C-ingestion |
| Supersession from a cardinality constraint | A-2 (C3 over C1); B-conflict and backfill |
| Authority ranks in reviewed mappings | B-conflict; C-late correction |
| Non-equivalent alignment | A-4 (`closeMatch`, not `equivalentClass`) |
| Induction through a change proposal | B-induction |
| Two clocks: valid time and ledger position | A-2, B-time travel, C-compartments |
| Pinned releases | A-5 (`NR-2026-04-01`), C (R17 and R18) |
| Authorization before retrieval and inference | A-6 step 5; B-agent query; C-compartments |
| History kept, never overwritten | C1 in A-2; the superseded Globex assertion in B-backfill; the 24-hour assertion in C |
