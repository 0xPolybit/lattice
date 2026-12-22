import { useEffect, useState } from "react";
import { CodeBlock } from "../vendor/affectui/code-block-clean";
import DocsPage from "./DocsPage";
import ShopDemo from "./ShopDemo";
import { SiteFooter, SiteHeader } from "./SiteChrome";
import { base, docHref, github } from "./docs";
import shopYaml from "../../examples/shop/ontology.yaml?raw";

const version = "v0.1.1";
const releaseUrl = `${github}/releases/tag/${version}`;
const windowsDownload = `${github}/releases/download/${version}/lattice-windows-x64.zip`;
const windowsInstall = `& ([scriptblock]::Create((Invoke-RestMethod 'https://raw.githubusercontent.com/0xPolybit/lattice/${version}/scripts/install-windows.ps1'))) -Version ${version}`;

export function parseDocSlug(pathname: string): string | null {
  let path = pathname;
  if (path.startsWith(base)) path = path.slice(base.length);
  path = path.replace(/^\/+|\/+$/g, "");
  if (path === "docs" || path === "docs/README" || path === "docs/README.md") return "README";
  if (path.startsWith("docs/")) return decodeURIComponent(path.slice("docs/".length));
  return null;
}

function HomePage() {
  return (
    <div className="site-shell">
      <SiteHeader onHome />
      <main id="top">
        <section className="hero mx-auto grid w-full max-w-[1440px] items-center gap-10 px-5 pb-16 pt-8 sm:px-8 md:grid-cols-[1.05fr_0.95fr] md:gap-16 md:pb-24 md:pt-14 lg:px-12">
          <div className="hero-copy">
            <h1 className="display-title">
              <span>Tests for what</span>
              <span>your data means</span>
            </h1>
            <p className="hero-lead">
              Write down what your business data means, check every record against it, and catch wrong answers
              before they ship.
            </p>
            <div className="hero-actions">
              <a className="action-primary" href="#demo">
                Try the demo
              </a>
              <a className="action-secondary" href={docHref("36-shop-quickstart")}>
                Read the quickstart
              </a>
            </div>
          </div>
          <div className="hero-code" data-ui="hero-schema">
            <CodeBlock
              code={shopYaml}
              filename="examples/shop/ontology.yaml"
              language="yaml"
              maxHeight="26rem"
              wrap
            />
          </div>
        </section>

        <ShopDemo />

        <section aria-labelledby="workflow-title" className="steps-section" id="workflow">
          <div className="section-wrap mx-auto w-full max-w-[1440px] px-5 py-20 sm:px-8 md:py-28 lg:px-12">
            <div className="steps-heading">
              <h2 id="workflow-title">Define it. Check it. Test it in CI.</h2>
              <p>
                Keep the ontology in your repository with the data it describes. Run the same checks on a laptop and
                in a pull request.
              </p>
            </div>
            <div className="steps-list">
              <div className="step">
                <h3>Define the meaning</h3>
                <div>
                  <p>
                    Describe classes, attributes, relations, and constraints in plain YAML. Import shared terms from
                    packages instead of copying them.
                  </p>
                  <code>ontology.yaml</code>
                </div>
              </div>
              <div className="step">
                <h3>Check every record</h3>
                <div>
                  <p>
                    Validate JSONL records against the design. Find missing link targets, wrong types, missing
                    required values, and duplicate unique attributes.
                  </p>
                  <code>lattice check-data</code>
                </div>
              </div>
              <div className="step">
                <h3>Test the answers in CI</h3>
                <div>
                  <p>
                    Save competency questions with the rows they should return. A change that keeps the data valid but
                    changes an answer fails the pull request.
                  </p>
                  <code>lattice test</code>
                </div>
              </div>
            </div>
            <div className="steps-actions">
              <a className="text-link" href={docHref("36-shop-quickstart")}>
                Follow the shop quickstart
              </a>
              <a className="text-link" href={docHref("35-ontology-impact")}>
                Add an impact report to CI
              </a>
            </div>
          </div>
        </section>

        <section aria-labelledby="audience-title" className="audience-section" id="audience">
          <div className="section-wrap audience-wrap mx-auto grid w-full max-w-[1440px] gap-10 px-5 py-20 sm:px-8 md:grid-cols-[0.85fr_1.15fr] md:gap-16 md:py-28 lg:px-12">
            <div className="section-intro">
              <h2 id="audience-title">For engineers and data teams on Git and CI.</h2>
              <p>
                Lattice is for the people who keep business definitions in a repository and need to know when a change
                alters an answer.
              </p>
            </div>
            <div className="audience-copy">
              <p>
                It fits best when an AI assistant, dashboard, or service reads company data. The same YAML design,
                checks, and competency questions run on a laptop and in CI, so a wrong definition is caught before it
                reaches a report or a model.
              </p>
              <p>
                People who approve tools can read the terms in plain YAML and see the failing question in a pull
                request. There is no graph database or server to run: records stay in JSON Lines files beside the
                design.
              </p>
              <p>
                <a className="text-link" href={docHref("00-summary")}>
                  Read the one-page overview
                </a>
              </p>
            </div>
          </div>
        </section>

        <section aria-labelledby="features-title" className="features-section" id="features">
          <div className="section-wrap mx-auto w-full max-w-[1440px] px-5 py-20 sm:px-8 md:py-24 lg:px-12">
            <div className="features-heading">
              <h2 id="features-title">Also in the box</h2>
              <p>Each feature works locally and has a guide in the docs.</p>
            </div>
            <div className="features-row">
              <a className="feature-link" href={docHref("export-formats")}>
                <h3>Six export formats</h3>
                <p>OWL, SHACL, JSON Schema, Python, TypeScript, and Markdown from one schema.</p>
                <span>Read the export reference</span>
              </a>
              <a className="feature-link" href={docHref("20-mcp-server")}>
                <h3>Read-only MCP server</h3>
                <p>Let an agent inspect the schema, query records, and run competency questions without writing files.</p>
                <span>Read the MCP guide</span>
              </a>
              <a className="feature-link" href={docHref("07-commands-and-api")}>
                <h3>Python and Node libraries</h3>
                <p>Call the Rust core from Python, Node, or Rust with the same checks, queries, and question results.</p>
                <span>Read the library API</span>
              </a>
              <a className="feature-link" href={docHref("35-ontology-impact")}>
                <h3>Impact reports for pull requests</h3>
                <p>Compare two revisions and show which competency questions changed before merging.</p>
                <span>Read the impact guide</span>
              </a>
              <a className="feature-link" href={docHref("09-sources-and-plugins")}>
                <h3>Documents and plugins</h3>
                <p>Ingest Markdown, CSV, JSON, exports, or a source plugin and draft a grounded first design.</p>
                <span>Read the sources guide</span>
              </a>
            </div>
          </div>
        </section>

        <section aria-labelledby="start-title" className="start-section" id="start">
          <div className="section-wrap start-wrap mx-auto grid w-full max-w-[1440px] gap-10 px-5 py-20 sm:px-8 md:grid-cols-2 md:items-center md:py-28 lg:px-12">
            <div className="section-intro">
              <h2 id="start-title">Install Lattice on Windows.</h2>
              <p>
                The {version} CLI runs on Windows x64 without a Rust toolchain. Install it in PowerShell or download
                the ZIP. Build from source on macOS and Linux.
              </p>
              <div className="start-actions">
                <a className="action-primary" href={windowsDownload}>
                  Download for Windows x64
                </a>
                <a className="action-secondary" href={releaseUrl}>
                  Release notes and checksum
                </a>
              </div>
              <p className="start-links">
                <a className="text-link" href={docHref("10-install-and-distribution")}>
                  Install guide
                </a>
                {" · "}
                <a className="text-link" href={github + "/blob/main/docs/10-install-and-distribution.md#building-from-source"}>
                  Build from source
                </a>
                {" · "}
                <a className="text-link" href={docHref("36-shop-quickstart")}>
                  Shop quickstart
                </a>
              </p>
            </div>
            <div className="install-fragment" data-ui="install-example">
              <CodeBlock code={windowsInstall} filename="PowerShell" language="bash" maxHeight="12rem" wrap />
            </div>
          </div>
        </section>
      </main>
      <SiteFooter />
    </div>
  );
}

