# Explore in a browser

`lattice explore` opens your ontology and records in a browser on your own machine, where you can also change them or ask an AI assistant about them. It needs no account and runs until you press Ctrl+C. Use `--read-only` to turn off editing and chat.

```sh
cd shop
lattice explore
```

The command prints an address and opens it. Use `--no-open` to only print it, and `--port 4320` to choose the port.

## Pages

| Page | What it shows |
|---|---|
| Explorer | Records as a graph or a table |
| Ontology | Classes and their relations, with types, required and unique fields, allowed values, and descriptions |
| Questions | Each [competency question](testing.md) as pass or fail, with expected and actual rows |
| Checks | What `lattice check` and `lattice check-data` find, with links to the records named, and [probable duplicates](records.md#duplicates) to merge |
| Chat | Ask an installed assistant about the project or review its suggestions |
| Settings | Appearance, project configuration, chat defaults, and provider connections |

On the Explorer page you can:

- switch between **Graph** and **Records**, a table of the same records
- click the coloured square of a class to hide it
- search ids and values
- pick a date under **As of** to see the records as they were then
- select a record to open a panel with its attributes, what it links to, and what links to it

Press the refresh icon beside the project name after changing files. The graph starts with up to 60 records; double-click one, or choose **Show links in graph** in its **⋯** menu, to see more. A record lists up to 50 linked records for each relation and counts the rest.

## Change the project

| Where | What you can do |
|---|---|
| Ontology | Add, edit, rename, and remove classes, attributes, relations, metrics, and enums |
| Settings → Project | Edit project details, imports, and mappings |
| Explorer | Create, edit, and delete records; add and remove links |
| Questions | Add, edit, and remove questions, or take the current answer as the expected one |

To record that you agree with a class, metric, or enum, choose **Mark as reviewed** in its **⋯** menu. The page then says when it [changed after that](schema.md#owners-and-reviews).

On the Ontology page, the **+** beside a heading adds an item, and the **⋯** menu of an item holds rename, remove, and similar actions.

Every change opens the same review: the lines that change, records that would newly fail the checks, and questions that would newly fail. Nothing is saved until you press **Apply**. If the files or the suggested edits changed in the meantime, you are asked to review again.

For example, to add a delivery note to orders, open **Ontology**, choose `Order`, press **+** beside **Attributes**, name it `delivery_note`, and review.

- A question file needs at least one question for `lattice test`. Add a replacement before removing the last question.
- **Rename** updates the ontology, records, questions, mappings, [`tables.yaml`](tables.md), and `imports.json` together. It rewrites the old name in the record history.
- Removing something that records or questions use is refused, with where it is used.
- Comments in your YAML stay. If a change cannot be made without losing one, the page says so and writes nothing.
- Imported classes are changed in the project they come from. After changing imports, run `lattice lock`.
- Past dates are read-only, and `lattice forget` stays a command.

## Settings

Open **Settings** in the main sidebar. Use **Appearance** to follow your system theme or choose light or dark. Use **Project** to edit ontology metadata, imports, and mappings. These edits still show a preview before you apply them.

Under **Providers**, Lattice checks for Claude Code (`claude`), Codex (`codex`), Antigravity (`agy`), and OpenCode (`opencode`) on the computer running Explorer. Install the CLI and sign in there, then choose **Rescan** and connect the ones you want to use. A connection means the CLI is available in Explorer. The first chat message still asks for consent to share project data with the provider.

Under **Chat**, pick a default connected provider, model, and effort where supported. These defaults apply to new chats, and you can override them in the composer. Preferences are stored by the browser for the Explorer address. If you want to reuse them on a later launch, use the same browser and a fixed port, for example `lattice explore --port 7331`.

## Chat with your assistant

The **Chat** page talks to Claude Code, Codex, Antigravity, or OpenCode, whichever is installed and signed in on your computer. Lattice stores no keys. Before your first message to an agent, you agree that it may send your project, including records, to its provider.

The agent reads the project through the [Lattice tools](mcp.md#tools). It cannot apply a change: it makes a **suggestion**, which appears at the top of the page for you to review, apply, or discard. An assistant connected [from your terminal](mcp.md) adds suggestions the same way.

| Agent | What it can reach |
|---|---|
| Claude Code | The Lattice tools; its own file and command tools are off. Your user settings, such as hooks and plugins, still load |
| Codex | The Lattice tools, in a read-only sandbox. It can read other files on your computer |
| Antigravity | The Lattice tools. Explorer passes rules that block file access, shell commands, and browser tools. Your Antigravity user configuration still applies |
| OpenCode | The Lattice tools; every other tool is denied |

Choose the agent name beside the send arrow to open **Agent settings**. Use **Model** to enter a model ID supported by the chosen agent, or leave it blank for the agent default. Claude Code, Codex, and Antigravity offer **Effort**. OpenCode takes a provider-specific variant as part of the model ID, such as `provider/model#variant`. Start a new chat before changing these settings.

Type **@** or choose the **@** button to attach a class, attribute, relation, enum, enum value, record, or saved question. For example, select `Customer / cust-ada` to ask about that person's record. Use `document:` to search filenames in the ingested document index. Chat sends the first 4,000 characters of each selected document. Document search supports ingest indexes up to 16 MiB. These references supply context, and the agent's Lattice tools can still read the wider project. Type **/** or choose the lightning bolt to fill a draft for a common task such as comparing records.

Use the **+** button to attach up to five UTF-8 text, Markdown, YAML, JSON, JSONL, or CSV files totaling 256 KiB. Inspect or remove them before sending. The selected contents go to the agent with the message.

Choose **Ask** beside an item, or use **Select items** to select up to 12 items from the ontology, graph, records table, links, and questions. **Ask**, **Compare**, and **Suggest change** open a separate conversation with its own agent, model, and effort. Selection chat starts with the main chat settings and has its own transcript. Closing it leaves the main chat and its draft in place. One agent can run at a time.

A record selected from an **As of** view carries its date. Historical selection conversations can answer questions, and their MCP connection has suggestions disabled. The agent can still read the wider project, so check the selected items before sending.

Above each answer, open **Used 3 tools, read 2 records** to see what it rests on: the searches the assistant made, the filters it used, and the records it got back. Choose a class or a record there, or an underlined name in the answer, to open it in the project. Lattice takes this list from the tool calls themselves, not from what the assistant says it did, and it links a record only when the assistant really read it. Antigravity reports only the names of its tools, so its answers link to classes but not to records.

Chat replies support basic Markdown. Each answer has icons to copy it or fork from it. A fork keeps the conversation up to that answer and continues in a new agent session, so you can try a different follow-up; choose **Original** or a fork at the top to switch. The new session receives the messages and answers, but not earlier attachments or attached project items, so add those again if you need them. Open **Suggestions** in the project or selection popup to review and apply a proposal.

**Stop** ends the agent's answer. **New chat** forgets the conversation in the page; the agent may keep its own history.

## Privacy

Only your machine can reach the page. The address holds a token made for that run: anyone who has it while the command runs can read and change your project and use your assistant, so do not share it.

The command keeps the whole project in memory, about as much as `lattice check-data` uses.

## Next

[Save a question](testing.md) so that it shows on the Questions page.
