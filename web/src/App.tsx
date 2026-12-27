import { lazy, type PointerEvent, Suspense, useEffect, useState } from "react";
import { Toaster } from "sonner";
import { CodeBlock } from "../vendor/affectui/code-block-clean";
import { buttonVariants } from "./components/ui/button";
import { Tabs } from "./components/ui/tabs";
import { copied } from "./lib/utils";
import { LoadBoundary } from "./LoadError";
import { SiteFooter, SiteHeader } from "./SiteChrome";
import { AskArt, GraphArt, ReviewArt } from "./FeatureArt";
import { LatticeStreaks, light } from "./Lattice";
import Icon from "./explorer/icons";
import { base, docHref, github } from "./docs";
import pages from "./pages.json";
import shopYaml from "../../examples/shop/ontology.yaml?raw";

const version = "v0.3.1";
const releaseUrl = `${github}/releases/tag/${version}`;
const windowsDownload = `${github}/releases/download/${version}/lattice-windows-x64.zip`;
const sourceInstall = `git clone ${github}
cd lattice
cargo install --path crates/lattice-ontology --locked`;
const windowsInstall = `& ([scriptblock]::Create((Invoke-RestMethod 'https://raw.githubusercontent.com/0xPolybit/lattice/${version}/scripts/install-windows.ps1'))) -Version ${version}`;
const linuxInstall = `curl -fsSL https://raw.githubusercontent.com/0xPolybit/lattice/${version}/scripts/install.sh | sh -s -- ${version}`;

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
const AssistantsPage = lazy(() => import("./AssistantsPage"));
const ExamplesPage = lazy(() => import("./ExamplesPage"));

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
  ["Lattice", 36, "17.3"],
  ["PyOxigraph 0.5.14", 322, "37.3"],
  ["RDFLib 7.6.0", 1405, "69.8"],
] as const;
const slowest = Math.max(...lookupBenchmarks.map(([, time]) => time));

// The output is what the shop example prints after one link, or one status, is changed.
const steps = [
  {
    title: "Define what things mean",
    text: "An ontology is a written definition of the things a business deals with and how they relate. In this shop, an order has a status and belongs to one customer.",
    link: "What is an ontology?",
    slug: "what-is-an-ontology",
    code: shopYaml.slice(shopYaml.indexOf("  Order:")).trimEnd().replace(/^ {2}/gm, ""),
    filename: "ontology.yaml",
    language: "yaml",
  },
  {
    title: "Check every record",
    text: "Lattice finds missing link targets, wrong types, missing values, and duplicates, and names the line to fix.",
    link: "Work with records",
    slug: "records",
    code: `error: data/order.jsonl: line 6: record 'Order:ord-101' relation 'customer' points to missing 'Customer:cust-grce'
Record data has 1 error(s).`,
    filename: "lattice check-data",
  },
  {
    title: "Test the answers",
    text: "Save a question with the rows it should return. A change that keeps the data valid but alters an answer fails the pull request.",
    link: "Check changes in CI",
    slug: "ci",
    code: `FAIL Which orders are still waiting for payment?
Expected: [{"attrs":{"status":"pending"},"id":"ord-100"}]
Actual: [{…,"id":"ord-100",…},{…,"id":"ord-101",…}]
PASS Which products cost more than 10 euros?`,
    filename: "lattice test",
  },
];

/** Plays a drawing again, unless it is still playing. */
function replay(event: PointerEvent) {
  const drawing = event.currentTarget.getAnimations({ subtree: true }).filter((item) => item instanceof CSSAnimation);
  if (drawing.every((item) => item.playState === "finished")) drawing.forEach((item) => item.play());
}

