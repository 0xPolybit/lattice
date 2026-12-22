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

| Role | Colour | Use |
|---|---|---|
| Midnight | #0D1117 | Main dark surface; GitHub Dark canvas |
| Slate | #182437 | Raised code and navigation surfaces |
| Paper | #F4F6F8 | Main text on dark surfaces |
| Ink | #172235 | Text and mark on light surfaces |
| Muted | #AAB5C3 | Supporting text, while keeping readable contrast |
| Rose | #F09ABD | Primary action and the mark's center node |
| White | #FFFFFF | Light surface and high-contrast text |

Rose is the single accent. Keep it to the primary action and a small number of meaningful states. Do not use it for long passages of text.

## Type

Use Geist Sans for headings and body copy. Use Geist Mono only for code, commands, and file formats. Load the Geist font files locally through the npm package so the site does not depend on a third-party font request at runtime.

Use sentence case. Prefer short, concrete labels such as “Read the schema”, “Check the design”, and “Export the model”. Avoid claims about speed, scale, enterprise readiness, or AI capabilities unless the implementation proves them.

## Voice

- Say what Lattice does in the first sentence.
- Use the language of the current product: schema, class, attribute, relation, constraint, check, and export.
- Explain a limitation directly when it changes what a developer can do.
- Prefer examples from the checked-in shop schema over invented customer stories or usage numbers.
- Do not describe planned features as available.

## Website direction

The website uses one recurring visual idea: a domain model as a lattice of connected nodes. The mark, a large graph motif, and the example schema preview all use that same geometry. The site uses a midnight ground, Geist, and rose only for the central node and primary action.

The main interaction is an export preview that switches among real checked-in output formats. Its snippets come from the shop example and golden exports; it demonstrates the existing tool and does not run a browser-side ontology compiler.

