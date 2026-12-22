import type { ReactNode } from "react";
import lightMark from "../../assets/brand/lattice-mark-light.svg";
import latticeMark from "../../assets/brand/lattice-mark.svg";
import { base, docHref, github } from "./docs";

function Mark({ size }: { size: number }) {
  return (
    <picture>
      <source media="(prefers-color-scheme: dark)" srcSet={lightMark} />
      <img alt="" className="brand-mark" height={size} src={latticeMark} width={size} />
    </picture>
  );
}

export function SiteHeader({ onHome = false, children }: { onHome?: boolean; children?: ReactNode }) {
  const section = (id: string) => (onHome ? `#${id}` : `${base}#${id}`);
  return (
    <header className="site-header mx-auto flex w-full max-w-[1440px] items-center justify-between gap-4 px-5 py-5 sm:px-8 lg:px-12">
      <a className="skip-link" href="#top">
        Skip to content
      </a>
      <a aria-label="Lattice home" className="brand-lockup" href={onHome ? "#top" : base}>
        <Mark size={32} />
        <span>Lattice</span>
      </a>
      <nav aria-label="Main navigation" className="main-nav">
        <a href={section("demo")}>Demo</a>
        <a href={section("workflow")}>How it works</a>
        <a href={section("performance")}>Benchmarks</a>
        <a href={docHref("README")}>Docs</a>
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
    <footer className="site-footer mx-auto flex w-full max-w-[1440px] flex-col gap-6 px-5 py-10 sm:flex-row sm:items-center sm:justify-between sm:px-8 lg:px-12">
      <a aria-label="Lattice home" className="brand-lockup" href={base}>
        <Mark size={28} />
        <span>Lattice</span>
      </a>
      <p>Tests for what your data means.</p>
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
