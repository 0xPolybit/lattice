import { Command } from "cmdk";
import { useEffect, useState } from "react";
import { LoadError } from "./LoadError";
import { docHref, loadAllDocs, readingOrder, type DocPage } from "./docs";

const listed = new Set(readingOrder.map((item) => item.href));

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
      const line = page.content.split("\n").find((text) => !text.startsWith("#") && text.toLowerCase().includes(words[0]));
      const snippet = (line ?? "").replace(/\[([^\]]+)\]\([^)]+\)/g, "$1").replace(/[*`>|]/g, "");
      const current = listed.has(docHref(page.slug)) ? 500 : 0;
      return { page, score: inTitle * 1000 + current + Math.min(uses, 499), snippet: snippet.trim().slice(0, 100) };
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

  const go = (slug: string) => {
    setOpen(false);
    window.history.pushState(null, "", docHref(slug));
    window.dispatchEvent(new PopStateEvent("popstate"));
  };

  return (
    <>
      <button className="search-trigger" onClick={() => setOpen(true)} type="button">
        Search docs <kbd>Ctrl K</kbd>
      </button>
      <Command.Dialog
        contentClassName="search-dialog"
        label="Search the documentation"
        onOpenChange={setOpen}
        open={open}
        overlayClassName="overlay"
        shouldFilter={false}
      >
        <Command.Input enterKeyHint="search" onValueChange={setQuery} placeholder="Search the documentation" value={query} />
        <Command.List>
          {failed ? <LoadError what="Search" /> : null}
          {query && !failed ? <Command.Empty>{pages ? "No results" : "Loading…"}</Command.Empty> : null}
          {results.map(({ page, snippet }) => (
            <Command.Item key={page.slug} onSelect={() => go(page.slug)} value={page.slug}>
              <strong>{page.title}</strong>
              <span>{snippet}</span>
            </Command.Item>
          ))}
        </Command.List>
      </Command.Dialog>
    </>
  );
}
