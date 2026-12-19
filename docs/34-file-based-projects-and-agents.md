# 34 · File-based projects and agent interfaces

**Recommendation.** Design Lattice around portable, versioned ontology projects. Use folders to make the project easy to navigate, stable identifiers and relationships to express meaning, and executable checks to verify that meaning. Let people, CI, applications and agents use the same project through the interfaces appropriate to each. Keep agent orchestration outside the core.

The distinction matters. A folder can tell you where to find an order schema. The ontology tells you what an order is, how it relates to a customer and which rules apply. An agent can propose a mapping from a billing export, but the accepted mapping belongs in the project so anyone can inspect and reproduce the result.

## What the research supports

| Evidence | Implication for Lattice |
| --- | --- |
| Anthropic's guidance describes giving agents lightweight references and retrieving details when needed. Agent Skills use a short entry point and linked files. These are vendor design patterns, with no controlled comparison of ontology layouts. [Context engineering](https://www.anthropic.com/research/effective-context-engineering-for-ai-agents), [Agent Skills](https://www.anthropic.com/research/equipping-agents-for-the-real-world-with-agent-skills) | Start with a short project README, example questions and links to maintained definitions. Return focused results from lookup and query tools. There is little reason to preload the whole project into every conversation. |
| SWE-agent found that tools for navigating, editing and testing code affected benchmark performance. Its intervention was an interface, so the results do not isolate the effect of directory structure. [SWE-agent paper](https://arxiv.org/abs/2405.15793) | Invest in precise diagnostics, predictable commands and machine-readable results. Agents need a reliable way to locate a term and verify a change even when a human-readable layout exists. |
| Studies of repository instructions report different benefits. One found no general gain in task success and over 20% higher average inference cost. A smaller two-agent study also found little measurable correctness impact, while another study found efficiency gains in its own benchmark. None tests ontology projects. [Repository context evaluation](https://arxiv.org/abs/2602.11988), [two-agent ablation](https://arxiv.org/abs/2607.27250), [efficiency study](https://arxiv.org/abs/2601.20404) | Use brief local instructions for facts that are hard to infer, such as how to run the checks. Generate indexes from the schema when needed. Avoid a second hand-maintained copy of the project in agent prompts. |
| Anthropic distinguishes predetermined workflows from agents that choose their next steps. Its multi-agent research system reports benefits on parallel, open-ended research and highlights coordination costs. Both are vendor evidence tied to specific tasks. [Building effective agents](https://www.anthropic.com/research/building-effective-agents), [multi-agent research system](https://www.anthropic.com/engineering/built-multi-agent-research-system) | Checking a pinned import or comparing expected records has a known procedure. Investigating conflicting definitions across policy documents can benefit from adaptive search. An external agent can do that investigation and return proposals for review. |
| SHACL specifies validation against explicit shapes. DCAT makes data and services discoverable through structured metadata, independent of their physical layout. These standards define interfaces rather than measuring productivity. [W3C SHACL](https://www.w3.org/TR/shacl/), [W3C DCAT 3](https://www.w3.org/TR/vocab-dcat-3/) | Use identifiers, typed links and checked artifacts across folders. A reviewed definition should remain discoverable when exported or reused from another project. |

None of the studies directly compares folders and agents for ontology maintenance. They inform the design and the experiment below. Lattice's own [drafting comparison](32-local-drafting-comparison.md) provides a closer signal. The offline baseline found the expected names, but missed most full field specifications. Grounded quotes were also insufficient to establish that a rule was correct. This makes proposal review and executable checks more pressing than adding model orchestration.

## What belongs where

| Concern | Project and core | Agent interface |
| --- | --- | --- |
| Meaning | Authored YAML, imported modules when useful, stable term identifiers and pinned dependency versions | Look up the applicable definition and its version. Ask which meaning applies when there are several. |
| Data and evidence | Local JSONL records where appropriate, explicit source bindings and evidence references. Keep private inputs out of shared bundles. | Retrieve a scoped result or excerpt through an authorized interface. |
| Correctness | Versioned fixture questions, schema and record checks, and compatibility reports. CI can reproduce them independently. | Explain findings and suggest fixes using the same diagnostic output. |
| Changes | Reviewed patches and recorded approvals in the project's existing workflow | Draft proposed changes for people to inspect and apply. |

Use an obvious root entry point. The existing `ontology.yaml`, optional lock file, README and example question files are enough to start. Keep small schemas together. Split larger definitions by domain or ownership using explicit imports once several people need to maintain them independently. Use stable identifiers and import origins to navigate across modules. A directory name cannot establish inheritance, scope, authorization or term identity. See the [schema guide](04-schema-language.md), [data and storage guide](05-data-and-storage.md) and [package and import contract](06-packages-and-networks.md).

Keep the CLI as the first automation interface. Add versioned JSON where another program needs it. Keep MCP read-only and reuse the same checks and query semantics. Design shared clients around explicit project views before extending agent access. A scoped MCP response cannot restrict a process that can independently read the underlying files. Keep hosted drafting behind the existing consent and review flow. See the [MCP contract](20-mcp-server.md).

## Turn the recommendation into work

1. Ship the question runner with the existing shop and clinic projects. A developer should be able to clone a project, find its entry point and run its checks offline without configuring a model.
2. Make the starter README show the ontology, fixtures, check command and one failure to try. In the interoperable shop, show where imported definitions come from. Use the same project for the published walkthrough and the browser example.
3. Generate the PR impact report from the runner and existing validation tools. Include the affected definition, source location and failed expectation. Add a reviewer-facing view when the report is ready.
4. Add scoped lookup and provenance to MCP after the core produces those details. Demonstrate it with an existing external agent. Invest in additional agent behavior when measured gains justify the extra interface and maintenance. See the [feature priorities](33-feature-priorities.md).

## Test the choice

Use identical shop and clinic fixtures and the same expected outcomes. Ask participants to locate an imported definition, diagnose a valid record with the wrong business meaning, and review an ambiguous term with incomplete evidence.

- **Test structure.** Give separate human participants the current project and a version with a short entry point, clear fixture paths and linked definitions. Run an equivalent AI proxy evaluation with the same model and tools across both layouts. Record human and proxy results separately.
- **Test agent assistance.** On the improved project, compare the CLI workflow with the same workflow assisted by an external agent using read-only MCP. Use fresh sessions and vary task order. If assistance helps on open-ended evidence review, compare a single agent with parallel agents on that task before considering any orchestration.
- **Score the outcome.** Record whether the answer or patch passes the checks, whether the evidence supports it, time to accepted result including review, and any unsupported assertions. For AI runs also record model, tool calls, tokens and cost. Test scoped clients with allowed and disallowed information and record any exposure separately from aggregate quality scores.
- **Use the results.** Keep layout changes when they make the project easier to understand and verify. Expand agent features when they improve accepted outcomes or save review time while preserving evidence quality and access boundaries. Treat the pilot as directional until the result repeats on an independent project.
