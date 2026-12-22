# Polish plan

A working plan for the `polish` branch. Delete this file before merging. Nothing here is implemented yet.

**Goal:** fix what is broken or misleading, then make the website, docs, and explorer feel finished. No new features, no new dependencies, no new look: [DESIGN.md](DESIGN.md) stays the authority.

The design advice comes from seven posts by Charles Liu (sources at the end), 100 rules in total. The last section says which are used and which are not.

## What is already good

Checked, so no work is planned: all relative links and anchors in 33 Markdown files resolve; text contrast is at least 5.2:1 in both themes; reduced motion is respected; theme colours need no script, so there is no flash; logo images have sizes; CI builds the site and checks that the committed explorer is current.

## Step 1. Fix real defects

Found by reading the code. Reproduce each one before fixing it.

| Where | Problem | Fix |
|---|---|---|
| `web/src/DocsPage.tsx`, `DocsSearch.tsx` | A failed page download is never caught, so "Loading…" stays forever | Say what failed and show **Try again** |
| `web/src/App.tsx` | If the demo's download fails, nothing catches it and the whole home page goes blank | A small error boundary around the demo, with **Try again** |
| `web/src/explorer/Explorer.tsx` | "No records to show." appears while the first graph is still loading | A loading state; show the empty message only after a reply |
| same | If a record cannot be loaded, the pane says "Select a record", as if nothing was chosen | "This record did not exist on that date", or the error |
| same | An old request that fails late can put an error over newer results | Ignore replies from old requests, errors included |
| `explorer/App.tsx`, `Pages.tsx` | Errors have no retry next to them, and a failed first load has no button at all | **Try again** beside every error, using the existing refresh |
| `explorer/Graph.tsx` | A cancelled touch leaves the graph stuck in dragging; phones cannot pinch to zoom | Handle `pointercancel`; pinch with two pointers |
| `web/src/Markdown.tsx`, `web/vendor/affectui` | YAML, the language Lattice is written in, has no syntax colours. PowerShell is also plain | Add a small YAML rule set; map PowerShell to the shell rules |
| `web/src/index.css` | The orange focus ring is 2.97:1 on the light page; 3:1 is the minimum | Use `--link` for the ring, as the explorer does |
| same | The fallback code block is still the old navy (`#111a28`) | Use the current code colours |

**Check:** block the download in the browser for each failure case; use the explorer on a phone-sized touch screen.

## Step 2. Interaction and motion, shared by all three

Put shared values in `tokens.css`: one ease-out curve, one ease-in-out curve, and two durations (150ms and 200ms). Then:

- **Buttons** press to `scale(0.97)` in 150ms. This confirms the tap, including on phones, where the grey tap flash is turned off.
- **Hover styles** go inside `@media (hover: hover) and (pointer: fine)`, so they do not stick after a tap.
- **Touch targets** reach 44px through an invisible `::before`; the visible size does not change. Applies to header links, install tabs, the search button, explorer buttons, and graph tools. Neighbouring areas must not overlap.
- **Phones:** 16px text in every input, so iOS does not zoom in; `touch-action: manipulation` on buttons; `overscroll-behavior: contain` on the search list, docs drawer, and explorer panes; `enterkeyhint="search"` on search fields.
- **Docs menu and "On this page"** open smoothly with `interpolate-size: allow-keywords`. Browsers without it just open them.
- **No motion** for docs search (opened by keyboard, used often), the graph layout, table rows, or page changes.

Add these rules to DESIGN.md, replacing its one-line motion rule.

**Check:** light, dark, and reduced motion at 390, 768, and 1440px; keyboard only; no sideways scrolling at 390px.

## Step 3. Website

1. **Order.** Hero, demo, how it works, what an ontology is, install, benchmarks. Install currently comes last, below two tables of numbers.
2. **Benchmarks.** Keep the three-tool comparison and the headline number visible. Put the old-build-versus-new-build table inside a "Show all measurements" disclosure. Keep the caveats visible.
3. **Navigation.** Five links wrap awkwardly on phones. Keep Demo, How it works, Benchmarks, and Docs, with Docs last where it is easiest to find.
4. **One orange element per screen,** as DESIGN.md already asks. "Mark shipped order as pending" is the demo's main action and keeps the orange; check nothing competes with it.
5. **Demo.** Name the reward first: "Change one status and watch a correct answer turn wrong."
6. **Sharing.** Add Open Graph and Twitter tags, a 1200×630 image made from the existing mark and tagline, and canonical links, for the home page and each docs page.
7. **Without JavaScript.** Docs pages already contain their text; the home page is empty. Put its heading, lead, and main links in the HTML.
8. **Size.** The home page downloads the docs search and drawer code (main script 426 KB before compression). Load the docs page separately, as the demo already is.
9. **Skip link** to the main content, on the home page and docs.
10. **Type.** Reserve the bold width on tabs so they do not shift; underline offset 0.2em; `text-box-trim` on buttons where supported; curly quotes in prose, never in code.

**Check:** build with `VITE_BASE=/lattice/`, read the generated HTML, compare script size before and after.

## Step 4. Docs

**The words**

