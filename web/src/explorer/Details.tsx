import { SelectForChat } from "./SelectionChat";
import type { Reference } from "./ChatContext";
import { useState } from "react";
import type { Api, ClassInfo, Design, Detail, Link, Node, Project } from "./api";
import { Raw, useEdit } from "./Edit";
import * as forms from "./forms";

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
  onRemove,
  reference,
}: {
  direction: "in" | "out";
  links: Link[];
  counts: Record<string, number>;
  colorOf: (name: string) => string;
  onSelect: (node: Node) => void;
  /** Given for links that can be removed here. */
  onRemove?: (link: Link) => void;
  reference: (link: Link) => Reference;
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
              <SelectForChat reference={reference(link)} />
              <button className="row-button" onClick={() => onSelect(link)} type="button">
                <span className="swatch" style={{ background: colorOf(link.class) }} />
                <span className="grow">{link.label}</span>
                <span className="muted">{link.class}</span>
              </button>
              {onRemove ? (
                <button aria-label={`Remove the link to ${link.label}`} onClick={() => onRemove(link)} type="button">
                  ×
                </button>
              ) : null}
            </li>
          ))}
        </ul>
        {counts[relation] > group.length ? <p className="muted">{counts[relation] - group.length} more not shown</p> : null}
      </div>
    );
  });
}

export function RecordDetails({
  api,
  project,
  asOf,
  detail,
  info,
  colorOf,
  onSelect,
  onExpand,
  onHide,
}: {
  api: Api;
  project: Project;
  /** A record as it was on an earlier date, which cannot be changed. */
  asOf?: string;
  detail: Detail;
  info: ClassInfo | undefined;
  colorOf: (name: string) => string;
  onSelect: (node: Node) => void;
  onExpand: (node: Node) => void;
  onHide: (node: Node) => void;
}) {
  const [copied, setCopied] = useState("");
  const editor = useEdit();
  const edit = asOf ? null : editor;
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
          <SelectForChat ask reference={{ kind: "record", class: record.class, id: record.id, as_of: asOf }} />
          <button onClick={() => onExpand(node)} type="button">
            Show links in graph
          </button>
          <button onClick={() => onHide(node)} type="button">
            Hide
          </button>
          {edit && info ? (
            <>
              <button onClick={() => edit(forms.recordForm(project, info, (text) => new Raw(text), record))} type="button">
                Edit
              </button>
              {info.relations.length ? (
                <button onClick={() => edit(forms.addLink(api, info, record.id))} type="button">
                  Add link
                </button>
              ) : null}
              <button onClick={() => edit(forms.deleteRecord(record.class, record.id))} type="button">
                Delete
              </button>
            </>
          ) : null}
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
        <Links
          colorOf={colorOf}
          counts={detail.out_counts}
          direction="out"
          reference={(link) => ({ kind: "link", class: record.class, id: record.id, relation: link.relation,
            target_class: link.class, target_id: link.id, as_of: asOf })}
          links={detail.out}
          onRemove={edit ? (link) => edit(forms.unlink(record.class, record.id, link)) : undefined}
          onSelect={onSelect}
        />
        <Links reference={(link) => ({ kind: "link", class: link.class, id: link.id, relation: link.relation,
          target_class: record.class, target_id: record.id, as_of: asOf })}
          colorOf={colorOf} counts={detail.in_counts} direction="in" links={detail.in} onSelect={onSelect} />
      </section>
    </>
  );
}

function MemberActions({ edit, path }: { edit: () => void; path: string[] }) {
  const open = useEdit()!;
  const name = path[path.length - 1];
  return (
    <div className="actions">
      <button aria-label={`Edit ${name}`} onClick={edit} type="button">
        Edit
      </button>
      <button aria-label={`Rename ${name}`} onClick={() => open(forms.rename(`Rename ${name}`, path))} type="button">
        Rename
      </button>
      <button aria-label={`Remove ${name}`} onClick={() => open(forms.remove(`Remove ${name}`, path))} type="button">
        Remove
      </button>
    </div>
  );
}

export function ClassDetails({
  info,
  project,
  design,
  colorOf,
}: {
  info: ClassInfo;
  project: Project;
  design: Design | null;
  colorOf: (name: string) => string;
}) {
  const edit = useEdit();
  // Only what this file declares can be changed; an imported or inherited member lives elsewhere.
  const own = design?.ontology.classes?.[info.name];
  const at = ["classes", info.name];
  return (
    <>
      <div className="details-head">
        <p className="kind">
          <span className="swatch" style={{ background: colorOf(info.name) }} />
          {info.abstract ? "Abstract class" : "Class"}
          {info.parent ? ` · is a ${info.parent}` : ""}
        </p>
        <h2>{info.name}</h2>
        <SelectForChat ask reference={{ kind: "class", name: info.name }} />
        {info.description ? <p>{info.description}</p> : null}
        {info.synonyms.length ? <p className="muted">Also called {info.synonyms.join(", ")}</p> : null}
        <p className="muted">{info.count} records</p>
        {edit && design && own ? (
          <div className="actions">
            <button onClick={() => edit(forms.editClass(project, design, info.name))} type="button">
              Edit
            </button>
            <button onClick={() => edit(forms.rename(`Rename ${info.name}`, at))} type="button">
              Rename
            </button>
            <button onClick={() => edit(forms.remove(`Remove ${info.name}`, at))} type="button">
              Remove
            </button>
          </div>
        ) : null}
        {edit && !own ? <p className="muted">Imported, so it is changed in the file it comes from.</p> : null}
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
                  <SelectForChat reference={{ kind: "attribute", class: info.name, name: item.name }} />
                  <code>{item.name}</code> <span className="muted">{item.type}</span>
                </dt>
                <dd>
                  {item.description ? <p>{item.description}</p> : null}
                  <p>{rules.join(" · ")}</p>
                  {values ? <p>One of: {values.join(", ")}</p> : null}
                  {edit && design && own?.attributes?.[item.name] !== undefined ? (
                    <MemberActions
                      edit={() => edit(forms.editAttribute(project, design, info.name, item.name))}
                      path={[...at, "attributes", item.name]}
                    />
                  ) : null}
                </dd>
              </div>
            );
          })}
        </dl>
        {edit && own ? (
          <button onClick={() => edit(forms.newAttribute(project, info))} type="button">
            Add attribute
          </button>
        ) : null}
      </section>
      <section>
        <h3>
          Relations <span className="count">{info.relations.length}</span>
        </h3>
        <dl>
          {info.relations.map((item) => (
            <div key={item.name}>
              <dt>
                <SelectForChat reference={{ kind: "relation", class: info.name, name: item.name }} />
                <code>{item.name}</code> <span className="muted">→ {item.target}</span>
              </dt>
              <dd>
                {item.description ? <p>{item.description}</p> : null}
                <p>
                  {item.required ? "required" : "optional"} · {item.many ? "any number" : "at most one"}
                </p>
                {edit && design && own?.relations?.[item.name] !== undefined ? (
                  <MemberActions
                    edit={() => edit(forms.editRelation(project, design, info.name, item.name))}
                    path={[...at, "relations", item.name]}
                  />
                ) : null}
              </dd>
            </div>
          ))}
        </dl>
        {edit && own ? (
          <button onClick={() => edit(forms.newRelation(project, info))} type="button">
            Add relation
          </button>
        ) : null}
      </section>
    </>
  );
}
