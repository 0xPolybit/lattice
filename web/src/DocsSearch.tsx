import { Command } from "cmdk";
import { useEffect, useState } from "react";
import Icon from "./explorer/icons";
import { LoadError } from "./LoadError";
import { slugify } from "./Markdown";
import { docHref, loadAllDocs, readingOrder, type DocPage } from "./docs";

const listed = new Set(readingOrder.map((item) => item.href));
const shortcut = /Mac|iPhone|iPad/.test(navigator.platform) ? "⌘ K" : "Ctrl K";
// Offered before anything is typed, and when nothing matches.
const suggestions = [
  ["quickstart", "Quickstart"],
  ["schema", "Schema language"],
  ["cli", "Command line"],
];
const plain = (text: string) => text.replace(/\[([^\]]+)\]\([^)]+\)/g, "$1").replace(/[*`>|]/g, "");

/** The first line of text that holds the word, and the anchor of the section it is in. */
function locate(content: string, word: string) {
  let anchor = "";
  let code = false;
  for (const line of content.split("\n")) {
    if (line.startsWith("```")) code = !code;
    const heading = !code && line.match(/^#{2,3}\s+(.+)/);
    if (heading) anchor = slugify(plain(heading[1]).trim());
    else if (!line.startsWith("#") && line.toLowerCase().includes(word)) return { anchor, line };
  }
  return { anchor: "", line: "" };
}

function Marked({ text, word }: { text: string; word: string }) {
  const at = text.toLowerCase().indexOf(word);
  if (at < 0) return text;
  return (
    <>
      {text.slice(0, at)}
      <mark>{text.slice(at, at + word.length)}</mark>
      {text.slice(at + word.length)}
    </>
  );
}

/**
 * Pages that hold every word, with the line where the first word appears. Title matches come first,
 * then sidebar pages, so that old plans do not rank above the current guides.
 */
function find(pages: DocPage[], query: string) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  return pages
    .filter((page) => words.every((word) => page.content.toLowerCase().includes(word)))
    .map((page) => {
      const inTitle = words.filter((word) => page.title.toLowerCase().includes(word)).length;
      const uses = page.content.toLowerCase().split(words[0]).length - 1;
      const { anchor, line } = locate(page.content, words[0]);
      const current = listed.has(docHref(page.slug)) ? 500 : 0;
      // Start the snippet near the match, so that the marked word is in view.
      const text = plain(line).trim();
      const from = Math.max(0, text.toLowerCase().indexOf(words[0]) - 40);
      const snippet = (from ? "…" : "") + text.slice(from, from + 100);
      return { page, anchor, word: words[0], score: inTitle * 1000 + current + Math.min(uses, 499), snippet };
    })
    .sort((a, b) => b.score - a.score)
    .slice(0, 8);
}

export default function DocsSearch() {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [pages, setPages] = useState<DocPage[] | null>(null);
  const [failed, setFailed] = useState(false);
  const results = pages ? find(pages, query) : [];

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() !== "k" || !(event.ctrlKey || event.metaKey)) return;
      event.preventDefault();
      setOpen((old) => !old);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  // The pages are fetched only when someone is about to search.
  useEffect(() => {
    if (open && !pages) loadAllDocs().then(setPages, () => setFailed(true));
  }, [open, pages]);

  const go = (slug: string, anchor = "") => {
    setOpen(false);
    window.history.pushState(null, "", docHref(slug, anchor));
    window.dispatchEvent(new PopStateEvent("popstate"));
  };

  return (
    <>
      <button className="search-trigger" onClick={() => setOpen(true)} type="button">
        <Icon name="magnifying-glass" />
        <span>Search docs</span>
        <kbd>{shortcut}</kbd>
      </button>
      <Command.Dialog
        contentClassName="search-dialog"
        label="Search the documentation"
        onOpenChange={setOpen}
        open={open}
        overlayClassName="overlay"
        shouldFilter={false}
      >
        <div className="search-field">
          <Icon name="magnifying-glass" size={18} />
          <Command.Input enterKeyHint="search" onValueChange={setQuery} placeholder="Search the documentation" value={query} />
        </div>
        <Command.List>
          {failed ? <LoadError what="Search" /> : null}
          {query && !failed && results.length === 0 ? (
            <p className="search-status" role="status">
              {pages ? "No results. Try one of these:" : "Loading…"}
            </p>
          ) : null}
          {results.map(({ page, anchor, word, snippet }) => (
            <Command.Item key={page.slug} onSelect={() => go(page.slug, anchor)} value={page.slug}>
              <strong>{page.title}</strong>
              <span>
                <Marked text={snippet} word={word} />
              </span>
            </Command.Item>
          ))}
          {(!query || pages) && !failed && results.length === 0
            ? suggestions.map(([slug, title]) => (
                <Command.Item key={slug} onSelect={() => go(slug)} value={slug}>
                  <strong>{title}</strong>
                </Command.Item>
              ))
            : null}
        </Command.List>
      </Command.Dialog>
    </>
  );
}
