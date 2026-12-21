import { useEffect, useMemo } from "react";
import { docs, docHref, sidebar, type SidebarGroup } from "./docs";
import { renderMarkdown, type TocEntry } from "./Markdown";
import { SiteFooter, SiteHeader } from "./SiteChrome";

function SidebarGroups({
  groups,
  currentHref,
}: {
  groups: SidebarGroup[];
  currentHref: string;
}) {
  return (
    <nav aria-label="Documentation pages">
      <a
        aria-current={currentHref === docHref("README") ? "page" : undefined}
        className="docs-home-link"
        href={docHref("README")}
      >
        Overview
      </a>
      {groups.map((group) => (
        <section className="docs-group" key={group.title}>
          <h2>{group.title}</h2>
          <ul>
            {group.items.map((item) => {
              const active = !item.external && item.href === currentHref;
              return (
                <li key={item.label + item.href}>
                  <a
                    aria-current={active ? "page" : undefined}
                    href={item.href}
                    rel={item.external ? "noreferrer" : undefined}
                    target={item.external ? "_blank" : undefined}
                  >
                    {item.label}
                    {item.external ? <span aria-hidden="true"> ↗</span> : null}
                  </a>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </nav>
  );
}

function Toc({ entries }: { entries: TocEntry[] }) {
  if (entries.length === 0) return null;
  return (
    <ul>
      {entries.map((entry) => (
        <li className={entry.depth === 3 ? "toc-sub" : undefined} key={entry.id}>
          <a href={`#${entry.id}`}>{entry.text}</a>
        </li>
      ))}
    </ul>
  );
}

export default function DocsPage({ slug }: { slug: string }) {
  const currentSlug = slug === "" || slug === "README" ? "README" : slug;
  const page = docs[currentSlug];
  const currentHref = docHref(currentSlug);
  const rendered = useMemo(
    () => (page ? renderMarkdown(page.content, currentSlug) : null),
    [page, currentSlug],
  );

  useEffect(() => {
    document.title = page
      ? page.title.toLowerCase().includes("lattice")
        ? page.title
        : `${page.title} – Lattice`
      : "Docs not found – Lattice";
  }, [page]);

  if (!page || !rendered) {
    return (
      <div className="site-shell docs-shell">
        <SiteHeader />
        <main className="docs-not-found" id="top">
          <h1>That guide was not found.</h1>
          <p>
            The page may have moved. Start from the <a href={docHref("README")}>documentation overview</a> or the{" "}
            <a href={docHref("36-shop-quickstart")}>shop quickstart</a>.
          </p>
        </main>
        <SiteFooter />
      </div>
    );
  }

  return (
    <div className="site-shell docs-shell">
      <SiteHeader />
      <div className="docs-layout">
        <aside className="docs-sidebar">
          <SidebarGroups currentHref={currentHref} groups={sidebar} />
        </aside>
        <main className="docs-main" id="top">
          <details className="docs-mobile-nav">
            <summary>Docs menu</summary>
            <SidebarGroups currentHref={currentHref} groups={sidebar} />
          </details>
          {rendered.toc.length > 0 ? (
            <details className="docs-mobile-toc">
              <summary>On this page</summary>
              <Toc entries={rendered.toc} />
            </details>
          ) : null}
          <article className="docs-article">{rendered.content}</article>
        </main>
        <aside aria-label="On this page" className="docs-toc">
          {rendered.toc.length > 0 ? (
            <>
              <h2>On this page</h2>
              <Toc entries={rendered.toc} />
            </>
          ) : null}
        </aside>
      </div>
      <SiteFooter />
    </div>
  );
}
