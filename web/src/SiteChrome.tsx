import type { ReactNode } from "react";
import lightMark from "../../assets/brand/lattice-mark-light.svg";
import latticeMark from "../../assets/brand/lattice-mark.svg";
import { base, docHref, github } from "./docs";
import pages from "./pages.json";

const nav = [...pages.map(({ slug, nav }) => ({ name: nav, href: `${base}${slug}/` })), { name: "Docs", href: docHref("README") }];

function Mark({ size }: { size: number }) {
  return (
    <picture>
      <source media="(prefers-color-scheme: dark)" srcSet={lightMark} />
      <img alt="" className="brand-mark" height={size} src={latticeMark} width={size} />
    </picture>
  );
}

export function SiteHeader({ onHome = false, children }: { onHome?: boolean; children?: ReactNode }) {
  return (
    <header className="site-header">
      <a className="skip-link" href="#top">
        Skip to content
      </a>
      <a aria-label="Lattice home" className="brand-lockup" href={onHome ? "#top" : base}>
        <Mark size={24} />
        <span>Lattice</span>
      </a>
      <nav aria-label="Main navigation" className="main-nav">
        {nav.map(({ name, href }) => (
          <a aria-current={`${window.location.pathname}/`.startsWith(href) ? "page" : undefined} href={href} key={name}>
            {name}
          </a>
        ))}
      </nav>
      <div className="header-end">
        {children}
        <a className="header-action" href={github} rel="noreferrer" target="_blank">
          GitHub
        </a>
      </div>
    </header>
  );
}

export function SiteFooter() {
  return (
    <footer className="site-footer">
      <a aria-label="Lattice home" className="brand-lockup" href={base}>
        <Mark size={22} />
        <span>Lattice</span>
      </a>
      <div className="footer-links">
        <a href={docHref("quickstart")}>Quickstart</a>
        <a href={docHref("README")}>Docs</a>
        <a href={github + "/blob/main/LICENSE"}>MIT License</a>
        <a href={github} rel="noreferrer" target="_blank">
          GitHub
        </a>
      </div>
    </footer>
  );
}
