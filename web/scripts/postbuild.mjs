import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, posix, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { marked } from "marked";

const webRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const dist = join(webRoot, "dist");
const index = join(dist, "index.html");
if (!existsSync(index)) {
  console.error("dist/index.html is missing; run vite build before postbuild");
  process.exit(1);
}

// GitHub Pages serves static files. Give every docs route its own index.html, holding that page's
// title, description, and text, so that it can be read without running the script. 404.html covers
// unknown paths.
const docsDist = join(dist, "docs");
const docsSource = resolve(webRoot, "..", "docs");
const home = readFileSync(index, "utf8");
// An unknown address is not a copy of the home page.
writeFileSync(join(dist, "404.html"), home.replace(/\s*<link rel="canonical"[^>]*>/, ""));
// The no-script text is about the home page only.
const template = home.replace(/\s*<noscript>[\s\S]*?<\/noscript>/, "");
const site = "https://0xpolybit.github.io/lattice/";
const base = process.env.VITE_BASE ?? "/";
const github = "https://github.com/0xPolybit/lattice";

const escape = (text) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");

function route(target) {
  const [path, hash] = target.split("#");
  const anchor = hash ? `#${hash}` : "";
  if (/^[a-z][a-z0-9+.-]*:/i.test(target) || !path) return target;
  if (path === "README.md") return `${base}docs/${anchor}`;
  if (/^[^/]+\.md$/.test(path) && existsSync(join(docsSource, path))) {
    return `${base}docs/${path.slice(0, -3)}/${anchor}`;
  }
  return `${github}/blob/main/${posix.normalize(`docs/${path}`)}${anchor}`;
}

let routes = 0;
for (const file of readdirSync(docsSource)) {
  if (!file.endsWith(".md")) continue;
  const slug = file.slice(0, -".md".length);
  const markdown = readFileSync(join(docsSource, file), "utf8").replace(/^(#\s+)\d+\s*·\s*/, "$1");
  const title = markdown.match(/^#\s+(.+)$/m)?.[1].trim() ?? slug;
  const description = markdown
    .split(/\r?\n\r?\n/)
    .map((block) => block.trim())
    .find((block) => block && !/^[#>|`\-*\d]/.test(block))
    ?.replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/[*`]/g, "")
    .replace(/\s+/g, " ")
    .slice(0, 180);
  const html = marked
    .parse(markdown)
    .replace(/\bhref="([^"]*)"/g, (_match, target) => `href="${escape(route(target.replace(/&amp;/g, "&")))}"`);
  let page = template
    .replace(/<title>[^<]*<\/title>/, () => `<title>${escape(title)} – Lattice</title>`)
    .replace('<div id="root"></div>', () => `<div id="root"><main class="docs-prerender">${html}</main></div>`);
  if (description) {
    page = page.replace(/(<meta\s+name="description"\s+content=")[^"]*"/, (_match, start) => `${start}${escape(description)}"`);
  }
  const url = `${site}docs/${slug === "README" ? "" : `${slug}/`}`;
  page = page
    .replace(/(<link rel="canonical" href=")[^"]*/, (_match, start) => start + url)
    .replace(/(<meta property="og:url" content=")[^"]*/, (_match, start) => start + url)
    .replace(/(<meta property="og:title" content=")[^"]*/, (_match, start) => `${start}${escape(title)} – Lattice`);
  if (description) {
    page = page.replace(/(<meta property="og:description" content=")[^"]*/, (_match, start) => start + escape(description));
  }
  const folder = slug === "README" ? docsDist : join(docsDist, slug);
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, "index.html"), page);
  routes += 1;
}
console.log(`Wrote static docs routes (${routes} pages plus 404 fallback).`);
