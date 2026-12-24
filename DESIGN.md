# Lattice design system

For the website, the docs, and the explorer (`lattice explore`). **Minimalist, rounded, professional:** one accent colour, one typeface, plenty of space, no decoration that does not help a reader.

The values live in [web/src/tokens.css](web/src/tokens.css). Change them there, not in a component.

## Colour

Both themes follow the reader's system setting. Variable names are shadcn/ui's, so copied components work unchanged.

| Variable | Light | Dark | Use |
|---|---|---|---|
| `--background` | #FFFFFF | #0C0C0C | Page |
| `--card` | #FFFFFF | #151515 | Dialogs, the explorer's sheet |
| `--panel` | #F7F7F7 | #151515 | Code blocks, drawings, quiet links |
| `--foreground` | #171717 | #F2F2F2 | Text |
| `--muted-foreground` | #666666 | #A3A3A3 | Supporting text |
| `--border` | #E8E8E8 | #262626 | Hairlines |
| `--secondary`, `--accent` | #F1F1F1 | #212121 | Buttons, hover, selection |
| `--primary` | #FF5C00 | #FF5C00 | Primary action, selection marks |
| `--primary-foreground` | #1C0A00 | #1C0A00 | Text on orange |
| `--link` | #B03F00 | #FF8A47 | Orange text: links, current page, focus ring |
| `--pass`, `--fail` | #0B6B3A, #B4232A | #6FD39B, #FF8F94 | Results, always with words |

Rules:

- **Never put white text on #FF5C00.** It is about 3:1. Use `--primary-foreground`.
- **Never set text in #FF5C00 on a light page.** Use `--link`.
- One orange element should lead each screen. Do not use orange for long text or large fills.
- Greys are neutral. Code blocks follow the theme.
- The explorer's graph has its own class colours, chosen to stay apart under common colour blindness, and shows every node as a chip with its name inside. Above 150 nodes it draws squares and names the selected ones.

## Type

**Manrope** (variable, SIL Open Font License) for everything that is read; **Geist Mono** for code, commands, and file names. Both are bundled, so there is no request to a font service. The explorer embeds only Manrope's Latin subset, about 25 KB, and uses the system monospace font.

| Role | Size | Weight |
|---|---|---|
| Home title | clamp(2.5rem, 5vw, 4rem), tracking -0.045em | 650 |
| Docs title | clamp(1.9rem, 3vw, 2.375rem), tracking -0.04em | 650 |
| Section title | clamp(1.75rem, 3vw, 2.25rem), tracking -0.03em | 650 |
| Body | 16–17px, line height 1.6 | 400 |
| Labels and buttons | 0.875–0.95rem | 600 |

Sentence case everywhere. No small label above a heading, and no monospace text that is not code, a command, or a file name.

## Shape and space

- Radius: buttons, search, and navigation items 9–10px; code blocks and panels 14px; dialogs and drawings 18px. A panel inside another has the outer radius less the gap, as in the demo's frame.
- Separate with space first, then a grey fill, then a 1px line. Buttons and panels have no border. Shadows only on things that float: dialogs, drawers, toasts. No colour gradients; a pattern may fade out at its edge.
- Spacing in steps of 4px. Home sections have 64px above and below, 44px on narrow screens.
- The header, the content, and the footer share one width: `--page`, 1200px on the home page and 1320px in the docs.
- The background of the home, AI assistants, and Examples pages is the brand mark's grid, `.lattice` in `index.css`: faint 60px cells behind the first and the last section, lined up with the content's edges, with orange near the pointer and in one streak at a time, which runs between two random points of the first section every few seconds. Full-width `--panel` bands separate sections, with code and drawings on `--background` inside them. Drawings lie on the dots of the explorer's graph. Everything else, and the docs, stay plain.
- Motion shows a change or explains something. See below. Respect `prefers-reduced-motion`.

## Motion and touch

The values are `--motion-out`, `--motion-fast` (150ms), and `--motion-medium` (200ms) in `tokens.css`. Nothing in the interface takes longer than 300ms; the home page's drawings and bars may.

