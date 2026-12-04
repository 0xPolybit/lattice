# Phase 1 · AI usability review

- **Run date:** 2026-12-04
- **Decision:** The owner accepted four AI judgments in place of the planned five first-time-user sessions for Phase 1 exit.
- **Important:** These runs are not human usability sessions. The reported human completion times are model estimates, not observed measurements.

## Method

Four OpenCode models independently completed the same bookshop task in separate worktrees, using a fresh project and the available Lattice CLI and documentation without coaching. Each was asked to create an ontology for Products, Customers, and Orders with the stated attributes, enum, and relation cardinalities. Models could inspect the project documentation but were told not to inspect or copy `examples/shop`.

Beam, Hy4, and Muse ran with the provider's high variant. MiMo exposed build/plan mode but no effort setting, so it ran in build mode. After each run, I checked the resulting project again with the repository's Lattice 0.1.0 CLI built from commit `075587b`. All four returned 0 errors, 0 warnings, and 0 hints. `lattice show Order` confirmed exactly one Customer and one or more Products in every project.

Three runs used an existing `lattice` command. MiMo first compiled and installed the CLI in its worktree; its AI elapsed time includes that setup. This differs from the human-session protocol, which provides participants with a working CLI, so the AI run times are not directly comparable.

## Results

| Model | Difficulty | AI elapsed time | Estimated first-time human time |
|---|---:|---:|---:|
| Beam Contributor | 2/5 | Not instrumented | 8–15 minutes; most likely about 10 |
| Hy4 flash | 2/5 | 54 seconds | 12–20 minutes; plausible range 8–35 |
| Muse Spark 1.3 Contributor | 1/5 | 40 seconds | 12–20 minutes; median guess about 15, high uncertainty |
| MiMo-V2.6-Flash | 1.5/5 | 1 minute 46 seconds, including about 1 minute 4 seconds to compile the CLI | 20–30 minutes central estimate; its report gives a shorter breakdown with the CLI already available and up to about 45 minutes when setup is included |

The human-time ranges are subjective estimates from the agents. They should not be averaged or presented as measured usability data.

## Shared observations

- All four found `many: true` plus `required: true` for the “one or more products” relation by consulting the cardinality table in [04 · Schema language](04-schema-language.md).
- Several noted that the blank `lattice init` template contains a placeholder `Thing` class that must be replaced.
- The schema guide includes a shop example close to the assigned task. Some agents adapted it, which likely made the exercise easier than designing a new domain from scratch.
- Agents were unsure whether `namespace` was needed for `lattice check` or only for exports.
- The task explicitly says the customer name and order datetime are required, but does not clearly say whether email and status may be optional. All four chose to make both required. Clarify this wording in any future usability exercise.
- The command line itself caused no reported errors or friction; every ontology passed its first reported `lattice check`.

## Exit status

The automated Phase 1 checks and million-operation benchmark are recorded in [the roadmap](13-roadmap-and-decisions.md) and [the benchmark report](phase1-benchmark.md). By owner decision, these four AI judgments satisfy the Phase 1 usability exit check in place of five first-time-user sessions. No human sessions were run, and this report does not claim measured human completion times.

The original human-session procedure is retained in [phase1-user-sessions.md](phase1-user-sessions.md) if the project later wants real-user evidence.
