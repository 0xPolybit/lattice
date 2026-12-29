# Connect an AI assistant

`lattice mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server. It lets an assistant read one project's definitions and records, so it answers from your meanings and not from guesses. It cannot change your project: it can only suggest a change for you to apply.

## Set up

Name the project folder after `mcp`. Add `--read-only` to disable saving suggestions. If `lattice` is not on the app's `PATH`, use its full path.

**Claude Code**

```sh
claude mcp add lattice -- lattice mcp /absolute/path/to/your/project
```

**Codex**, in `~/.codex/config.toml`:

```toml
[mcp_servers.lattice]
command = "lattice"
args = ["mcp", "/absolute/path/to/your/project"]
```

**OpenCode**, in `opencode.json`:

```json
{"mcp": {"lattice": {"type": "local", "command": ["lattice", "mcp", "/absolute/path/to/your/project"], "enabled": true}}}
```

**Antigravity** (in `~/.gemini/config/mcp_config.json`), and most other apps:

```json
{
  "mcpServers": {
    "lattice": {
      "command": "lattice",
      "args": ["mcp", "/absolute/path/to/your/project"]
    }
  }
}
```

To chat in the browser without any setup, see [the explorer](explorer.md#chat-with-your-assistant).

## Tools

| Tool | Arguments | Returns |
|---|---|---|
| `list_schema` | none | Class and enum names |
| `find_terms` | `text` | The classes, attributes, relations, metrics, and enums [those words are about](schema.md#find-a-term) |
| `show_schema` | `class` (optional) | The design, or one class |
| `check_schema` | none | Whether the ontology is valid, with findings |
| `query_records` | `class`, `filters`, `follow`, `latest`, `for_each`, `then_where`, `totals`, `group_by`, `having`, `count_groups`, `sort`, `limit`, `as_of` | Records or [totals](query.md#totals), as `lattice query --format json` |
| `find_duplicates` | `class`, `by` (optional) | [Probable duplicates](records.md#duplicates), to merge with `propose_changes` |
| `export_schema` | `format` | Any [export](export.md) |
| `draft_proposals` | `min_support` (optional) | Offline [draft](drafting.md) proposals from ingested documents |
| `run_questions` | none | [Competency question](testing.md) results |
| `read_questions` | none | The questions as they are saved |
| `propose_changes` | `summary`, `changes` | Saves a suggestion and says what it would do |

For example, the arguments of a `query_records` call:

```json
{"class": "Order", "filters": ["status=pending"], "follow": ["customer"]}
```

With the server connected, ask things like "Which orders are waiting for payment, and who placed them?"

## Read a database

Add `--database shop.db` to make `query_records` and `run_questions` read a SQLite database instead of the project's records. A path that is not absolute starts from the project folder. [Name the tables](tables.md#query-the-database) first.

```sh
claude mcp add lattice -- lattice mcp /absolute/path/to/your/project --database shop.db
```

Each answer then holds `rows`, the `sql` that gave them, and `notes` on anything left out, so you can ask the assistant how it got a number. For [PostgreSQL](tables.md#postgresql), write `--database env:SHOP_DB`, and give the server that environment variable in your assistant's settings.

The database is opened read-only, and the assistant cannot send SQL of its own.

## Teach a coding agent

Agents that run commands, such as Claude Code and Codex, can use `lattice` without the server. Two short guides, called skills, teach them how:

| Skill | For |
|---|---|
| [`lattice-query`](https://github.com/0xPolybit/lattice/blob/main/skills/lattice-query/SKILL.md) | Answering questions from your definitions and records |
| [`lattice-ontology`](https://github.com/0xPolybit/lattice/blob/main/skills/lattice-ontology/SKILL.md) | Changing the ontology and loading records |

In your project folder, install them with the [skills](https://github.com/vercel-labs/skills) tool, which needs Node. You can also copy the two folders to `.claude/skills/` for Claude Code, or `.agents/skills/` for Codex.

```sh
npx skills add 0xPolybit/lattice
```

Then add this line to the project's `CLAUDE.md` or `AGENTS.md`. Without it, an agent may read the data files itself and add them up wrongly.

```text
The business data here is a Lattice project. Use the lattice-query skill to answer questions about it, and the lattice-ontology skill to change it.
```

Unlike the server, an agent that runs commands can change your files. The guides tell it to ask before it removes or merges records, and never to mark a definition as reviewed by itself. That is advice to the agent, not a lock, so keep the project in Git.

## Measure the difference

A script in the repository asks a model your questions twice, once with plain tables and once with Lattice, and compares the right answers, tokens, time, and cost. [Results for a generated shop, and how to run it on your project](https://github.com/0xPolybit/lattice/blob/main/scripts/ANSWERS.md). On harder questions from a public benchmark, on ontologies that nobody edited, a small model got 187 of 240 right with SQL and 194 with Lattice, a difference that can be chance. Lattice took about twice the time and cost. [Results for BIRD Mini-Dev](https://github.com/0xPolybit/lattice/blob/main/scripts/BIRD.md).

## Suggested changes

Ask "Add an optional phone number to customers". The assistant calls `propose_changes`:

```json
{
  "summary": "Add a phone number to customers",
  "changes": [{"op": "set", "path": ["classes", "Customer", "attributes", "phone"], "value": {"type": "string"}}]
}
```

The suggestion waits in `.lattice/proposals/` until you open [`lattice explore`](explorer.md), review it, and apply or discard it. The tool's description tells the assistant every kind of change: the ontology, records, links, questions, and renames.

## Safety

The server changes no project file; the only thing it writes is a suggestion under `.lattice/proposals/`. It calls no model, opens no network connection, and runs no plugin. Its tools take no file paths, so it stays on the one project.

The assistant **can read every record**, and may send what it reads to its model provider. Connect only projects you are willing to share with that provider.

It handles one request at a time and returns complete results without paging, so narrow large queries with filters. A query made while another command is writing can fail; retry it. Run `lattice lock` yourself if imports changed.

## Next

[Read what stays private](security.md).