- A button, or a link styled as one, scales to 0.97 while pressed. Full-width rows do not.
- On the home page, what is inside `data-play` moves once, when it is scrolled to: command output arrives line by line, the drawings act out what they show and play again on hover, and each benchmark bar takes the time it measured. Text outside code never waits for a scroll, and nothing loops except the background's streak.
- No motion for what the keyboard drives or is used all day: docs search, the graph layout, table rows, page changes.
- Hover styles go inside `@media (hover: hover) and (pointer: fine)`, so they do not stick after a tap.
- On touch screens every control takes a tap over at least 44px. The website adds an invisible area around the control; the explorer makes its controls taller. Fields use 16px text.

## Components

Own the source, in `web/src/components/ui`, shadcn style: `cva` variants, `cn` to merge classes, Tailwind utilities on the tokens. `web/components.json` lets `npx shadcn add` write there. Before writing a component, pick a library with Emil Kowalski's `pick-ui-library` skill.

| Need | Use | Where |
|---|---|---|
| Buttons | shadcn/ui button | Home, demo |
| Icons | Phosphor, in `explorer/icons.tsx` | Search, docs menu, disclosures |
| Tabs, dialogs, menus, popovers | [Base UI](https://base-ui.com) | Install tabs |
| Command menu | [cmdk](https://cmdk.paco.me) | Docs search, Ctrl or ⌘ + K |
| Bottom drawer | [Vaul](https://vaul.emilkowal.ski) | Docs menu on phones |
| Toasts | [Sonner](https://sonner.emilkowal.ski) | Copy confirmation |
| Changing numbers | [NumberFlow](https://number-flow.barvian.me) | Demo score |
| Code blocks | AffectUI, in `web/vendor` | Home, docs |

[Radix](https://www.radix-ui.com) arrives with cmdk and Vaul. Use Base UI for new primitives so that there is one choice.

The home page shows the product, not pictures of it: the live demo leads, and the workflow uses the shop's own YAML and the CLI's real output. The three drawings in `FeatureArt.tsx` are abstract and use the tokens. When the CLI's messages change, update the output in `App.tsx`.

### Before copying from a gallery

The project accepts only permissive licences (MIT, Apache-2.0, BSD, ISC, and similar; fonts also OFL-1.1). Checked on 2026-12-22; check again before copying.

| Library | Licence | Verdict |
|---|---|---|
| shadcn/ui, Base UI, Radix, Sonner, Vaul, cmdk, NumberFlow, Magic UI | MIT | May be used |
| RareUI | MIT with the Commons Clause and a required visible credit | Not allowed |
| Aceternity UI | No open-source grant found | Not allowed |
| 21st.dev | Set by each component's author | Only a component that states a permissive licence |
| Beautiful UI (beautifului.dev) | Not verified | Verify first; its parts are for AI chat and agent screens |

## The explorer

It is compiled into the CLI, so it stays small: the same tokens and Manrope, plain elements, React, and d3-force. None of the component libraries above.

- The sidebar lies on a light grey, which `explorer.css` sets as `--background` for `.lx`, and the work is on one raised sheet. What is selected opens a panel; nothing is reserved for it while nothing is selected.
- The current row has a grey fill, with no coloured bar at its side. Orange is for the main action, the current page's icon, and the selected node.
- Controls are 32px high with 9px corners and no border. A row shows one or two actions; the others are in its "⋯" menu, a native popover (`Menu.tsx`).
- Icons are [Phosphor](https://phosphoricons.com) regular (MIT), copied into `icons.tsx`. An icon alone needs an `aria-label` and a `title` or a tooltip.
- Text that only explains a control goes into a tooltip or the docs, not beside it.

## Accessibility

Text contrast of at least 4.5:1 in both themes, a visible focus ring, everything reachable by keyboard, no meaning by colour alone, no sideways page scrolling at 390px.

## Mark

A 3-by-3 grid of connected points with a larger orange centre, for the shared model. Files are in `assets/brand/`: `lattice-mark.svg` for light surfaces, `lattice-mark-light.svg` for dark ones, and `lattice-mark-github-dark.svg` on `#0d1117`. Keep one grid cell of clear space. Do not skew, rotate, or add a shadow.

## Voice

- Tagline: "Tests for what your data means." Name the category, ontology, right below it, with an example.
- Say what Lattice does in the first sentence. Use sentence case and short, concrete labels.
- Use the product's words: class, attribute, relation, constraint, check, export.
- State a limit plainly when it changes what a developer can do. Do not describe planned features as available, or claim speed or scale without measurements.
- Prefer examples from the shop over invented customers or usage numbers.
