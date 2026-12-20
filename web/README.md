# Lattice website

The repository landing page is a Vite + React site. It uses Tailwind CSS for layout, locally bundled Geist fonts, and source components from AffectUI.

## Run locally

Requirements: Node.js 20.19 or newer and npm.

Run:

    npm ci
    npm run dev

Create a production build with npm run build and preview it with npm run preview.

The export preview reads the shop example and generated golden files from the repository. Run the site from this checkout so those imports remain available.

The shop demo replays two states captured from Lattice. To refresh them after changing the shop fixture or CLI output, run `python scripts/capture_shop_demo.py --binary path/to/lattice` from the repository root. Core CI checks that the committed capture matches the installed CLI. A [14-second MP4](../assets/brand/shop-checks.mp4) shows the same workflow for launch posts.

## Design and third-party components

The brand is documented in ../docs/branding.md; its SVG marks live in ../assets/brand/.

The Code Block and Button components are copied from https://github.com/flohoeller/affectui, pinned to commit 8578488f55a905fd9707ae38783ec2dfef5e2f3b. AffectUI is MIT licensed; see THIRD_PARTY_NOTICES.md and vendor/affectui/LICENSE.
