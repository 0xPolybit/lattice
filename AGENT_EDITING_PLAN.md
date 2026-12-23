# Plan: edit in the browser, and chat with your own agent

Working plan for the `agent-chat-and-editing` branch. Delete it before merging.

## The goal

`lattice explore` can only show things today. After this work a user can:

1. Change every part of the project in the page: the ontology, records, links, and questions.
2. Chat with an agent they already have (Claude Code, Codex, OpenCode, Antigravity) about the project, in the same page.
3. Ask that agent for a change, see exactly what would change, and press **Apply** or **Discard**.

**The main rule: the agent suggests, the person applies.** An agent never writes project files through Lattice. This matters because records can contain text from anywhere, and such text can try to give the agent orders.

## How it fits together

```text
Forms in the page ───────────────┐
                                 ├─> one list of changes ─> check ─> preview ─> Apply ─> files
Agent ─> propose_changes (MCP) ──┘
```

Forms and agents use the same change format, the same checks, and the same preview. There is one editing engine, in Rust.

## Part A: the editing engine

### 1. Change every part of `ontology.yaml`

`lattice add` can already add a class, attribute, or relation, keep the rest of the file as it was, and read the result back to confirm it. Extend that code to add, update, and remove:

| Part | Fields |
|---|---|
| Project | name, version, description, namespace |
| Class | name, description, parent, abstract, synonyms, examples, IRI, deprecated |
| Attribute | name, type, required, unique, many, pattern, min, max, unit, description, synonyms, examples, IRI, deprecated |
| Relation | name, target, required, many, inverse, description, IRI, deprecated |
| Enum | name, description, values, IRI, deprecated |
| Imports and mappings | add, change, remove |

- Comments and layout outside the changed entry stay the same. If an entry is written in a way the engine cannot edit safely, it says so and writes nothing.
- Imported classes stay read-only; the page says which file they come from.
- After an import changes, the page says to run `lattice lock`. The page never fetches from the network.

### 2. Changes that affect records

| Change | What happens |
|---|---|
| Remove something records or questions use | Refused, with the count and where it is used |
| Rename a class, attribute, relation, or enum value | Updates the ontology, records, questions, mappings, and `imports.json` together, or nothing |
| Tighten a rule, such as making an attribute required | Allowed; the preview shows how many records would newly fail `check-data` |

A rename rewrites the old name in the record history. This is the riskiest part of the plan, so it is its own step with its own tests.

### 3. Records and questions

- Records: create, update, delete, link, and unlink, through the code the CLI uses, so the same checks run.
- `forget` stays a CLI command, because it erases history.
- Clearing one attribute needs a decision: the log format can set a value but not remove one (see question 4).
- Questions: add, edit, and remove in `competency-questions.json`. **Use current answer** fills in the expected rows, and the person confirms them.

### 4. Preview, apply, and safety on disk

- Preview returns the file diff, findings from `check` and `check-data`, questions that would newly fail, and breaking changes from `lattice diff`.
- Each preview remembers which version of the files it saw. If a file changed since, Apply refuses and asks for a new preview, so nobody's work is overwritten.
- A group of changes is written completely or not at all.

## Part B: the page

### 5. Server

The server gets a few `POST` routes. Each needs the run token, the right `Host` and `Origin`, a JSON body, and a size limit. It still listens on this machine only. `lattice explore --read-only` turns off editing and chat.

### 6. Editing screens

- **Ontology:** Edit on each class, attribute, relation, and enum; Add buttons; project details, imports, and mappings in their own section.
- **Explorer:** New record, edit values, add or remove a link, delete. Fields follow the type: a date picker, a list for enums, a record search for links.
- **Questions:** add, edit, remove.
- Every save opens the same review panel: what changes, any problems, Apply or Cancel.
- Past dates (`as of`) and the website demo stay read-only.

## Part C: agents

### 7. MCP: let an agent suggest changes

Add one tool, `propose_changes`. It checks a list of changes and saves a suggestion under `.lattice/proposals/`. It does not touch the ontology, records, or questions. The other tools stay as they are, plus one to read questions if `run_questions` is not enough.

This works for every MCP agent, including one running in a terminal: its suggestions appear in the open page.

### 8. Chat panel

Lattice starts the agent program the user already installed, using the user's own sign-in. Lattice stores no keys and adds no model code.

