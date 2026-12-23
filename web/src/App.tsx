import { lazy, Suspense, useEffect, useState } from "react";
import { Toaster } from "sonner";
import { CodeBlock } from "../vendor/affectui/code-block-clean";
import { buttonVariants } from "./components/ui/button";
import { Tabs } from "./components/ui/tabs";
import { copied } from "./lib/utils";
import { LoadBoundary } from "./LoadError";
import { SiteFooter, SiteHeader } from "./SiteChrome";
import ShopPreview from "./ShopPreview";
import { base, docHref, github } from "./docs";
import shopYaml from "../../examples/shop/ontology.yaml?raw";

const version = "v0.2.0";
const releaseUrl = `${github}/releases/tag/${version}`;
const windowsDownload = `${github}/releases/download/${version}/lattice-windows-x64.zip`;
const sourceInstall = `git clone ${github}
cd lattice
cargo install --path crates/lattice-ontology --locked`;
const windowsInstall = `& ([scriptblock]::Create((Invoke-RestMethod 'https://raw.githubusercontent.com/0xPolybit/lattice/${version}/scripts/install-windows.ps1'))) -Version ${version}`;

export function parseDocSlug(pathname: string): string | null {
  let path = pathname;
  if (path.startsWith(base)) path = path.slice(base.length);
  path = path.replace(/^\/+|\/+$/g, "");
  if (path === "docs" || path === "docs/README" || path === "docs/README.md") return "README";
  if (path.startsWith("docs/")) return decodeURIComponent(path.slice("docs/".length));
  return null;
}

// Each page is a separate download: the explorer for the home page, search and Markdown for the docs.
const LiveDemo = lazy(() => import("./LiveDemo"));
export const loadDocsPage = () => import("./DocsPage");
const DocsPage = lazy(loadDocsPage);

const recordBenchmarks = [
  ["Validate 1 million items", "5.753 → 2.056", "1,696.8 → 669.9"],
  ["Indexed lookup across 1 million items", "0.488 → 0.373", "151.4 → 164.9"],
  ["Validate 75,000 shop records", "4.026 → 0.644", "261.8 → 128.3"],
  ["Find a customer by email", "0.967 → 0.430", "261.1 → 136.8"],
  ["Check a schema with 3,000 classes", "0.125 → 0.098", "41.8 → 45.8"],
  ["Export 3,000 classes to OWL", "0.257 → 0.190", "42.0 → 48.1"],
  ["Import 200,000 CSV rows into 200,000 items", "3.537 → 2.129", "1,198.2 → 478.6"],
];

const lookupBenchmarks = [
  ["Lattice", "36", "17.3"],
  ["PyOxigraph 0.5.14", "322", "37.3"],
  ["RDFLib 7.6.0", "1,405", "69.8"],
];

