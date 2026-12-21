import { marked } from "marked";

export const github = "https://github.com/0xPolybit/lattice";
export const repoRoot = github;
export const base = import.meta.env.BASE_URL;

const rawDocs = import.meta.glob("../../docs/*.md", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

export type DocPage = {
  slug: string;
  title: string;
  content: string;
};

export const docs: Record<string, DocPage> = {};
for (const [path, content] of Object.entries(rawDocs)) {
  const file = path.split("/").pop() ?? path;
  const slug = file.replace(/\.md$/, "");
  const title =
    content.match(/^#\s+(.+)$/m)?.[1]?.trim() ?? slug.replace(/^\d+-/, "").replace(/-/g, " ");
  docs[slug] = { slug, title, content };
}

export function docHref(slug: string, anchor = ""): string {
  const hash = anchor ? `#${anchor.replace(/^#/, "")}` : "";
  if (!slug || slug === "README") return `${base}docs/${hash}`;
  return `${base}docs/${slug}/${hash}`;
}

function splitTarget(raw: string): { path: string; query: string; hash: string } {
  const match = raw.match(/^([^?#]*)(\?[^#]*)?(#.*)?$/);
  return {
    path: match?.[1] ?? raw,
    query: match?.[2] ?? "",
    hash: match?.[3] ?? "",
  };
}

function normalize(parts: string[]): string {
  const out: string[] = [];
  for (const part of parts) {
    if (!part || part === ".") continue;
    if (part === "..") out.pop();
    else out.push(part);
  }
  return out.join("/");
}

export function resolveHref(raw: string, _currentSlug: string): { href: string; external: boolean } {
  const value = raw.trim();
  if (/^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(value)) {
    return { href: value, external: /^https?:/i.test(value) };
  }
  const { path, query, hash } = splitTarget(value);
  if (!path) return { href: `${query}${hash}` || "#", external: false };
  const decoded = decodeURIComponent(path);
  if (decoded.endsWith(".md")) {
    const normalized = normalize(decoded.split("/"));
    if (!normalized.includes("/")) {
      const slug = normalized.replace(/\.md$/, "");
      if (slug === "README") {
        return { href: `${docHref("README")}${query}${hash}`, external: false };
      }
      if (docs[slug]) {
        return { href: `${docHref(slug)}${query}${hash}`, external: false };
      }
    }
    const repoPath = normalize(["docs", ...decoded.split("/")]);
    return { href: `${github}/blob/main/${repoPath}${query}${hash}`, external: true };
  }
  const repoPath = normalize(["docs", ...decoded.split("/")]);
  const kind = decoded.endsWith("/") ? "tree" : "blob";
  return { href: `${github}/${kind}/main/${repoPath}${query}${hash}`, external: true };
}

export function rewriteHtml(html: string, currentSlug: string): string {
  return html.replace(/\b(href|src)="([^"]*)"/g, (_match, attribute: string, value: string) => {
    const resolved = resolveHref(value, currentSlug);
    const safe = resolved.href.replace(/&/g, "&amp;").replace(/"/g, "&quot;");
    if (attribute === "href" && resolved.external && /^https?:/i.test(resolved.href)) {
      return `href="${safe}" target="_blank" rel="noreferrer"`;
    }
    return `${attribute}="${safe}"`;
  });
}

export type SidebarItem = {
  label: string;
  href: string;
  external: boolean;
};

export type SidebarGroup = {
  title: string;
  items: SidebarItem[];
};

function parseSidebar(): SidebarGroup[] {
  const readme = docs.README?.content ?? "";
  const groups: SidebarGroup[] = [];
  let current: SidebarGroup | undefined;
  for (const line of readme.split(/\r?\n/)) {
    const heading = line.match(/^##\s+(.+)$/);
    if (heading) {
      const title = heading[1].trim();
      if (title === "Guides" || title === "Background" || title === "Plans and history") {
        current = { title, items: [] };
        groups.push(current);
      } else {
        current = undefined;
      }
      continue;
    }
    if (!current) continue;
    const item = line.match(/^(?:\d+\.|-)\s+\[([^\]]+)\]\(([^)]+)\)/);
    if (!item) continue;
    const resolved = resolveHref(item[2].trim(), "README");
    current.items.push({
      label: item[1].trim(),
      href: resolved.href,
      external: resolved.external,
    });
  }
  return groups;
}

export const sidebar: SidebarGroup[] = parseSidebar();

export function renderInline(markdown: string): string {
  return marked.parseInline(markdown) as string;
}