| Agent | How it is started | Installed here? |
|---|---|---|
| Claude Code | `claude -p --output-format stream-json` | yes, 2.1.353 |
| Codex | `codex exec --json` | yes, 0.179.0 |
| OpenCode | `opencode run --format json` | yes |
| Antigravity | `agy -p --output-format stream-json` (from third-party guides) | no |

- The panel shows found agents, streams the reply, names each Lattice tool used, and has Stop and New chat. Follow-up messages continue the same session.
- Suggestions appear as cards with Review, Apply, and Discard.
- **Consent:** before the first message of each run, the page says that this agent may send records to its provider, and asks.
- **Limits:** each agent gets the Lattice tools and as little else as its options allow. Claude Code can run with no built-in tools. Codex has a read-only sandbox, which can still read other files. The page shows each agent's real limits. An agent that cannot be stopped from writing files is not offered in chat, only through MCP.
- Prompts go through standard input where possible, never through a shell.

**Other agents** (Cursor, Gemini CLI, and so on) connect through MCP with a copy-and-paste setup in the docs. Each new chat agent is one small adapter.

**Considered: the Agent Client Protocol**, one protocol for many agents. OpenCode supports it directly, but Claude Code and Codex need extra Node packages, and I found no Antigravity support. Starting the programs directly needs no extra install. Revisit it if the adapters become hard to maintain.

### Trial results (step 0)

Claude Code 2.1.353, Codex 0.179.0, and OpenCode each called a Lattice tool, streamed events, resumed a session, and could not create a file. Antigravity is not installed, so it gets MCP setup only.

| Agent | Settings that worked |
|---|---|
| Claude Code | `--tools "" --strict-mcp-config --mcp-config FILE --allowedTools mcp__lattice --setting-sources user` |
| Codex | `--ignore-user-config`, and `-c` for `sandbox_mode='read-only'`, `approval_policy='never'`, and the server with `default_tools_approval_mode='approve'` |
| OpenCode | `run --standalone`, with `OPENCODE_CONFIG_CONTENT` denying `*` and allowing `lattice_*` |

- Codex could not use Lattice at first: the server refused the `_meta` field on `tools/list`. Fixed.
- Run each agent in an empty folder, not in the project, so that a project's own agent settings are not loaded. This needs `lattice mcp` to accept the project folder.

## Order of work

| Step | Result | Size |
|---|---|---|
| 0 | Trial: each agent calls a Lattice tool, streams, resumes, and cannot write files | small |
| 1 | Engine: edit all of `ontology.yaml` | large |
| 2 | Engine: records, questions, preview, and apply | medium |
| 3 | Engine: renames and removals across files | medium |
| 4 | Server routes and `--read-only` | small |
| 5 | Editing screens | large |
| 6 | `propose_changes` and suggestion cards | medium |
| 7 | Chat with Claude Code, then Codex and OpenCode, then Antigravity | medium |
| 8 | Docs, security page, `AGENTS.md` boundaries, changelog, website demo check | small |

Steps 1 to 5 are useful without chat, so they could be released first. Step 0 comes first because it can change part C: Codex has an [open report](https://github.com/openai/codex/issues/24135) of MCP calls being cancelled in this mode.

## Tests

- Engine: every operation on files with comments, Windows line endings, and imports; each result must read back as exactly the intended change.
- Failures: a write that fails halfway, a file changed after preview, and a refused removal all leave files untouched.
- Server: wrong token, `Host`, `Origin`, or content type, and an oversized body, are refused.
- Agents: a fake agent program in CI, so tests need no account; one manual check with each real agent.
- MCP: `propose_changes` leaves the ontology, records, and questions byte-for-byte the same.

## Not included

Chat in the hosted website, several people editing at once, applying without review, undo (use Git), and dragging lines in the graph to make links.

## Questions for the owner

1. **Agents suggest and a person applies?** Recommended: yes, always.
2. **Is editing on by default in `lattice explore`?** Recommended: yes, with `--read-only` to turn it off.
3. **May a rename rewrite record history?** Recommended: yes, after a preview. Otherwise old records stop matching the ontology.
4. **May the record format gain a way to clear a value?** Recommended: yes, as a new `unset` operation. Older Lattice versions could not read logs that use it.
5. **Is Antigravity needed in the first version?** Recommended: MCP setup first, and chat after it is installed here and passes step 0.
