@AGENTS.md

# Claude Code

The shared rules are in `AGENTS.md`, imported above. This file holds only what is specific to Claude Code.

## Plugins

`.claude/settings.json` turns on four plugins for this repository: `ponytail`, `agent-skills`, `graphify`, and `floorplan`. Claude Code offers to install them when you trust the folder. `/plugin` shows their state.

- Load a skill with the Skill tool before you start the work it covers. Plugin skills have a prefix, such as `agent-skills:test-driven-development` or `floorplan:floorplan`.
- `ponytail` is on in every session. It makes changes smaller; it never removes the tests, docs, or safeguards that `AGENTS.md` asks for.
- The `graphify` plugin needs `uv`, and the commands in `AGENTS.md` need its CLI: `uv tool install graphifyy`. Its hook suggests a graph lookup before a search. Follow it for a question about structure, and ignore it when you need exact text.
- `ai-slop-detector` is a single skill and not a plugin. Copy `skills/ai-slop-detector` from https://github.com/FeedHive/ai-slop-detector into `.claude/skills/`, which Git ignores.

## Working in a session

- Use plan mode for a change that crosses the core, the bindings, and the web page. Skip it when one sentence describes the diff.
- Run long builds and test suites in the background, and run independent ones at the same time.
- Keep personal notes in `CLAUDE.local.md` and personal settings in `.claude/settings.local.json`. Do not commit either.
- `.claude/settings.json` turns off the attribution lines in commits and pull requests. Leave it that way.