function App() {
  const [locationKey, setLocationKey] = useState(
    () => window.location.pathname + window.location.search + window.location.hash,
  );

  useEffect(() => {
    const onPop = () =>
      setLocationKey(window.location.pathname + window.location.search + window.location.hash);
    window.addEventListener("popstate", onPop);
    return () => window.removeEventListener("popstate", onPop);
  }, []);

  useEffect(() => {
    function onClick(event: MouseEvent) {
      if (
        event.defaultPrevented ||
        event.button !== 0 ||
        event.metaKey ||
        event.ctrlKey ||
        event.shiftKey ||
        event.altKey
      ) {
        return;
      }
      const target = event.target as Element | null;
      const anchor = target?.closest?.("a");
      if (!anchor) return;
      const href = anchor.getAttribute("href");
      if (!href || href.startsWith("#")) return;
      if (anchor.target && anchor.target !== "_self") return;
      const url = new URL(anchor.href, window.location.href);
      if (url.origin !== window.location.origin) return;
      const docsPrefix = `${base}docs`;
      if (url.pathname !== docsPrefix && !url.pathname.startsWith(`${docsPrefix}/`)) return;
      event.preventDefault();
      const next = url.pathname + url.search + url.hash;
      window.history.pushState(null, "", next);
      setLocationKey(next);
    }
    document.addEventListener("click", onClick);
    return () => document.removeEventListener("click", onClick);
  }, []);

  const url = new URL(locationKey, window.location.origin);
  const slug = parseDocSlug(url.pathname);
  const hash = url.hash;

  useEffect(() => {
    if (slug === null) return;
    if (hash) {
      const id = decodeURIComponent(hash.slice(1));
      requestAnimationFrame(() => document.getElementById(id)?.scrollIntoView());
    } else {
      window.scrollTo(0, 0);
    }
  }, [slug, hash]);

  if (slug !== null) {
    return <DocsPage key={slug} slug={slug} />;
  }
  return <HomePage />;
}

export default App;
