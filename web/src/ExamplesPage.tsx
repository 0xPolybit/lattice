import { CodeBlock } from "../vendor/affectui/code-block-clean";
import hrYaml from "../../examples/package-share/consumer/ontology.yaml?raw";
import workforceYaml from "../../examples/package-share/npm-package/ontology/ontology.yaml?raw";
import clinicYaml from "../../examples/clinic/ontology.yaml?raw";
import clinicQuestions from "../../examples/clinic/competency-questions.json";
import schemaOrgYaml from "../../examples/shop-interoperability/ontology.yaml?raw";
import shopYaml from "../../examples/shop/ontology.yaml?raw";
import shopQuestions from "../../examples/shop/competency-questions.json";
import { buttonVariants } from "./components/ui/button";
import { Tabs } from "./components/ui/tabs";
import { docHref, github } from "./docs";
import { LatticeStreaks, light } from "./Lattice";
import { copied } from "./lib/utils";
import pages from "./pages.json";
import { SiteFooter, SiteHeader } from "./SiteChrome";

const { heading, description } = pages.find(({ slug }) => slug === "examples")!;

/** The file from its classes on, or from another line. */
const from = (yaml: string, start = "classes:") => yaml.replace(/\r/g, "").slice(yaml.replace(/\r/g, "").indexOf(start));
/** What `lattice test` prints. A test runs the same questions. */
const passed = ({ questions }: { questions: { question: string }[] }) =>
  questions.map(({ question }) => `PASS ${question}`).join("\n");

type Link = [relation: string, to: string];
const examples: {
  title: string;
  text: string;
  folder: string;
  from: string;
  to: [Link, Link];
  tabs: { name: string; filename: string; language?: string; code: string }[];
}[] = [
  {
    title: "A shop",
    text: "Customers, products, and orders. An order belongs to exactly one customer, a price is never negative, and no two customers share an email address.",
    folder: "shop",
    from: "Order",
    to: [["customer", "Customer"], ["items", "Product"]],
    tabs: [
      { name: "Definition", filename: "ontology.yaml", language: "yaml", code: from(shopYaml) },
      { name: "Tested answers", filename: "lattice test", code: passed(shopQuestions) },
    ],
  },
  {
    title: "A clinic",
    text: "Visits between a patient and a provider. A visit needs both, and its status is one of four words, so “canceled” with one L is caught as a mistake.",
    folder: "clinic",
    from: "Appointment",
    to: [["patient", "Patient"], ["provider", "Provider"]],
    tabs: [
      { name: "Definition", filename: "ontology.yaml", language: "yaml", code: from(clinicYaml, "enums:") },
      { name: "Tested answers", filename: "lattice test", code: passed(clinicQuestions) },
    ],
  },
  {
    title: "Schema.org terms",
    text: "A shop that says its offers are Schema.org offers and adds its own rules. Tools that know the public terms can read its export.",
    folder: "shop-interoperability",
    from: "ShopOffer",
    to: [["is a", "Offer"], ["item", "ShopProduct"]],
    tabs: [
      { name: "Definition", filename: "ontology.yaml", language: "yaml", code: from(schemaOrgYaml, "imports:") },
      {
        name: "Load records",
        filename: "Terminal",
        code: `$ lattice import products.csv --as ShopProduct --id-column id
Imported 1 row(s) into ShopProduct; rejected 0 row(s).
$ lattice import offers.json --as ShopOffer --id-column id
Imported 1 row(s) into ShopOffer; rejected 0 row(s).
$ lattice check-data
Record data is valid.`,
      },
    ],
  },
  {
    title: "Shared packages",
    text: "An onboarding project that reuses what other teams mean by a person and an employment. One package comes from Python and one from npm, both pinned in a lock file.",
    folder: "package-share",
    from: "Onboarding",
    to: [["employment", "Employment"], ["buddy", "Person"]],
    tabs: [
      { name: "Project", filename: "consumer/ontology.yaml", language: "yaml", code: from(hrYaml, "imports:") },
      { name: "npm package", filename: "npm-package/ontology/ontology.yaml", language: "yaml", code: from(workforceYaml, "imports:") },
    ],
  },
];

function Chip({ x, y, name, on }: { x: number; y: number; name: string; on?: boolean }) {
  return (
    <g transform={`translate(${x} ${y})`}>
      <rect className={on ? "sheet on" : "sheet"} height="34" rx="10" width="118" x="-59" y="-17" />
      <text y="4.5">{name}</text>
    </g>
  );
}

/** One class and what it links to. */
function Schema({ name, to }: { name: string; to: [Link, Link] }) {
  return (
    <svg
      aria-label={to.map(([relation, target]) => `${name} ${relation} ${target}`).join(", ")}
      className="art schema"
      role="img"
      viewBox="0 0 400 170"
    >
      {to.map(([relation, target], index) => {
        const y = index ? 125 : 45;
        return (
          <g key={target}>
            <path className="link" d={`M140 85h28q12 0 12 ${index ? 12 : -12}V${index ? 113 : 57}q0 ${index ? 12 : -12} 12 ${index ? 12 : -12}h71`} />
            <path className="link" d={`m257 ${y - 5} 6 5-6 5`} />
            <text className="relation" x="226" y={y - 8}>{relation}</text>
            <Chip name={target} x={323} y={y} />
          </g>
        );
      })}
      <Chip name={name} on x={80} y={85} />
    </svg>
  );
}

export default function ExamplesPage() {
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
                <a className={buttonVariants()} href={docHref("quickstart")}>Build the shop yourself</a>
                <a className={buttonVariants({ variant: "secondary" })} href={`${github}/tree/main/examples`}>All files</a>
              </div>
            </div>
          </div>
        </section>

        {examples.map(({ title, text, folder, from: name, to, tabs }, index) => (
          <section aria-labelledby={folder} className={index % 2 ? "section split" : "section split band"} key={folder}>
            <div>
              <h2 id={folder}>{title}</h2>
              <p>{text}</p>
              <Schema name={name} to={to} />
              <a className="text-link" href={`${github}/tree/main/examples/${folder}`}>Open the folder</a>
            </div>
            <Tabs
              items={tabs.map(({ name, ...block }) => ({
                name,
                content: <CodeBlock {...block} onCopy={copied} wrap />,
              }))}
              label={title}
            />
          </section>
        ))}

        <section aria-labelledby="try-title" className="section split lattice lattice-end" onPointerMove={light}>
          <div>
            <h2 id="try-title">Run one, then break it</h2>
            <p>Change a status or a link in the clinic’s records, and run the last two commands again.</p>
            <div className="actions">
              <a className={buttonVariants()} href={docHref("install")}>Install Lattice</a>
              <a className={buttonVariants({ variant: "secondary" })} href={docHref("tutorial")}>Model your own domain</a>
            </div>
          </div>
          <CodeBlock
            code={`git clone ${github}\ncd lattice/examples/clinic\nlattice check-data\nlattice test`}
            filename="Terminal"
            language="bash"
            onCopy={copied}
            wrap
          />
        </section>
      </main>
      <SiteFooter />
    </div>
  );
}
