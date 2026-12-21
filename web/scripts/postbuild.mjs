import { cpSync, existsSync, mkdirSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const webRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const dist = join(webRoot, "dist");
const index = join(dist, "index.html");
if (!existsSync(index)) {
  console.error("dist/index.html is missing; run vite build before postbuild");
  process.exit(1);
}

// GitHub Pages serves static files. Give every docs route its own index.html instead of
// needing a router fallback, and keep 404.html as a fallback for unknown paths.
cpSync(index, join(dist, "404.html"));
const docsDist = join(dist, "docs");
mkdirSync(docsDist, { recursive: true });
cpSync(index, join(docsDist, "index.html"));

const docsSource = resolve(webRoot, "..", "docs");
let routes = 1;
for (const file of readdirSync(docsSource)) {
  if (!file.endsWith(".md")) continue;
  const slug = file.slice(0, -".md".length);
  if (slug === "README") continue;
  const target = join(docsDist, slug);
  mkdirSync(target, { recursive: true });
  cpSync(index, join(target, "index.html"));
  routes += 1;
}
console.log(`Wrote static docs routes (${routes} pages plus 404 fallback).`);
