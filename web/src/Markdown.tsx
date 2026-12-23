import { createElement, type ReactNode } from "react";
import { marked, type Token, type Tokens } from "marked";
import { CodeBlock } from "../vendor/affectui/code-block-clean";
import { copied } from "./lib/utils";
import { rewriteHtml } from "./docs";

export type TocEntry = {
  id: string;
  text: string;
  depth: number;
};

const LANGUAGES: Record<string, string> = {
  sh: "sh",
  bash: "bash",
  shell: "bash",
  zsh: "bash",
  console: "bash",
  ts: "ts",
  typescript: "ts",
  tsx: "ts",
  js: "js",
  javascript: "js",
  jsx: "js",
  json: "json",
  python: "python",
  py: "python",
  powershell: "powershell",
  yaml: "yaml",
  yml: "yaml",
};

const LANGUAGE_LABELS: Record<string, string> = {
  bash: "Bash",
  console: "Terminal",
  js: "JavaScript",
  json: "JSON",
  powershell: "PowerShell",
  python: "Python",
  rust: "Rust",
  sh: "Shell",
  shell: "Shell",
  text: "Text",
  toml: "TOML",
  ts: "TypeScript",
  typescript: "TypeScript",
  yaml: "YAML",
  zsh: "Zsh",
};

function plainText(tokens: Token[] | undefined): string {
  return (tokens ?? [])
    .map((token) => {
      if ("tokens" in token && Array.isArray(token.tokens)) return plainText(token.tokens);
      if ("text" in token && typeof token.text === "string") return token.text;
      return "";
    })
    .join("");
}

export function slugify(text: string): string {
  const id = text
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[^\p{L}\p{N}\s-]/gu, "")
    .trim()
    .replace(/\s+/g, "-")
    .replace(/-+/g, "-");
  return id || "section";
}

function copyLink(id: string) {
  const { origin, pathname } = window.location;
  void navigator.clipboard.writeText(`${origin}${pathname}#${id}`).then(copied);
}

export function renderMarkdown(
  markdown: string,
  slug: string,
): { content: ReactNode; toc: TocEntry[] } {
  const tokens = marked.lexer(markdown);
  // Curly quotes in prose. Code is a different kind of token, so commands keep straight ones.
  marked.walkTokens(tokens, (token) => {
    if (token.type !== "text" || "tokens" in token) return;
    token.text = token.text.replace(/(\w)'(?=\w)/g, "$1’").replace(/"([^"]+)"/g, "“$1”");
  });
  const used = new Map<string, number>();
  const toc: TocEntry[] = [];
  const content: ReactNode[] = [];

  tokens.forEach((token, index) => {
    if (token.type === "space" || token.type === "def") return;
    if (token.type === "heading") {
      const heading = token as Tokens.Heading;
      const text = plainText(heading.tokens)
        .trim()
        .replace(heading.depth === 1 ? /^\d+\s*·\s*/ : "", "");
      const base = slugify(text);
      const seen = used.get(base) ?? 0;
      used.set(base, seen + 1);
      const id = seen === 0 ? base : `${base}-${seen + 1}`;
      if (heading.depth === 2 || heading.depth === 3) {
        toc.push({ id, text, depth: heading.depth });
      }
      const level = Math.min(Math.max(heading.depth, 1), 6);
      const source = heading.depth === 1 ? heading.text.replace(/^\d+\s*·\s*/, "") : heading.text;
      const inline = rewriteHtml(marked.parseInline(source) as string, slug);
      content.push(
        createElement(
          `h${level}`,
          { id, key: `heading-${index}` },
          createElement("span", { dangerouslySetInnerHTML: { __html: inline } }),
          level > 1 ? (
            <button aria-label={`Copy a link to ${text}`} className="heading-link" onClick={() => copyLink(id)} type="button">
              #
            </button>
          ) : null,
        ),
      );
      return;
    }
    if (token.type === "code") {
      const code = token as Tokens.Code;
      const rawLanguage = code.lang?.trim().split(/\s+/)[0];
      const language = rawLanguage ? LANGUAGES[rawLanguage.toLowerCase()] : undefined;
      const label = rawLanguage
        ? (LANGUAGE_LABELS[rawLanguage.toLowerCase()] ?? rawLanguage)
        : undefined;
      content.push(
        <div className={language === "sh" || language === "bash" ? "doc-code plain" : "doc-code"} key={`code-${index}`}>
          <CodeBlock
            onCopy={copied}
            code={code.text}
            filename={label}
            language={language}
            maxHeight="34rem"
            wrap
          />
        </div>,
      );
      return;
    }
    const html = marked.parser([token]) as string;
    content.push(
      <div
        className="doc-block"
        dangerouslySetInnerHTML={{ __html: rewriteHtml(html, slug) }}
        key={`block-${index}`}
      />,
    );
  });

  return { content, toc };
}