- `import.md` says a million rows needs about 4 GB. That predates the performance work: 200,000 rows into 200,000 records now peaks at 479 MiB. Measure one million again and write the result.
- Mark every unreleased feature the same way. `explore` is marked in three places, but not in `cli.md` or at the quickstart's link.
- Run every command in the quickstart and tutorial against the release build and compare the output shown.
- Give each guide the same shape: what you will do, a shop example, the reference table, then "Next". Several guides end without a next step.
- Add a short "Common problems" part to `install.md` and `records.md`, using the CLI's real messages.
- Quickstart: show where the reader is ("Step 2 of 5") and end by naming what they built.

**The pages**

- A link button on each heading, to copy its address.
- Highlight the current section in "On this page".
- Search: highlight the matching word, open the page at the matching section, show ⌘ K on a Mac, and suggest three pages when nothing matches.
- Long words and code in tables wrap instead of widening the page. No automatic hyphenation: it would break command and field names.

**Check:** the link check used for this plan, the commands above, and a read-through at 390px.

## Step 5. Explorer

It ships inside the CLI, so: plain CSS and React only, and the built script stays within 5% of today's 257 KB.

- **First view:** the first failing check or question leads with a link to it. If everything passes, one quiet line says so.
- **Selection:** the selected row, node, and class share one style with a small orange mark.
- **Graph:** state that double-click shows links. The button in the details pane already does this, but nothing mentions the shortcut.
- **Details:** readable dates (exact time on hover); long IDs shortened in the middle, so both ends stay visible, with the full ID on hover and when copied.
- **Empty states** say what to do next, with the command: no records → `lattice add record`; no questions → a link to the testing guide.
- **Narrow screens:** the graph comes before the class list; today the reader scrolls past every class first. The class list becomes a disclosure.
- **Tables:** the header row stays in view while scrolling; numbers align right.

**Check:** the shop project, an empty project, one with errors, and one with 5,000 records. Rebuild and commit `crates/lattice-ontology/explorer/`.

## Step 6. Code and CLI

- `lattice show Ordr` suggests 'Order', and so does `import --as`, but `lattice query Ordr`, `--where stats=paid`, and `show-record Ordr` suggest nothing. Use the existing `names::closest` there, and in `link` if it lacks it. Add tests.
- `lattice check` outside a project prints `.\ontology.yaml`; other commands print `ontology.yaml`. Use one message.
- `lattice --help` lists 23 commands in one flat list. Group them as `cli.md` does.
- Split `report.rs` (2,575 lines) and `draft.rs` (1,774) into modules, moving code only. A separate commit each, with no behaviour change, so that it is easy to review.
- `scripts/PERFORMANCE.md` candidates (MCP reopening the project per call, whole-file ingestion) stay out: they need measurements first and are not polish.

**Check:** `python scripts/test_local.py`, clippy, fmt, export goldens unchanged, both bindings build.

## Step 7. Final pass

Update DESIGN.md, the changelog, and AGENTS.md where behaviour changed. Review the whole diff once. Delete this file.

## Order and commits

Steps run in order; each is one or more commits, pushed to `polish`. Steps 1 and 6 fix behaviour and are worth doing even if the rest is cut. If time is short, drop in this order: splitting the large files, "On this page" highlighting, the home page without JavaScript.

## Decisions for the owner

1. **Release v0.2.0 after this?** Recommended: yes. The site shows an explorer and benchmarks that the download does not contain. A release removes every "until then" note, which no wording can.
2. **Move install above the benchmarks?** Recommended: yes.
3. **Split the two large Rust files here?** Recommended: yes, last, as separate commits. It has no visible effect for users.

## How the 100 rules are used

| Post | Used | Not used, and why |
|---|---|---|
| [20 animation rules](https://www.instagram.com/p/DgQVS1SR235/) | Press scale, under 300ms, ease-out, custom curves, hover only with a mouse, 44px targets, no motion on keyboard actions or things used all day | Tooltips, popovers, staggered entrances, arcs, blurred crossfades: we have none, and DESIGN.md allows motion only for a change. Rolling digits: the demo score already does this |
| [10 interface rules](https://www.instagram.com/p/DgQVFa-RMeZ/) | Error with retry, 44px targets, Open Graph image | Forms and submit buttons: there are none. Theme flash, image sizes, toast timers: already handled |
| [20 psychology effects](https://www.instagram.com/p/DgK53zbSRlh/) | Reciprocity: a working demo before installing. Curiosity: the demo's question. Progress and ownership: quickstart steps | Scarcity, fear of missing out, loss aversion, decoys, anchoring, streaks, variable rewards, status. These pressure people, need claims we cannot support, or suit paid products. They would cost trust with developers |
| [20 UX laws](https://www.instagram.com/p/DgDL0qsR_uD/) | One element stands out, progressive disclosure, first and last positions, recognition over recall, teaching in context, sensible defaults, grouping | The rest are general principles with no separate task |
| [10 mobile rules](https://www.instagram.com/p/Df5BJdDxpDX/) | 16px inputs, tap highlight, `touch-action`, contained scrolling, search key | Codes, email, number fields, carousels: there are none |
| [10 animation rules](https://www.instagram.com/p/Df2jIVJxcTM/) | Press feedback, smooth disclosures, animate transforms only | Shaking, steppers, carousels: there are none. Drawer flicks: Vaul handles them |
| [10 typography rules](https://www.instagram.com/p/Dfzq7tSSEER/) | Stable tab width, text box trim, underline offset, curly quotes, middle truncation. `clamp()` headings are already used | Hyphenation breaks technical names. Small-caps acronyms clash with sentence case. Superscripts and card clamps: there are none |
