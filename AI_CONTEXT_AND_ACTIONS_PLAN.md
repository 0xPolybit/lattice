# Chat, mentions and selection actions

Based on main at 18240cf · 23 December 2026

## Implementation progress

The first change includes the centered chat composer, model and effort settings, text attachments, searchable class, enum and record references, and slash actions that fill drafts. Model IDs use a text field. The explorer tests use a stand-in agent to check arguments, resume, attachments and reference resolution. Live model combinations still need trials.

The selection popup now works from the graph, records table, ontology, links and questions. It uses an independent conversation, a shared run limit, and the existing proposal review dialog. Historical selections retain their date and use an MCP configuration with proposals disabled. The composer also supports more project references including bounded excerpts from ingested documents, grouped tool activity, and basic Markdown replies with no remote resources.

Still open for separate trials are live model and effort combinations, provider-native images and PDFs, and additional executable plugins. The current picker attaches references as removable chips. The popup opens as a centered dialog on desktop and a bottom sheet on phones.

A shop owner should be able to select two orders, ask “Why is only one waiting for payment?” and return to the same graph without losing a draft in Chat. The same person can ask Chat to “Add a phone number to @Customer” and review the proposed YAML before saving.

## What works today

Reviewed [Chat.tsx](web/src/explorer/Chat.tsx), [api.ts](web/src/explorer/api.ts), [chat.rs](crates/lattice-ontology/src/explore/chat.rs), [server routes](crates/lattice-ontology/src/explore/mod.rs) and [explorer styles](web/src/explorer/explorer.css).

| Capability | Current explorer | Proposed behavior |
| --- | --- | --- |
| Agent | Claude Code, Codex or OpenCode when installed. Switching clears the conversation. | Confirm before replacing a nonempty thread. Preserve unsent text. |
| Model and effort | Neither is selectable. Send accepts agent, message and consent. The CLI picks defaults. | One shared picker in Chat and the selection popup, independently adjustable. |
| Project context | Free text and agent-initiated MCP queries | Searchable references, visible selection and precise record IDs |
| Attachments | No file control | Explicit local text attachments first, native media only where verified |
| Thinking | Generic working message and tool names. The agent may reason internally. | Model-specific effort and a compact activity log. Never infer hidden reasoning or show raw internal traces. |
| Plugins | No selector. Claude user hooks and plugins can still load. Codex ignores user config. OpenCode restricts tools to Lattice. | Show active access limits. Keep additional executable integrations opt-in and separate from project references. |
| History | One in-memory conversation per explorer server, shared across tabs. Plain text replies. | Keep existing Chat, add independent temporary selection sessions. |

## Design direction

The current chat stretches across the pane, leaves short answers at the far left, repeats the agent name, and separates model context from the send button. The tool log competes with answers. Scrolling follows every update even when someone is reading an earlier reply. Suggestions sit above the whole page and can push work out of view.

Use a centered reading column with a single composer. Keep the existing navigation. Give the conversation the space currently spent on repeated chrome.

### Online references and decisions

Reviewed the live examples and documentation on 23 December 2026. These are references for behavior and layout. No components or dependencies are being added.

