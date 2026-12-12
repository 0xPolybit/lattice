# Development guidance

## Keep the implementation simple

- Prefer the smallest clear implementation that meets the documented behavior.
- Avoid speculative fallbacks, retries, compatibility paths, abstractions, and duplicate checks. Add them when a supported scenario, a reproduced defect, or an explicit requirement calls for them.
- Do not add branches solely to cover vanishingly unlikely cases when a simple, documented behavior has bounded consequences. Keep safeguards for data integrity, access control, and failures that can corrupt or lose user data.
- Prefer a clear assumption and a direct error over silently guessing among several recovery paths.
- Keep user-facing flows simple. Explain unfamiliar ontology terms with short examples and actionable commands.

## Make changes proportionate

- Read the existing implementation and nearby tests before changing behavior.
- Keep changes focused on the requested behavior. Do not add unrelated features or infrastructure.
- Reuse existing project patterns when they are clear; avoid new abstractions for one-off operations.
- Add regression tests for demonstrated bugs and tests for documented behavior. Do not build speculative test frameworks.
- Update documentation when behavior or user instructions change.

## Delegated work

- For tasks the user has already requested, do not ask the user to approve routine tool use, read-only reviews, or implementation steps. Continue within the granted scope.
- Run delegated reviewers in automatic mode when available. State clearly whether the task is read-only or may edit files, and instruct reviewers not to ask the user for permission or clarification.
- If a tool is blocked by an approval gate, report the block to the coordinating agent and continue with work that remains available; do not turn it into a user permission request.
