import { useState } from "react";
import { Button } from "../vendor/affectui/button-clean";
import { CodeBlock } from "../vendor/affectui/code-block-clean";
import { examples } from "./data/examples";
import SchemaGraph from "./SchemaGraph";
import latticeMark from "../../assets/brand/lattice-mark-github-dark.svg";

const github = "https://github.com/0xPolybit/lattice";
const selectedExample = (id: string) => examples.find((example) => example.id === id) ?? examples[0];

function ExportPreview() {
  const [activeId, setActiveId] = useState<string>("yaml");
  const active = selectedExample(activeId);

  return (
    <div className="export-preview" data-ui="export-preview">
      <div aria-label="Choose a source or generated example" className="export-options" role="group">
        {examples.map((example) => (
          <Button
            aria-pressed={activeId === example.id}
            className="export-option"
            key={example.id}
            onClick={() => setActiveId(example.id)}
            size="sm"
            variant={activeId === example.id ? "primary" : "ghost"}
          >
            {example.name}
          </Button>
        ))}
      </div>
      <CodeBlock
        code={active.code}
        filename={active.file}
        language={active.language}
        maxHeight="30rem"
      />
    </div>
  );
}

function App() {
  return (
    <div className="site-shell">
      <header className="site-header mx-auto flex w-full max-w-[1440px] items-center justify-between px-5 py-5 sm:px-8 lg:px-12">
        <a aria-label="Lattice home" className="brand-lockup" href="#top">
          <img alt="" className="brand-mark" height="34" src={latticeMark} width="34" />
          <span>Lattice</span>
        </a>
        <nav aria-label="Main navigation" className="main-nav hidden items-center gap-8 sm:flex">
          <a href="#exports">Exports</a>
          <a href="#workflow">Workflow</a>
          <a href="#bindings">APIs</a>
        </nav>
        <a className="header-action" href={github} rel="noreferrer" target="_blank">
          View source
        </a>
      </header>

      <main id="top">
        <section className="hero mx-auto grid w-full max-w-[1440px] items-center gap-12 px-5 pb-24 pt-12 sm:px-8 md:grid-cols-[0.9fr_1.1fr] md:gap-8 md:py-20 lg:px-12">
          <div className="hero-copy">
            <h1 className="display-title">
              <span>Ontology design</span>
              <span>in plain YAML</span>
            </h1>
            <p className="hero-lead">
              Define a domain schema once. Check it with the Rust core, then export formats and types your tools can use.
            </p>
            <div className="hero-actions">
              <a className="action-primary" href="#start">Build from source</a>
              <a className="action-secondary" href={github + "/tree/main/docs"}>Read the docs</a>
            </div>
            <p className="release-note">The command and bindings build from this repository. Registry packages are not published yet.</p>
          </div>
          <SchemaGraph />
        </section>

        <section aria-labelledby="exports-title" className="exports-section" id="exports">
          <div className="section-wrap mx-auto grid w-full max-w-[1440px] gap-12 px-5 py-20 sm:px-8 md:grid-cols-[0.7fr_1.3fr] md:gap-16 md:py-28 lg:px-12">
            <div className="section-intro">
              <h2 id="exports-title">One schema. Six export formats.</h2>
              <p>
                Lattice keeps the domain model in YAML and exports OWL, SHACL, JSON Schema, Python, TypeScript, and Markdown.
                Switch the preview to see the checked-in shop example and its generated outputs.
              </p>
              <a className="text-link" href={github + "/tree/main/crates/lattice-ontology/tests/golden/export"}>
                Browse the golden exports
              </a>
            </div>
            <ExportPreview />
          </div>
        </section>

        <section aria-labelledby="workflow-title" className="workflow-section" id="workflow">
          <div className="section-wrap mx-auto w-full max-w-[1440px] px-5 py-20 sm:px-8 md:py-28 lg:px-12">
            <div className="workflow-heading">
              <h2 id="workflow-title">From file to working model.</h2>
              <p>Keep the source in your project. Use the same checks in local work and CI.</p>
            </div>
            <ol className="workflow-steps">
              <li>
                <h3>Write the schema</h3>
                <p>Classes, attributes, relations, enums, and constraints live in ontology.yaml.</p>
                <code>ontology.yaml</code>
              </li>
              <li>
                <h3>Check the design</h3>
                <p>Get file locations, plain-language diagnostics, and actionable hints.</p>
                <code>lattice check</code>
              </li>
              <li>
                <h3>Review a class</h3>
                <p>Inspect the full model or ask for one class and its inherited members.</p>
                <code>lattice show Order</code>
              </li>
              <li>
                <h3>Export for a tool</h3>
                <p>Write standards, application types, or a readable Markdown reference.</p>
                <code>lattice export typescript</code>
              </li>
            </ol>
          </div>
        </section>

        <section aria-labelledby="bindings-title" className="bindings-section" id="bindings">
          <div className="section-wrap mx-auto grid w-full max-w-[1440px] gap-12 px-5 py-20 sm:px-8 md:grid-cols-[0.8fr_1.2fr] md:gap-16 md:py-28 lg:px-12">
            <div className="section-intro">
              <h2 id="bindings-title">One Rust core across languages.</h2>
              <p>
                The command line, Python package, and Node package call the same schema operations. Build each binding from
                the checkout while the registry releases are prepared.
              </p>
              <a className="text-link" href={github + "/blob/main/docs/10-install-and-distribution.md"}>
                See source-build instructions
              </a>
            </div>
            <div className="binding-examples" data-ui="binding-examples">
              <div className="binding-example" data-ui="api-example">
                <h3>Python</h3>
                <CodeBlock
                  code={'import lattice_ontology as lattice\n\nproject = lattice.Project.open("examples/shop")\nassert project.is_valid()\nprint(project.classes())'}
                  filename="app.py"
                  language="python"
                  maxHeight="12rem"
                />
              </div>
              <div className="binding-example" data-ui="api-example">
                <h3>Node</h3>
                <CodeBlock
                  code={'import { Project } from "lattice-ontology";\n\nconst project = Project.open("examples/shop");\nif (!project.isValid()) throw new Error("Invalid schema");'}
                  filename="app.ts"
                  language="typescript"
                  maxHeight="12rem"
                />
              </div>
            </div>
          </div>
        </section>

        <section aria-labelledby="start-title" className="start-section" id="start">
          <div className="section-wrap start-wrap mx-auto grid w-full max-w-[1440px] gap-10 px-5 py-20 sm:px-8 md:grid-cols-2 md:items-center md:py-28 lg:px-12">
            <div className="section-intro">
              <h2 id="start-title">Start with the shop model.</h2>
              <p>
                Clone the repository, install the CLI from source, and run the same checks used by the example project.
              </p>
              <div className="start-actions">
                <a className="action-primary" href={github} rel="noreferrer" target="_blank">Open the repository</a>
                <a className="action-secondary" href={github + "/blob/main/docs/16-shop-tutorial.md"}>Follow the tutorial</a>
              </div>
            </div>
            <div className="install-fragment" data-ui="install-example">
              <CodeBlock
                code={'git clone https://github.com/0xPolybit/lattice\ncd lattice\ncargo install --path crates/lattice-ontology --locked\ncd examples/shop\nlattice check'}
                filename="Terminal"
                language="bash"
                maxHeight="12rem"
              />
            </div>
          </div>
        </section>
      </main>

      <footer className="site-footer mx-auto flex w-full max-w-[1440px] flex-col gap-8 px-5 py-10 sm:flex-row sm:items-center sm:justify-between sm:px-8 lg:px-12">
        <a aria-label="Lattice home" className="brand-lockup" href="#top">
          <img alt="" className="brand-mark" height="30" src={latticeMark} width="30" />
          <span>Lattice</span>
        </a>
        <p>Ontology design in plain YAML.</p>
        <div className="footer-links">
          <a href={github + "/blob/main/LICENSE"}>MIT License</a>
          <a href={github} rel="noreferrer" target="_blank">GitHub</a>
        </div>
      </footer>
    </div>
  );
}

export default App;
