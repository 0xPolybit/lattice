import { useState } from "react";
import type { ClassInfo, Detail, Link, Node, Project } from "./api";

export function show(value: unknown): string {
  if (Array.isArray(value)) return value.map(show).join(", ");
  if (value !== null && typeof value === "object") return JSON.stringify(value);
  return String(value);
}

export function Failure({ message, retry }: { message: string; retry: () => void }) {
  return (
    <div className="banner" role="alert">
      <span>{message}</span>
      <button onClick={retry} type="button">
        Try again
      </button>
    </div>
  );
}

/** Keeps both ends of a long id, which is where ids usually differ. */
export const shortId = (id: string) => (id.length > 28 ? `${id.slice(0, 14)}…${id.slice(-12)}` : id);

/** A date for reading, with the exact time on hover. */
function When({ value }: { value: string }) {
  return (
    <time dateTime={value} title={value}>
      {new Date(value).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })}
    </time>
  );
}

function Links({
  direction,
  links,
  counts,
  colorOf,
  onSelect,
}: {
  direction: "in" | "out";
  links: Link[];
  counts: Record<string, number>;
  colorOf: (name: string) => string;
  onSelect: (node: Node) => void;
}) {
  const relations = [...new Set(links.map((link) => link.relation))];
  return relations.map((relation) => {
    const group = links.filter((link) => link.relation === relation);
    return (
      <div className="link-group" key={direction + relation}>
        <h4>
          <span aria-hidden="true">{direction === "in" ? "← " : "→ "}</span>
          <span className="sr-only">{direction === "in" ? "Linked from, by " : "Links to, by "}</span>
          <code>{relation}</code> <span className="count">{counts[relation]}</span>
        </h4>
        <ul>
          {group.map((link) => (
            <li key={link.class + link.id}>
              <button className="row-button" onClick={() => onSelect(link)} type="button">
                <span className="swatch" style={{ background: colorOf(link.class) }} />
                <span className="grow">{link.label}</span>
                <span className="muted">{link.class}</span>
              </button>
            </li>
          ))}
        </ul>
        {counts[relation] > group.length ? <p className="muted">{counts[relation] - group.length} more not shown</p> : null}
      </div>
    );
  });
}

export function RecordDetails({
  detail,
  info,
  colorOf,
  onSelect,
  onExpand,
  onHide,
}: {
  detail: Detail;
  info: ClassInfo | undefined;
  colorOf: (name: string) => string;
  onSelect: (node: Node) => void;
  onExpand: (node: Node) => void;
  onHide: (node: Node) => void;
}) {
  const [copied, setCopied] = useState("");
  const { record } = detail;
  const node = { class: record.class, id: record.id, label: detail.label };
  const names = Object.keys(record.attrs);
  return (
    <>
      <div className="details-head">
        <p className="kind">
          <span className="swatch" style={{ background: colorOf(record.class) }} />
          {record.class}
        </p>
        <h2>{detail.label}</h2>
        <p className="muted">
          <button
            className="text-button"
            onClick={() => navigator.clipboard.writeText(record.id).then(() => setCopied(record.id))}
            title={record.id}
            type="button"
          >
            <code>{shortId(record.id)}</code> {copied === record.id ? "copied" : "copy"}
          </button>
        </p>
        <p className="muted">
          Updated <When value={record.updated_at} />
          {record.source ? ` · from ${record.source}` : ""}
        </p>
        <div className="actions">
          <button onClick={() => onExpand(node)} type="button">
            Show links in graph
          </button>
          <button onClick={() => onHide(node)} type="button">
            Hide
          </button>
        </div>
      </div>
      <section>
        <h3>
          Attributes <span className="count">{names.length}</span>
        </h3>
        <dl>
          {names.map((name) => {
            const attribute = info?.attributes.find((item) => item.name === name);
            return (
              <div key={name}>
                <dt>
                  <code>{name}</code>
                  {attribute ? <span className="muted"> {attribute.type}</span> : null}
                </dt>
                <dd>
                  {show(record.attrs[name])}
                  {attribute?.unit ? ` ${attribute.unit}` : ""}
                </dd>
              </div>
            );
          })}
        </dl>
      </section>
      <section>
        <h3>Relationships</h3>
        {detail.out.length + detail.in.length === 0 ? <p className="muted">No links.</p> : null}
        <Links colorOf={colorOf} counts={detail.out_counts} direction="out" links={detail.out} onSelect={onSelect} />
        <Links colorOf={colorOf} counts={detail.in_counts} direction="in" links={detail.in} onSelect={onSelect} />
      </section>
    </>
  );
}

export function ClassDetails({
  info,
  project,
  colorOf,
}: {
  info: ClassInfo;
  project: Project;
  colorOf: (name: string) => string;
}) {
  return (
    <>
      <div className="details-head">
        <p className="kind">
          <span className="swatch" style={{ background: colorOf(info.name) }} />
          {info.abstract ? "Abstract class" : "Class"}
          {info.parent ? ` · is a ${info.parent}` : ""}
        </p>
        <h2>{info.name}</h2>
        {info.description ? <p>{info.description}</p> : null}
        {info.synonyms.length ? <p className="muted">Also called {info.synonyms.join(", ")}</p> : null}
        <p className="muted">{info.count} records</p>
      </div>
      <section>
        <h3>
          Attributes <span className="count">{info.attributes.length}</span>
        </h3>
        <dl>
          {info.attributes.map((item) => {
            const values = project.enums.find((entry) => entry.name === item.type)?.values;
            const rules = [
              item.required ? "required" : "optional",
              item.unique ? "unique" : "",
              item.many ? "many values" : "",
              item.min !== null ? `at least ${item.min}` : "",
              item.max !== null ? `at most ${item.max}` : "",
              item.pattern ? `matches ${item.pattern}` : "",
              item.unit ? `in ${item.unit}` : "",
            ].filter(Boolean);
            return (
              <div key={item.name}>
                <dt>
                  <code>{item.name}</code> <span className="muted">{item.type}</span>
                </dt>
                <dd>
                  {item.description ? <p>{item.description}</p> : null}
                  <p>{rules.join(" · ")}</p>
                  {values ? <p>One of: {values.join(", ")}</p> : null}
                </dd>
              </div>
            );
          })}
        </dl>
      </section>
      <section>
        <h3>
          Relations <span className="count">{info.relations.length}</span>
        </h3>
        <dl>
          {info.relations.map((item) => (
            <div key={item.name}>
              <dt>
                <code>{item.name}</code> <span className="muted">→ {item.target}</span>
              </dt>
              <dd>
                {item.description ? <p>{item.description}</p> : null}
                <p>
                  {item.required ? "required" : "optional"} · {item.many ? "any number" : "at most one"}
                </p>
              </dd>
            </div>
          ))}
        </dl>
      </section>
    </>
  );
}
