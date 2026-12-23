import { useEffect, useMemo, useState } from "react";
import { Drawer } from "vaul";
import DocsSearch from "./DocsSearch";
import Icon from "./explorer/icons";
import { cachedDoc, docHref, hasDoc, loadDoc, readingOrder, sidebar, type DocPage, type SidebarGroup } from "./docs";
import { LoadError } from "./LoadError";
import { renderMarkdown, type TocEntry } from "./Markdown";
import { SiteFooter, SiteHeader } from "./SiteChrome";

function SidebarGroups({
  groups,
  currentHref,
  onNavigate,
}: {
  onNavigate?: () => void;
  groups: SidebarGroup[];
  currentHref: string;
}) {
  return (
    <nav aria-label="Documentation pages">
      <a
        aria-current={currentHref === docHref("README") ? "page" : undefined}
        className="docs-home-link"
        href={docHref("README")}
        onClick={onNavigate}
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
                    onClick={onNavigate}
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

function Toc({ entries, current }: { entries: TocEntry[]; current?: string }) {
  if (entries.length === 0) return null;
  return (
    <ul>
      {entries.map((entry) => (
        <li className={entry.depth === 3 ? "toc-sub" : undefined} key={entry.id}>
          <a aria-current={entry.id === current ? "location" : undefined} href={`#${entry.id}`}>
            {entry.text}
          </a>
        </li>
      ))}
    </ul>
  );
}

export default function DocsPage({ slug, hash }: { slug: string; hash: string }) {
  const currentSlug = slug === "" || slug === "README" ? "README" : slug;
  const [page, setPage] = useState<DocPage | undefined>(() => cachedDoc(currentSlug));
  const [menuOpen, setMenuOpen] = useState(false);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    loadDoc(currentSlug).then(setPage, () => setFailed(true));
  }, [currentSlug]);
  // Runs once the text is there, so that an anchor exists to scroll to.
  useEffect(() => {
    if (!page) return;
    // Braces throughout: newer browsers return a Promise from scrolling, which React would take for a cleanup.
    if (!hash) {
      window.scrollTo({ top: 0, behavior: "instant" });
    } else {
      requestAnimationFrame(() => document.getElementById(decodeURIComponent(hash.slice(1)))?.scrollIntoView());
    }
  }, [page, hash]);
  const rendered = useMemo(
    () => (page ? renderMarkdown(page.content, currentSlug) : null),
    [page, currentSlug],
  );
  // The current section is the last heading that has passed the top of the window.
  const [section, setSection] = useState<string>();
  useEffect(() => {
    const update = () => {
      const passed = rendered?.toc.filter((entry) => (document.getElementById(entry.id)?.getBoundingClientRect().top ?? 1e9) < 120);
      setSection(passed?.at(-1)?.id ?? rendered?.toc[0]?.id);
    };
    update();
    window.addEventListener("scroll", update, { passive: true });
    return () => window.removeEventListener("scroll", update);
  }, [rendered]);
  const currentHref = docHref(currentSlug);
  useEffect(() => {
    document.title = page
      ? page.title.toLowerCase().includes("lattice")
        ? page.title
        : `${page.title} – Lattice`
      : "Docs not found – Lattice";
  }, [page]);

  if (!page && hasDoc(currentSlug)) {
    return (
      <div className="site-shell docs-shell">
        <SiteHeader />
        <div className="docs-not-found">
          {failed ? <LoadError what="This page" /> : <p role="status">Loading…</p>}
        </div>
      </div>
    );
  }

  const group = sidebar.find(({ items }) => items.some((item) => item.href === currentHref));
  const at = readingOrder.findIndex((item) => item.href === currentHref);
  const previous = readingOrder[at - 1];
  const next = at < 0 ? undefined : readingOrder[at + 1];

  if (!page || !rendered) {
    return (
      <div className="site-shell docs-shell">
        <SiteHeader />
        <main className="docs-not-found" id="top">
          <h1>That guide was not found.</h1>
          <p>
            The page may have moved. Start from the <a href={docHref("README")}>documentation overview</a> or the{" "}
            <a href={docHref("quickstart")}>shop quickstart</a>.
          </p>
        </main>
        <SiteFooter />
      </div>
    );
  }

  return (
    <div className="site-shell docs-shell">
      <SiteHeader>
        <DocsSearch />
      </SiteHeader>
      <div className="docs-layout">
        <aside className="docs-sidebar">
          <SidebarGroups currentHref={currentHref} groups={sidebar} />
        </aside>
        <main className="docs-main" id="top">
          <Drawer.Root open={menuOpen} onOpenChange={setMenuOpen}>
            <Drawer.Trigger className="docs-menu">
              <span className="sr-only">Docs menu: </span>
              {group ? <span className="muted">{group.title}</span> : null}
              <span>{readingOrder[at]?.label ?? "Overview"}</span>
              <Icon name="caret-down" />
            </Drawer.Trigger>
            <Drawer.Portal>
              <Drawer.Overlay className="overlay" />
              <Drawer.Content aria-describedby={undefined} className="drawer">
                <Drawer.Handle />
                <div className="docs-drawer-heading">
                  <Drawer.Title>Documentation</Drawer.Title>
                  <Drawer.Close className="header-action">Close</Drawer.Close>
                </div>
                <div className="drawer-scroll">
                  <SidebarGroups currentHref={currentHref} groups={sidebar} onNavigate={() => setMenuOpen(false)} />
                </div>
              </Drawer.Content>
            </Drawer.Portal>
          </Drawer.Root>
          {rendered.toc.length > 0 ? (
            <details className="docs-mobile-toc">
              <summary>On this page<Icon name="caret-right" /></summary>
              <Toc entries={rendered.toc} />
            </details>
          ) : null}
          <article className={currentSlug === "README" ? "docs-article docs-index" : "docs-article"}>{rendered.content}</article>
          <nav aria-label="Previous and next page" className="docs-pager">
            {previous ? (
              <a href={previous.href}>
                <span>Previous</span>
                {previous.label}
              </a>
            ) : null}
            {next ? (
              <a className="docs-next" href={next.href}>
                <span>Next</span>
                {next.label}
              </a>
            ) : null}
          </nav>
        </main>
        <aside aria-label="On this page" className="docs-toc">
          {rendered.toc.length > 0 ? (
            <>
              <h2>On this page</h2>
              <Toc current={section} entries={rendered.toc} />
            </>
          ) : null}
        </aside>
      </div>
      <SiteFooter />
    </div>
  );
}