function HomePage() {
  // Animations inside `data-play` wait until the reader gets there. See "Animations" in index.css.
  useEffect(() => {
    const observer = new IntersectionObserver(
      (entries) => {
        for (const { isIntersecting, target } of entries) {
          if (!isIntersecting) continue;
          target.setAttribute("data-play", "seen");
          observer.unobserve(target);
        }
      },
      { rootMargin: "0px 0px -20% 0px" },
    );
    document.querySelectorAll("[data-play]").forEach((element) => observer.observe(element));
    return () => observer.disconnect();
  }, []);

  return (
    <div className="site-shell">
      <SiteHeader onHome />
      <main id="top">
        <section className="hero lattice" aria-labelledby="home-title" id="demo" onPointerMove={light}>
          <LatticeStreaks />
          <div className="hero-copy">
            <h1 id="home-title">Tests for what your data means.</h1>
            <div>
              <p>
                Lattice is an open-source ontology toolkit. Define customers, orders, and the links between them in
                YAML, then test the answers your team relies on.
              </p>
              <div className="actions">
                <a className={buttonVariants()} href={docHref("quickstart")}>Run the quickstart</a>
                <a className={buttonVariants({ variant: "secondary" })} href="#start">Install</a>
              </div>
            </div>
          </div>
          <div className="hero-demo">
            <LoadBoundary what="The demo">
              <Suspense fallback={<div className="demo-frame demo-loading" role="status">Loading the demo…</div>}>
                <LiveDemo />
              </Suspense>
            </LoadBoundary>
          </div>
        </section>

        <section aria-labelledby="workflow-title" className="section" id="workflow">
          <h2 id="workflow-title">From a definition to a tested answer</h2>
          {steps.map(({ title, text, link, slug, code, filename, language }) => (
            <div className="step" key={title}>
              <div>
                <h3>{title}</h3>
                <p>{text}</p>
                <a className="text-link" href={docHref(slug)}>{link}</a>
              </div>
              <div data-play="">
                <CodeBlock code={code} filename={filename} language={language} onCopy={copied} wrap />
              </div>
            </div>
          ))}
        </section>

        <section className="section band" aria-labelledby="explore-title" id="explorer">
          <h2 id="explore-title">Explore and edit in your browser</h2>
          <p>Run <code>lattice explore</code> in a project. It works on your machine and needs no account.</p>
          <div className="feature-grid">
            <a data-play="" href={docHref("explorer", "pages")} onPointerEnter={replay}>
              <GraphArt />
              <h3>Follow the data</h3>
              <p>See who placed an order, what it contains, and how it looked on a past date.</p>
            </a>
            <a data-play="" href={docHref("explorer", "change-the-project")} onPointerEnter={replay}>
              <ReviewArt />
              <h3>Review before saving</h3>
              <p>See which records and saved answers an edit would break before you apply it.</p>
            </a>
            <a data-play="" href={docHref("explorer", "chat-with-your-assistant")} onPointerEnter={replay}>
              <AskArt />
              <h3>Ask with context</h3>
              <p>Select records and ask your own AI assistant. It suggests changes, and you apply them.</p>
            </a>
          </div>
        </section>

        <section aria-labelledby="performance-title" className="section split" id="performance">
          <div>
            <h2 id="performance-title">Fast enough for every commit</h2>
            <p>
              Validating one million records took 2.06 seconds and peaked at 670 MiB in the build tested for v0.2.0, on
              one Windows x64 machine.
            </p>
            <a className="text-link" href={`${github}/blob/0e89d0fa31ba5a75f9eb41c36f335a46ef5439dc/scripts/PERFORMANCE.md`}>
              Method and steps to reproduce
            </a>
          </div>
          <div>
            <table className="benchmark-table" data-play="">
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
                    <td className="bar-cell">
                      {/* Each bar takes the time it stands for. */}
                      <span
                        className="bar"
                        style={{ animationDuration: `${time}ms`, width: `calc((100% - 3.5rem) * ${time / slowest})` }}
                      />
                      {time.toLocaleString("en-US")}
                    </td>
                    <td>{memory}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <details className="benchmark-more">
              <summary><Icon name="caret-right" size={14} />All measurements and how they were taken</summary>
              <p>
                Median of three runs, including process startup. Memory is the highest peak working set. The three tools
                returned the same 100 IDs: Lattice loaded JSONL and YAML and emitted full records, while PyOxigraph and
                RDFLib loaded N-Triples and returned IDs through SPARQL.
              </p>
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
              <p>The CSV import builds were timed in separate sessions.</p>
            </details>
          </div>
        </section>

        <section aria-labelledby="start-title" className="section split lattice lattice-end" id="start" onPointerMove={light}>
          <div>
            <h2 id="start-title">Install Lattice</h2>
            <p>
              The {version} command line runs on Windows x64 and on Linux, x64 or ARM64, without a Rust toolchain. On
              macOS, build it from source.
            </p>
            <div className="actions">
              <a className={buttonVariants()} href={windowsDownload}>Download for Windows</a>
              <a className={buttonVariants({ variant: "secondary" })} href={docHref("install")}>Install guide</a>
            </div>
            <a className="text-link" href={releaseUrl}>Release notes and checksums</a>
          </div>
          <Tabs
            items={[
              {
                name: "Windows",
                content: <CodeBlock code={windowsInstall} filename="PowerShell" language="bash" onCopy={copied} wrap />,
              },
              {
                name: "Linux",
                content: <CodeBlock code={linuxInstall} filename="Terminal" language="bash" onCopy={copied} wrap />,
              },
              {
                name: "From source",
                content: <CodeBlock code={sourceInstall} filename="Needs Rust" language="bash" onCopy={copied} wrap />,
              },
            ]}
            label="Ways to install"
          />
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
  const page = pages.find((item) => `${url.pathname}/`.startsWith(`${base}${item.slug}/`));

  useEffect(() => {
    if (page) document.title = `${page.nav} – Lattice`;
  }, [page]);

  return (
    <>
      {slug !== null ? (
        <LoadBoundary key={slug} what="This page">
          <Suspense>
            <DocsPage hash={hash} slug={slug} />
          </Suspense>
        </LoadBoundary>
      ) : page ? (
        <LoadBoundary what="This page">
          <Suspense>{page.slug === "examples" ? <ExamplesPage /> : <AssistantsPage />}</Suspense>
        </LoadBoundary>
      ) : (
        <HomePage />
      )}
      <Toaster position="bottom-center" theme="system" toastOptions={{ className: "toast" }} />
    </>
  );
}

export default App;
