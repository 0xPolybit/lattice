# 40 · Explorer, website, and docs plan

> **Status:** proposal (2026-12-22). The demo fix and the ontology wording are merged (PR #23). The explorer, docs, and website are done on this branch. The release and the GitHub description and topic are not.

Four parts: say "ontology" where people first meet the project, add a local web interface for looking at an ontology and its records, redesign the docs, and redesign the website around the new interface. Each checkbox group is one or more commits on this branch.

## 1. Fix first

- [x] **The home page demo is unreadable on the live site.** The result card sits in a light section and inherits dark text (`#172235`) on its own dark background (`#182437`), so the card looks empty. Set the card's text colour in `web/src/index.css`. This is worth shipping before the redesign.

## 2. Say what Lattice is: an ontology tool

The README uses the word once, at the end of the feature list. The [positioning plan](38-positioning-plan.md) kept it out of headlines, taglines, and package descriptions. This plan relaxes that rule: keep the plain tagline, and name the category directly below it with a definition.

Proposed README opening:

> **Tests for what your data means.**
>
> Lattice is an open-source ontology toolkit. An ontology is a written definition of the things your business deals with, such as customers, orders, and products, and how they relate. Write yours in YAML, check every record against it, and catch wrong answers before they ship.

- [x] Update the README opening, and move the definition up from the end of Features. Add the explorer to Features only when it works.
- [x] Use the same category wording in the site title and description, the crate, Python, and Node package descriptions, and the [brand guide](branding.md), whose short description is out of date.
- [x] Record the wording change in the positioning plan.
- [ ] Owner step: update the GitHub description and add the `ontology` topic.

## 3. Lattice Explorer: the web interface

`lattice explore` opens a read-only view of the current project in the browser. It runs on the user's machine and needs no account or internet connection.

### Layout

The reference is a three-pane graph explorer (screenshot supplied by the owner; [HelixDB Foundry](https://github.com/HelixDB/helix-foundry)). Use its structure with Lattice's own mark, colours, type, and icons.

| Area | Contents |
|---|---|
| Left rail | Project name and four pages: Explorer, Ontology, Questions, Checks |
| Classes pane | Filter box, each class with its colour and "shown / total" count, then each relation with its count |
| Main pane, top | Records and Graph switch, search box, "as of" date, "22 of 130 records" summary, refresh |
| Main pane, Graph | Records as nodes and relations as labelled arrows; pan, zoom, fit, expand a node, hide a node, clear |
| Main pane, Records | A paged table of one class with filters; the keyboard-friendly equivalent of the graph |
| Details pane | Class, name, ID, every attribute with its type, then links out and links in, each clickable |

The other pages:

- **Ontology:** the same graph and details panes over classes and relations, showing types, required fields, allowed values, and descriptions.
- **Questions:** each competency question as pass or fail, with expected and actual rows. Selecting an unexpected row opens that record in the Explorer.
- **Checks:** findings from `check` and `check-data`, each linked to its class or record.

Questions and Checks are what set this apart from a general graph viewer, so they belong in the first version.

### Not in the first version

Editing, approving drafts, an assistant or chat page, connectors, workspaces, sign-in, a shared or hosted server, and comparing two versions. Changes still go through files and pull requests. Reviewing drafts in the browser is the most likely follow-up, and needs its own decision because it writes.

### How it works

- **Server.** The CLI serves the built page and a small JSON API: project and counts, records by class, one record with its links, questions, and checks. Every route reads through the existing `Project` and record functions, so results match the CLI.
- **Large projects.** Never send the whole dataset. The graph starts with a small sample and expands on request; the table is paged. Hold one loaded snapshot and reload it when the files change, since rebuilding links for each click would be slow at a million records.
- **Page.** React, as in `web/`, with system fonts (the Geist licence is not on the ADR-013 list) and a small permissively licensed layout library (`d3-force`, ISC). Light and dark themes.
- **Packaging.** The built page is embedded in the binary. It has to be committed, because `cargo install --git` has no Node build step. CI rebuilds it and fails if the committed copy is out of date.

### Safety

Records can hold private data, and any website open in the same browser can send requests to a local port. So:

- Listen on `127.0.0.1` only, with no option to change the address.
- Accept only `GET`, reject unexpected `Host` headers, and send no cross-origin headers.
- Require a random token created for each run and included in the URL that opens.
- Show record values as text, never as HTML, and set a content security policy that blocks outside requests.
- Write nothing: no record logs, no index, no lock file, the same rule as the [MCP server](20-mcp-server.md).

### Decision to record

[ADR-008](14-decisions.md#adr-008--local-first) says version 1 needs no server, and the [development plan](18-development-plan.md) rules out a graphical editor and a hosted service. A command the user starts, that only their machine can reach and that cannot edit, stays within the intent of all three. Record it as ADR-024 before writing the server.

### Steps

- [x] ADR-024, and the security guide updated with the rules above.
- [x] `lattice explore`: server, JSON API, and tests for each safety rule, for results matching the CLI, and for leaving the project folder unchanged.
- [x] Page shell, Classes pane, Records table, and Details pane.
- [x] Graph view.
- [x] Ontology, Questions, and Checks pages.
- [x] Committed build and its CI check, a user guide, and a timing on the million-record benchmark in the [benchmark record](phase1-benchmark.md).

## 4. Docs

What is wrong today: guides open with internal notes such as "blueprint only" on features that shipped; page titles carry file numbers ("04 · Schema language"); 47 files, including old plans and verification records, share one sidebar; there is no search; and each page is served as an empty shell filled in by a script that carries every document.

- [x] **Reorganise by what the reader needs.** Start here (what an ontology is, install, quickstart), Guides, Reference, and Concepts. Plans, research, and verification records leave the sidebar and stay reachable from one "Project history" page. Keep file names and URLs so existing links work.
- [x] **Two new pages:** "What is an ontology?" using the shop example, and the Explorer guide.
- [x] **Clean the guides.** Replace status notes with plain statements of what works, checked against the code. Hide file numbers in titles.
- [x] **Split and pre-render.** Write each page's HTML at build time with its own title and description, so it loads quickly and search engines and AI tools can read it.
- [x] **Search, previous and next links, and a working layout on phones.** Search runs in the browser over the pages built with the site, not an outside service.

## 5. Website

- [x] **Lead with the product.** The hero keeps the tagline, adds the ontology sentence, and shows the Explorer instead of a block of YAML. The live demo sits directly under the hero, so it is the Explorer shown there.
- [x] **A live demo.** Run the real Explorer page over a snapshot of the shop example, exported from the same API. Keep the "mark a shipped order as pending" story and show the question failing inside it. This replaces the current text replay.
- [x] **One design system.** The site, docs, and Explorer share colours, type, spacing, and components. Update the brand guide, whose website section describes an export preview that no longer exists.
- [x] **Fewer, less uniform sections:** hero, demo, how it works, what an ontology is, install.
- [x] **Check it.** View every page at phone and desktop widths, in both themes, with a keyboard, and measure text contrast. The unreadable demo card shows why a successful build is not enough.

## Order

1. Demo card fix and the "ontology" wording.
2. Explorer, because the website and docs both show it.
3. Docs.
4. Website.
5. Release as v0.2.0, since `lattice explore` is a new command.

The site redeploys whenever `main` changes, so the redesign goes live when this branch is merged. Merge with the release, or the site will describe a command people cannot install yet.
