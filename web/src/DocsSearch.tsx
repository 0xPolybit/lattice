import { useState } from "react";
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
  const [query, setQuery] = useState("");
  const [pages, setPages] = useState<DocPage[] | null>(null);
  const results = pages ? find(pages, query) : [];
  return (
    <div className="docs-search" role="search">
      <input
        aria-label="Search the documentation"
        onChange={(event) => setQuery(event.target.value)}
        // The pages are fetched only when someone is about to search.
        onFocus={() => pages ?? void loadAllDocs().then(setPages)}
        placeholder="Search docs"
        type="search"
        value={query}
      />
      {query ? (
        <>
          <p aria-live="polite" className="docs-search-count">
            {pages ? `${results.length || "No"} results` : "Loading…"}
          </p>
          <ul>
            {results.map(({ page, snippet }) => (
              <li key={page.slug}>
                <a href={docHref(page.slug)}>
                  <strong>{page.title}</strong>
                  <span>{snippet}</span>
                </a>
              </li>
            ))}
          </ul>
        </>
      ) : null}
    </div>
  );
}
