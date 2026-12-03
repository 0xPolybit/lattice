# Phase 1 · Human-session protocol

This protocol describes the original five-session usability check. On 2026-12-04, the owner accepted four independent AI judgments in its place for the Phase 1 exit; see the [AI usability report](phase1-ai-usability.md). No human sessions were run, and the agents' estimates are not measured human times. Keep this protocol for any future real-user validation.

## Prepare

- Use the same Lattice build for all five sessions and note its version and commit.
- Give each participant a fresh, empty project folder and a working `lattice` command.
- Have a text editor and terminal ready. Do not preload `examples/shop` or a completed ontology into the project folder.
- Ask each participant not to share names, customer data, or other personal information in the test project.
- Record answers with participant IDs `P01` through `P05`, not names.

## Read this task to each participant

> Create a valid ontology for a small bookshop. It should describe products, customers, and orders. Products need a required, unique SKU, a required name, and a non-negative decimal price. Customers need a required name and a unique email. Orders need a required datetime and a status chosen from pending, paid, shipped, or cancelled. Each order needs one customer and one or more products. Use Lattice's command line and any project documentation you find useful. Tell me when Lattice confirms the ontology is valid.

Do not explain the schema syntax or suggest commands during the timed task. If a participant asks for help, note the question and provide only the requested help so the session can continue.

## Measure

1. Start the timer as you finish reading the task.
2. Observe without coaching. Note the commands or documentation the participant uses and any errors they encounter.
3. Stop the timer when `lattice check` first exits successfully for the participant's project.
4. If the participant does not reach a successful check within 20 minutes, record `timeout` and the elapsed time; do not substitute an estimated completion time.
5. Ask what was confusing or unexpectedly easy, and record the response without identifying details.

## Results

Use one row per participant. Include all five attempts, including timeouts.

| Participant | Time to first valid ontology | `lattice check` attempts | Help requested | Main friction or comment |
|---|---:|---:|---|---|
| P01 |  |  |  |  |
| P02 |  |  |  |  |
| P03 |  |  |  |  |
| P04 |  |  |  |  |
| P05 |  |  |  |  |

Report the median completion time for successful sessions, the number of timeouts, and the repeated friction points. Keep individual notes private and share only the aggregated findings with the project.