function HomePage() {
  return (
    <div className="site-shell">
      <SiteHeader onHome />
      <main id="top">
        <section className="home-hero section-wrap" aria-labelledby="home-title">
          <div className="hero-copy">
            <p className="hero-kicker">Open-source ontology toolkit</p>
            <h1 id="home-title" className="display-title">Tests for what your data means.</h1>
            <p className="hero-lead">
              Define customers, orders, and the links between them in YAML. Validate your records and test the
              answers your team relies on before a change reaches production.
            </p>
            <div className="actions">
              <a className={buttonVariants()} href={docHref("quickstart")}>Run the quickstart</a>
              <a className={buttonVariants({ variant: "outline" })} href="#demo">Try the live demo <span aria-hidden="true">↓</span></a>
            </div>
          </div>
          <ShopPreview />
        </section>

        <section className="section-wrap release-features" aria-labelledby="explore-title">
          <div className="feature-heading">
            <h2 id="explore-title">Explore and edit in your browser</h2>
            <p>Open a project with <code>lattice explore</code> to follow links, review changes, and work with a local assistant.</p>
          </div>
          <div className="feature-grid">
            <a href={docHref("explorer", "pages")}>
              <code>Graph + records</code>
              <h3>Follow the data</h3>
              <p>See who placed an order, what it contains, and how those records looked on a past date.</p>
            </a>
            <a href={docHref("explorer", "change-the-project")}>
              <code>Preview + apply</code>
              <h3>Review before saving</h3>
              <p>See which records and saved answers an edit would affect.</p>
            </a>
            <a href={docHref("explorer", "chat-with-your-assistant")}>
              <code>@ mentions · selection chat</code>
              <h3>Ask with context</h3>
              <p>Open a separate chat from selected records, or attach them to a conversation with your assistant.</p>
            </a>
          </div>
        </section>

        <section aria-labelledby="demo-title" className="demo-section section-wrap" id="demo">
          <div className="feature-heading">
            <h2 id="demo-title">Try the shop example</h2>
            <p>Inspect an order in the graph, then run the saved questions against a changed snapshot.</p>
          </div>
          <LoadBoundary what="The demo">
            <Suspense fallback={<p>Loading the demo…</p>}>
              <LiveDemo />
            </Suspense>
          </LoadBoundary>
          <p className="demo-note">
            This is the Lattice Explorer over a snapshot of the shop example. <code>lattice explore</code> opens it on
            your own project: <a href={docHref("explorer")}>read the guide</a>.
          </p>
        </section>

        <section aria-labelledby="workflow-title" className="section-wrap" id="workflow">
          <div>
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
              <a className="text-link" href={docHref("quickstart")}>
                Follow the shop quickstart
              </a>
              <a className="text-link" href={docHref("ci")}>
                Add an impact report to CI
              </a>
            </div>
          </div>
        </section>

        <section aria-labelledby="ontology-title" className="section-wrap split" id="ontology">
          <div>
            <h2 id="ontology-title">What is an ontology?</h2>
            <p>
              A written definition of the things your business deals with, the facts each one has, and how they
              relate. A shop has customers, orders, and products. An order has a status, and belongs to one customer.
            </p>
            <p>
              Because it is written down, a computer can check every record against it, and you can save the
              questions whose answers must not change.
            </p>
            <a className="text-link" href={docHref("what-is-an-ontology")}>
              Read the short explanation
            </a>
          </div>
          <CodeBlock
            code={shopYaml}
            filename="examples/shop/ontology.yaml"
            language="yaml"
            maxHeight="26rem"
            onCopy={copied}
            wrap
          />
        </section>

        <section aria-labelledby="start-title" className="section-wrap" id="start">
          <div className="split">
            <div>
              <h2 id="start-title">Install Lattice.</h2>
              <p>
                The published {version} CLI runs on Windows x64 without a Rust toolchain. Build from source to try
                the v0.3.0 features or run Lattice on macOS and Linux.
              </p>
              <div className="actions">
                <a className={buttonVariants()} href={windowsDownload}>
                  Download for Windows x64
                </a>
                <a className={buttonVariants({ variant: "outline" })} href={releaseUrl}>
                  Release notes and checksum
                </a>
              </div>
              <p className="start-links">
                <a className="text-link" href={docHref("install")}>
                  Install guide
                </a>
                {" · "}
                <a className="text-link" href={docHref("install", "build-from-source")}>
                  Build from source
                </a>
                {" · "}
                <a className="text-link" href={docHref("quickstart")}>
                  Shop quickstart
                </a>
              </p>
            </div>
            <div>
              <Tabs
                items={[
                  {
                    name: "Windows",
                    content: (
                      <CodeBlock code={windowsInstall} filename="PowerShell" language="bash" onCopy={copied} wrap />
                    ),
                  },
                  {
                    name: "From source",
                    content: (
                      <CodeBlock code={sourceInstall} filename="Needs Rust" language="bash" onCopy={copied} wrap />
                    ),
                  },
                ]}
                label="Ways to install"
              />
            </div>
          </div>
        </section>

        <section aria-labelledby="performance-title" className="section-wrap" id="performance">
          <h2 id="performance-title">Performance benchmarks</h2>
          <p>
            Validating one million records took 2.06 seconds and peaked at 670 MiB in the build tested for v0.2.0.
          </p>
            <table className="benchmark-table">
              <caption>Load and filter 10,000 items in a fresh process</caption>
              <thead>
                <tr>
                  <th scope="col">Tool</th>
                  <th scope="col">Time (ms)</th>
                  <th scope="col">Peak memory (MiB)</th>
                </tr>
              </thead>
              <tbody>
                {lookupBenchmarks.map(([tool, time, memory]) => (
                  <tr key={tool}>
                    <th scope="row">{tool}</th>
                    <td>{time}</td>
                    <td>{memory}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          <details className="benchmark-more">
            <summary>Show all measurements</summary>
            <table className="benchmark-table">
              <caption>Earlier build (9477429) → v0.2.0 development build</caption>
              <thead>
                <tr>
                  <th scope="col">Operation</th>
                  <th scope="col">Time (s)</th>
                  <th scope="col">Peak memory (MiB)</th>
                </tr>
              </thead>
              <tbody>
                {recordBenchmarks.map(([operation, time, memory]) => (
                  <tr key={operation}>
                    <th scope="row">{operation}</th>
                    <td>{time}</td>
                    <td>{memory}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </details>
          <p>
            Measured on one Windows x64 machine with three runs per case. Time is the median including process startup.
            Memory is the highest peak working set. The CSV import builds were timed in separate sessions.
          </p>
          <p>
            The three tools returned the same 100 IDs. Lattice loaded JSONL and YAML and emitted full records.
            PyOxigraph and RDFLib loaded N-Triples and returned IDs through SPARQL.
          </p>
          <a className="text-link" href={`${github}/blob/0e89d0fa31ba5a75f9eb41c36f335a46ef5439dc/scripts/PERFORMANCE.md`}>
            Benchmark methodology and reproduction steps
          </a>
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

  return (
    <>
      {slug !== null ? (
        <LoadBoundary key={slug} what="This page">
          <Suspense>
            <DocsPage hash={hash} slug={slug} />
          </Suspense>
        </LoadBoundary>
      ) : (
        <HomePage />
      )}
      <Toaster position="bottom-center" theme="system" toastOptions={{ className: "toast" }} />
    </>
  );
}

export default App;