| Reference | What to take into Lattice |
| --- | --- |
| Beautiful UI [Chat](https://www.beautifului.dev/#chat-composer), [Prompt Bar](https://www.beautifului.dev/#prompt-bar) and [Tool Chips](https://www.beautifului.dev/#tool-chips) | Put context, multiline input, agent settings and Send inside one surface. Collapse several tool calls into one readable status. Skip animated loaders, avatars and decorative gradients. |
| Beautiful UI [Selection Actions](https://www.beautifului.dev/#selection-actions) and [Context Cards](https://www.beautifului.dev/#context-cards) | Show a small action strip beside a selection. Let people inspect sources without flooding the transcript with record JSON. |
| VS Code [context picker](https://code.visualstudio.com/docs/chat/copilot-chat-context) and [inline and quick chat](https://code.visualstudio.com/docs/chat/inline-chat) | Offer a visible Add context button alongside the keyboard trigger. Keep a local question anchored to what was selected. Lattice keeps the popup separate even on follow-ups. |
| [Base UI combobox](https://base-ui.com/react/components/combobox), [cmdk](https://github.com/dip/cmdk) and [Vaul](https://vaul.emilkowal.ski/) from DESIGN.md | Study multiple selection, grouped keyboard search and bottom drawers. Reproduce the required interactions using the explorer's existing primitives. |
| [assistant-ui Thread](https://www.assistant-ui.com/elements/thread) and Vercel [Prompt Input](https://elements.ai-sdk.dev/components/prompt-input) and [Tool](https://elements.ai-sdk.dev/components/tool) | Follow new output only at the bottom, group tool activity, preview and remove attachments, show clear pending and error states. Vercel flags a migration on these pages. Avoid coupling the explorer to that package. |

[Beautiful UI's license page](https://www.beautifului.dev/license) currently lists MIT, resolving the open reference in [DESIGN.md](DESIGN.md). Verify specific assets and notices before any future reuse. The embedded explorer stays on React, plain elements, CSS tokens and its existing graph code.

### Desktop layout

```text
 Chat · shop                       Suggestions (1)    New chat

             Why is this order still pending?    [Order · ord-100]

        Checked 1 order and its customer                         ▸
        The order is marked pending. …
        [Open ord-100]                         [Copy answer]

        ┌────────────────────────────────────────────────────────┐
        │ [Order · ord-100 ×] [OrderStatus ×]                    │
        │ Ask about these items…                                 │
        │ +   @   /            Codex ▾   Default ▾   High ▾   ↑  │
        └────────────────────────────────────────────────────────┘
```

- Header holds project, pending count and New chat. Open the existing review flow from the count or a suggestion linked to a reply. Keep suggestions discoverable on other pages. Associate by proposal ID when available, never by arrival time.
- Empty state uses a short question and two examples drawn from the open project. Choosing one fills a draft. No onboarding wall. Show installation help if no agent is present.
- Use a fluid column capped at 760px with 24px desktop gutters. Assistant replies sit directly on the page, 65–72 characters per line. User messages use a compact right-aligned neutral surface. Render paragraphs, lists, inline code and fenced blocks safely. Disable raw HTML and remote embeds. Keep tool text and file names as text.
- Pin the composer inside the pane. Grow to six lines, then scroll internally. Removable references and files above the text, controls below. Show agent limits next to consent before first send and under an access disclosure afterward. Send becomes Stop during a run. Preserve drafts across navigation and failures.
- Follow output only near the end. Otherwise show Jump to latest. Keep partial output after Stop. Show the failing operation, a short explanation and a user-triggered retry. No automatic paid retries.
- Follow DESIGN.md and [tokens.css](web/src/tokens.css). Manrope, system mono for IDs and code, 4px spacing increments, 16px panels, pill actions, 1px borders and shadows only on floating elements. One orange primary action with dark text. Use the link token for active text. Selected rows match the main sidebar with no left stripe.
- At 390px use 12px gutters, a full-width composer above the soft keyboard and one compact settings button showing model and effort. Open pickers and selection chat as bottom sheets. Keep 44px touch targets, 16px fields, visible focus, reduced motion and both themes. No horizontal page scroll.

## References in a message

Use **@ for all project items**, **/ for actions** and leave **#** alone for Markdown headings, issue numbers and IDs. One searchable picker means people need not memorize which symbol means which item.

1. Type @ at a word boundary or press Add context. Group matches by classes, attributes, relations, enums, enum values, records, links and saved questions. Include ingested document references once a bounded excerpt reader exists. Support filters such as @record:ord and @enum:status. Do not trigger inside email addresses or code.
2. Show kind, parent and ID, for example Class · Customer, Attribute · Customer.email, Record · Customer / cust-ada, Enum value · OrderStatus.pending. Rank exact names first. Search records on demand with a short debounce, cancel stale requests and cap results per group. Never preload entire logs.
3. Arrow keys navigate, Enter inserts, Escape dismisses. Respect IME composition. Keep a plain textarea with selected items in a removable row. Insert a readable reference at the caret and store its typed identity separately. Removing a reference clears its binding. Unselected typed words stay plain text. Allow the same label in different classes.
4. / at the start of a prompt offers Explain, Compare, Check, Summarize and Suggest a change. Filter by selection. These fill editable prompts and never execute shell commands. Enter sends only when pickers are closed. Shift+Enter adds a line.
5. Resolve references on the server against current project data. Include class and ID, schema path or question number plus content fingerprint, and the selected date for historical records. Keep decimals as authored. Show the resolved scope before sending. If an item moved, changed or disappeared, ask for reselection or refresh. Never substitute a similarly named item.

## Ask from the GUI

- Add Ask beside the selected record or definition, and a keyboard-accessible selection mode for graph nodes, table rows, classes, attributes, relations, enums, values, links and questions. Preserve existing click-to-inspect and graph drag. Checkboxes support touch and keyboard. Shift selects a range of visible rows. Keep a visible count with Clear and Ask. Do not silently include hidden pages.
- A single Ask opens a small anchored popup. Multiple selection shows a compact strip with Ask, Compare and Suggest change. Open the same popup from that strip. Flip or dock it if it would cover the selected object. Return focus and preserve graph position, filters and selection on close.
- Show the selected items, prompt, agent, model, effort and attachments. Start with Chat's current settings as a copy. Changing them never resets Chat. Allow follow-ups in the popup, Stop, Copy and Review. Historical selections are for questions only. Label the timestamp.
- Give every popup a fresh server-generated session ID, agent session, working folder, transcript and process handle. Never resume the main agent session. Freeze selection for its lifetime. On close, stop a running task after confirmation, drop its in-memory state and clean up Lattice-created temporary files. Expire abandoned sessions. Provider history may persist. Submitted suggestions remain in the project's review queue.
- For the first version allow one running agent at a time per explorer. If Chat is busy, keep the popup draft and say where the active run is. Never stop another run implicitly. Scope read, send, new and stop to their own session, including across tabs.
- Explain the boundary in the UI. A fresh conversation isolates history. A selection focuses the question but existing MCP tools can read the project. Do not label it “only these records.” A future restricted mode would need scoped tools and verified agent access limits.

## Models, effort, files and plugins

Local evidence comes from installed CLI help, without sending prompts or inspecting account configuration. Check both first turn and resume before enabling each option.

| Installed agent | Candidate controls | Limits to verify |
| --- | --- | --- |
| Claude Code 2.1.353 | --model and --effort. Help lists low, medium, high, xhigh and max. | Model support varies. --file expects remote file IDs. It is not a local picker. Do not load arbitrary plugin directories. |
| Codex 0.179.0 | exec and exec resume expose --model, -c model_reasoning_effort and --image. | Verify valid levels per model and attachment behavior with the existing read-only settings. |
| OpenCode 2.3.2 | run --model provider/model#variant and --file. | A variant is provider-specific. --thinking displays blocks and does not set effort. Do not forward private reasoning. |

- Always provide Agent default. Offer known local choices when available and an explicit model ID field where supported. No silent provider discovery or fallback to a different paid model. Validate on the server, pass separate arguments, and preserve the existing permission flags. Never accept arbitrary CLI options from the browser.
- Hide unsupported controls with an explanation in agent details. Keep the visible selection accurate on resume. If a change requires a new conversation, explain that before switching. Use real tool events and provider-supplied public summaries for activity. Never fabricate reasoning or progress.
- Start with explicit UTF-8 text, Markdown, YAML, JSON, JSONL and CSV via file picker or drop. Show name, size, excerpt and remove action. Proposed starting limits are five files, 256 KiB total and a 1 MiB serialized request including context. Reject oversized or binary inputs clearly. Recheck limits server-side. No path-based reads, silent truncation, permanent ingestion or automatic network fetch. Show what leaves the computer and require consent before sending. Treat contents as untrusted data. Explain that earlier messages may remain in the agent session.
- Later, trial images and PDFs per agent. Only offer verified types. Keep temporary files isolated to the run and remove them on success, failure and cancellation.
- Separate built-in slash actions, existing Lattice ingestion plugins and agent extensions. Start with an access summary and Lattice MCP tools. A future plugin picker should identify the exact configured integration, permissions and data sent. Require explicit per-run selection for unsandboxed execution. Defer any extension that can bypass human review or cannot be isolated. Never install or enable arbitrary plugins from chat.

## Implementation sequence and checks

1. **Validate capabilities.** Extend the stand-in agent tests in [explore.rs](crates/lattice-ontology/tests/explore.rs) for command arguments, resume, errors and cancellation. Trial installed agents on a copied shop only with consent. Record supported combinations. No hosted calls by default.
2. **Redesign Chat.** Extract a shared composer, transcript and activity disclosure from Chat.tsx. Add model and effort metadata to the agents route and optional validated settings to Send. Keep defaults compatible. Verify scrolling, draft preservation, consent, no-agent and failure states.
3. **Add context.** Reuse explorer project, design, records and question APIs. Add typed references and server-side resolution, bounded attachment handling and local slash templates. Test duplicate names, renamed items, long decimals, literal @, stale results and invalid uploads.
4. **Add isolated actions.** Separate consent for the current explorer run from per-conversation state. Keep current Chat routes for the main thread and scope popup requests by session ID. Reuse existing host, origin, token and read-only checks. Test that closing a popup cannot change Chat history, settings, pending draft or process.
5. **Connect proposals and polish.** Reuse propose_changes and the existing review dialog. Verify a proposed Customer.phone field changes no project file before Apply. Confirm stale previews fail. Test keyboard, touch, both themes, 390px, 768px and desktop. Check the read-only demo and embedded bundle size. Update user guides and rebuild embedded assets only during implementation.
6. **Optional integrations.** Ship native media or plugin controls separately after validating permissions, cleanup and provider-specific behavior.

Release checks should include Rust tests with optional features, Clippy, formatting, the full local core CI command and the website build. The decisive manual test is to leave a draft in Chat, compare two orders in a popup with different settings, review a suggestion, close the popup and resume the original conversation unchanged.
