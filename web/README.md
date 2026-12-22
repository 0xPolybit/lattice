# Lattice website

The repository landing page and documentation site are a Vite + React site. It follows the [design system](../DESIGN.md): Tailwind CSS, locally bundled Manrope and Geist Mono, shadcn-style components, and `marked` to render the Markdown guides from `docs/` at build time.

## Run locally

Requirements: Node.js 20.19 or newer and npm.

Run:

    npm ci
    npm run dev

Create a production build with `npm run build` and preview it with `npm run preview`. The landing page is at `/` and the documentation starts at `/docs/`. During development and preview, the SPA handles `/docs/<guide>/` routes directly. The production build's `scripts/postbuild.mjs` copies `index.html` into each static docs route and writes `404.html` so GitHub Pages can serve direct links without a router.

## Documentation

`docs/*.md` and `docs/README.md` are the single source of truth for the documentation. The site imports them at build time, turns the guide list in `docs/README.md` into the sidebar, adds a table of contents from each page's headings, and rewrites relative links between guides to `/docs/<guide>/` routes. Relative links to repository files and unrendered docs (such as archived material under `docs/later/`) point to GitHub. Fenced code blocks render through the AffectUI Code Block.

## Base path and deployment

`VITE_BASE` sets the public base path (default `/`). `.github/workflows/pages.yml` builds with `VITE_BASE=/lattice/` for the default GitHub Pages project address and deploys `web/dist` on pushes to `main`. For a custom domain, change that workflow value to `/` (or configure a `CNAME` file and keep the matching base).

The shop demo runs the explorer page over two snapshots taken from `lattice explore` (`src/demoApi.ts` answers its requests). To refresh them after changing the shop fixture or CLI output, run `python scripts/capture_shop_demo.py --binary path/to/lattice` from the repository root. Core CI checks that the committed capture matches the installed CLI. A [14-second MP4](../assets/brand/shop-checks.mp4) shows the same workflow for launch posts.

## Design and third-party components

See the [design system](../DESIGN.md) and THIRD_PARTY_NOTICES.md. The brand guide is ../docs/branding.md; its SVG marks live in ../assets/brand/. The code block is copied from https://github.com/flohoeller/affectui, pinned to commit 8578488f55a905fd9707ae38783ec2dfef5e2f3b (MIT, vendor/affectui/LICENSE).
