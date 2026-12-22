# Lattice brand

## Position

Lattice is a Rust-first toolkit for designing and checking ontology schemas in YAML, then exporting them to formats and language types that other tools can use. The brand should feel precise and open: a developer tool with a clear model, not an AI service.

**Short description:** An open-source ontology toolkit: tests for what your data means.

**Tagline:** Tests for what your data means. Name the category, ontology, directly below it and define it with an example such as customers, orders, and products.

**Product line:** Define a domain schema once. Check it with the Rust core, then export OWL, SHACL, JSON Schema, Python, TypeScript, or Markdown.

The current product includes schema design, validation, editing, export, JSONL records, local document ingestion, heuristic and model-assisted drafting, and interactive review of evidence-backed proposals. Additional export sources and package resolution remain roadmap work; copy and visuals should not imply those features ship today.

## Mark

The GitHub-dark mark is a compact 3-by-3 grid of connected points. Every line and node is white, with a larger center point for the shared model. Its square canvas uses GitHub Dark's default page color, `#0d1117`, so it sits flush in the repository README and website header. The transparent brand marks retain the rose center.

Use the GitHub-dark mark on a `#0d1117` surface. Use the dark mark on light surfaces. Keep the mark at least one grid-cell wide from nearby type or edges. Do not skew, rotate, or add a shadow.

- GitHub-dark logo: [lattice-mark-github-dark.svg](../assets/brand/lattice-mark-github-dark.svg)
- Dark mark for light surfaces: [lattice-mark.svg](../assets/brand/lattice-mark.svg)
- Light mark for other dark surfaces: [lattice-mark-light.svg](../assets/brand/lattice-mark-light.svg)

The mark uses GitHub Primer's dark default canvas color ([Primer dark palette](https://app.unpkg.com/@primer/primitives@7.15.5/files/dist/json/colors/dark.json)). The geometric references reviewed for this version were [Mola's structural node mark](https://molamodel.com/products/mola-1-higher-education-pack), [FlowMarket](https://flowmarket.social/), and [AI Hypercube](https://aihypercube.tech/). Their regular spacing, connected geometry, and high-contrast treatment informed the direction; Lattice's mark is drawn for this project.

In running text, write the product name as **Lattice**. In the repository slug and package names, preserve their existing lowercase spelling.

## Colour

The site, the docs, and the explorer share the variables in [tokens.css](../web/src/tokens.css) and follow the reader's light or dark setting.

| Variable | Light | Dark | Use |
|---|---|---|---|
| `--bg` | #F4F6F8 | #0D1117 | Page |
| `--panel` | #FFFFFF | #141B26 | Cards and side panes |
| `--text` | #172235 | #F4F6F8 | Text |
| `--muted` | #55637A | #AAB5C3 | Supporting text |
| `--line` | #DCE2E9 | #273245 | Borders |
| `--hover` | #E9EDF2 | #202E42 | Hover and selection |
| `--accent` | #8F3158 | #F09ABD | Rose: links, primary action, current page |
| `--pass`, `--fail` | #0B6B3A, #A3213A | #6FD39B, #FF8FA3 | Results, always with words |

Rose is the single accent. Do not use it for long passages of text. Code blocks stay dark in both themes. The explorer's graph has its own class colours, chosen to stay apart under common colour blindness, and labels every node.

## Type

The site and docs use Geist Sans for headings and body copy and Geist Mono for code, commands, and file formats, loaded from the npm package so there is no third-party font request. The explorer built into the CLI uses system fonts, because the Geist licence is not on the [ADR-013](14-decisions.md) list.

Use sentence case. Prefer short, concrete labels such as “Read the schema” and “Check the design”. Avoid claims about speed, scale, enterprise readiness, or AI capabilities unless the implementation proves them.

## Voice

- Say what Lattice does in the first sentence.
- Use the language of the current product: schema, class, attribute, relation, constraint, check, and export.
- Explain a limitation directly when it changes what a developer can do.
- Prefer examples from the checked-in shop schema over invented customer stories or usage numbers.
- Do not describe planned features as available.

## Website direction

The home page shows the product: the tagline and the ontology definition, then the real explorer running on the shop example, then how it works, what an ontology is, and how to install. The demo marks a shipped order as pending and shows the competency questions failing. It reads a snapshot, not a browser-side compiler.
