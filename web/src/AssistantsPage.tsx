import { CodeBlock } from "../vendor/affectui/code-block-clean";
import { buttonVariants } from "./components/ui/button";
import { Tabs } from "./components/ui/tabs";
import { docHref, github } from "./docs";
import { light, LatticeStreaks } from "./Lattice";
import { copied } from "./lib/utils";
import pages from "./pages.json";
import { SiteFooter, SiteHeader } from "./SiteChrome";

const { heading, description } = pages.find(({ slug }) => slug === "assistants")!;

// The 5,000-order columns of scripts/ANSWERS.md.
const results = [
  ["Right answers", "33 of 36", "36 of 36"],
  ["Median time per question", "15.1 s", "8.7 s"],
  ["Median tokens per question", "48,260", "40,412"],
  ["Cost of all 36 answers", "$0.63", "$0.08"],
];

// The set-up steps of docs/mcp.md.
const project = "/absolute/path/to/your/project";
const apps = [
  { name: "Claude Code", filename: "Terminal", language: "bash", code: `claude mcp add lattice -- lattice mcp ${project}` },
  {
    name: "Codex",
    filename: "~/.codex/config.toml",
    code: `[mcp_servers.lattice]\ncommand = "lattice"\nargs = ["mcp", "${project}"]`,
  },
  {
    name: "Other apps",
    filename: "MCP settings",
    language: "json",
    code: JSON.stringify({ mcpServers: { lattice: { command: "lattice", args: ["mcp", project] } } }, null, 2),
  },
];

export default function AssistantsPage() {
  return (
    <div className="site-shell">
      <SiteHeader />
      <main id="top">
        <section aria-labelledby="page-title" className="hero lattice" onPointerMove={light}>
          <LatticeStreaks />
          <div className="hero-copy">
            <h1 id="page-title">{heading}</h1>
            <div>
              <p>{description}</p>
              <div className="actions">
                <a className={buttonVariants()} href="#connect">Connect an assistant</a>
                <a className={buttonVariants({ variant: "secondary" })} href={docHref("mcp")}>Read the guide</a>
              </div>
            </div>
          </div>
          <div className="exchange">
            <p className="question">Which orders are waiting for payment, and who placed them?</p>
            <CodeBlock
              code={'{"class": "Order", "filters": ["status=pending"], "follow": ["customer"]}'}
              copyable={false}
              filename="query_records"
              language="json"
              wrap
            />
            <p>
              One order is waiting: <strong>ord-100</strong>, placed by <strong>Ada Lovelace</strong> on 1 December 2026.
            </p>
          </div>
        </section>

        <section aria-labelledby="measured-title" className="section split">
          <div>
            <h2 id="measured-title">The same questions, with and without</h2>
            <p>
              Claude Haiku 5.5 answered 12 questions about a generated shop with 5,000 orders, three times each. Every
              wrong answer was a sum over many orders.
            </p>
            <p>
              Neither side could run code, and a gap of three answers can be chance. The cost is the clearer difference.
              Lattice was a build newer than v0.3.0.
            </p>
            <a className="text-link" href={`${github}/blob/main/scripts/ANSWERS.md`}>Method and limits</a>
          </div>
          <table className="benchmark-table">
            <caption>5,000 orders, 36 answers on each side</caption>
            <thead>
              <tr>
                <th scope="col">Measure</th>
                <th scope="col">Plain tables</th>
                <th scope="col">Lattice</th>
              </tr>
            </thead>
            <tbody>
              {results.map(([measure, tables, lattice]) => (
                <tr key={measure}>
                  <th scope="row">{measure}</th>
                  <td>{tables}</td>
                  <td><strong>{lattice}</strong></td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>

        <section aria-labelledby="control-title" className="section band">
          <h2 id="control-title">It suggests, and you decide</h2>
          <div className="step">
            <div>
              <h3>Changes wait for you</h3>
              <p>
                Ask for an optional phone number on customers. The assistant saves a suggestion, and nothing in the project
                changes until you apply it in <code>lattice explore</code>.
              </p>
              <a className="text-link" href={docHref("explorer", "change-the-project")}>Review a change</a>
            </div>
            <CodeBlock
              code={`{
  "summary": "Add a phone number to customers",
  "changes": [{
    "op": "set",
    "path": ["classes", "Customer", "attributes", "phone"],
    "value": {"type": "string"}
  }]
}`}
              filename="propose_changes"
              language="json"
              onCopy={copied}
              wrap
            />
          </div>
          <div className="step">
            <div>
              <h3>Know what it can read</h3>
              <p>
                The server stays on one project and opens no network connection. The assistant can read every record in it,
                and may send what it reads to its model provider.
              </p>
              <a className="text-link" href={docHref("security")}>What stays private</a>
            </div>
            <CodeBlock
              code={`lattice mcp --read-only ${project}`}
              filename="Turn suggestions off"
              language="bash"
              onCopy={copied}
              wrap
            />
          </div>
        </section>

        <section aria-labelledby="connect-title" className="section split lattice lattice-end" id="connect" onPointerMove={light}>
          <div>
            <h2 id="connect-title">Connect an assistant</h2>
            <p>Install Lattice, then add its server to your app with the path of your project.</p>
            <div className="actions">
              <a className={buttonVariants()} href={docHref("install")}>Install Lattice</a>
              <a className={buttonVariants({ variant: "secondary" })} href={docHref("mcp", "teach-a-coding-agent")}>
                Teach a coding agent
              </a>
            </div>
          </div>
          <Tabs
            items={apps.map(({ name, ...block }) => ({ name, content: <CodeBlock {...block} onCopy={copied} wrap /> }))}
            label="Assistants"
          />
        </section>
      </main>
      <SiteFooter />
    </div>
  );
}
