import { SelectForChat } from "./SelectionChat";
import type { Reference } from "./ChatContext";
import { useState } from "react";
import type { Api, ClassInfo, Design, Detail, Link, Node, Project, Reviewable } from "./api";
import { Raw, useEdit } from "./Edit";
import Icon from "./icons";
import Menu from "./Menu";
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
          <Icon name={direction === "in" ? "arrow-left" : "arrow-right"} size={12} />
          <span className="sr-only">{direction === "in" ? "Linked from, by " : "Links to, by "}</span>
          {relation} <span className="count">{counts[relation]}</span>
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
                <button aria-label={`Remove the link to ${link.label}`} className="icon-button" onClick={() => onRemove(link)} title="Remove link" type="button">
                  <Icon name="x" />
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
        <div className="actions">
          <SelectForChat ask reference={{ kind: "record", class: record.class, id: record.id, as_of: asOf }} />
          {edit && info ? (
              <button onClick={() => edit(forms.recordForm(project, info, (text) => new Raw(text), record))} type="button">
                Edit
              </button>
          ) : null}
          <Menu label="More actions">
            <button onClick={() => onExpand(node)} type="button">Show links in graph</button>
            <button onClick={() => onHide(node)} type="button">Hide from graph</button>
            {edit && info?.relations.length ? (
              <button onClick={() => edit(forms.addLink(api, info, record.id))} type="button">Add link</button>
            ) : null}
            {edit && info ? (
              <button onClick={() => edit(forms.mergeRecords(api, record.class, record.id))} type="button">Merge with…</button>
            ) : null}
            {edit && info ? (
              <button className="danger" onClick={() => edit(forms.deleteRecord(record.class, record.id))} type="button">Delete</button>
            ) : null}
          </Menu>
        </div>
      </div>
      <section>
        <h3>Attributes</h3>
        <dl className="values">
          {names.map((name) => {
            const attribute = info?.attributes.find((item) => item.name === name);
            return (
              <div key={name}>
                <dt title={attribute?.type}>{name}</dt>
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
        <h3>Links</h3>
        {detail.out.length + detail.in.length === 0 ? <p className="muted">None</p> : null}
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
      <section>
        <h3>Record</h3>
        <dl className="values">
          <div>
            <dt>ID</dt>
            <dd>
              <button
                className="cell-button"
                onClick={() => navigator.clipboard.writeText(record.id).then(() => setCopied(record.id))}
                title={`Copy ${record.id}`}
                type="button"
              >
                {shortId(record.id)} <Icon name={copied === record.id ? "check" : "copy"} />
              </button>
              <span className="sr-only" role="status">{copied === record.id ? "Copied" : ""}</span>
            </dd>
          </div>
          <div>
            <dt>Updated</dt>
            <dd><When value={record.updated_at} /></dd>
          </div>
          {record.source ? <div><dt>Source</dt><dd>{record.source}</dd></div> : null}
        </dl>
      </section>
    </>
  );
}

/** Who answers for a definition, and whether it still says what a person agreed with. */
export function ReviewNote({ owner, review }: Pick<Reviewable, "owner" | "review">) {
  return (
    <>
      {owner ? <p className="muted">Owner: {owner}</p> : null}
      {review?.current ? <p className="muted">Reviewed by {review.by} on {review.date}</p> : null}
      {review && !review.current ? (
        <p className="review-old"><Icon name="warning-circle" size={14} /> Changed since {review.by} reviewed it on {review.date}</p>
      ) : null}
    </>
  );
}

function MemberActions({ edit, path, digest }: { edit: () => void; path: string[]; digest?: string }) {
  const open = useEdit()!;
  const name = path[path.length - 1];
  return (
    <Menu label={`Actions for ${name}`}>
      <button aria-label={`Edit ${name}`} onClick={edit} type="button">
        Edit
      </button>
      <button aria-label={`Rename ${name}`} onClick={() => open(forms.rename(`Rename ${name}`, path))} type="button">
        Rename
      </button>
      {digest ? (
        <button aria-label={`Mark ${name} as reviewed`} onClick={() => open(forms.markReviewed(name, path, digest))} type="button">
          Mark as reviewed
        </button>
      ) : null}
      <button aria-label={`Remove ${name}`} className="danger" onClick={() => open(forms.remove(`Remove ${name}`, path))} type="button">
        Remove
      </button>
    </Menu>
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
          {info.parent ? `, a kind of ${info.parent}` : ""}
        </p>
        <h2>{info.name}</h2>
        {info.description ? <p>{info.description}</p> : null}
        {info.synonyms.length ? <p className="muted">Also called {info.synonyms.join(", ")}</p> : null}
        <ReviewNote {...info} />
        <div className="actions">
          <SelectForChat ask reference={{ kind: "class", name: info.name }} />
          {edit && design && own ? (
            <>
              <button onClick={() => edit(forms.editClass(project, design, info.name))} type="button">
                Edit
              </button>
              <Menu label="More actions">
                <button onClick={() => edit(forms.rename(`Rename ${info.name}`, at))} type="button">Rename</button>
                <button onClick={() => edit(forms.markReviewed(info.name, at, info.digest))} type="button">Mark as reviewed</button>
                <button className="danger" onClick={() => edit(forms.remove(`Remove ${info.name}`, at))} type="button">Remove</button>
              </Menu>
            </>
          ) : null}
        </div>
        {edit && !own ? <p className="muted">Imported, so it is changed in the file it comes from.</p> : null}
      </div>
      <section>
        <h3>
          Attributes
          {edit && own ? (
            <button aria-label="Add attribute" className="icon-button" onClick={() => edit(forms.newAttribute(project, info))} title="Add attribute" type="button">
              <Icon name="plus" />
            </button>
          ) : null}
        </h3>
        {info.attributes.length ? null : <p className="muted">None</p>}
        <dl className="members">
          {info.attributes.map((item) => {
            const values = project.enums.find((entry) => entry.name === item.type)?.values;
            const rules = [
              item.required ? "required" : "optional",
              item.unique ? "unique" : "",
              item.many ? "many values" : "",
              item.min !== null ? `at least ${item.min}` : "",
              item.max !== null ? `at most ${item.max}` : "",
              item.unit ? `in ${item.unit}` : "",
            ].filter(Boolean);
            const sentence = rules.join(", ");
            return (
              <div key={item.name}>
                <dt>
                  <SelectForChat reference={{ kind: "attribute", class: info.name, name: item.name }} />
                  {item.name} <span className="muted">{item.type}</span>
                  {edit && design && own?.attributes?.[item.name] !== undefined ? (
                    <MemberActions
                      edit={() => edit(forms.editAttribute(project, design, info.name, item.name))}
                      path={[...at, "attributes", item.name]}
                    />
                  ) : null}
                </dt>
                <dd>
                  {item.description ? <p>{item.description}</p> : null}
                  <p>{sentence[0].toUpperCase() + sentence.slice(1)}</p>
                  {item.pattern ? <p>Matches <code>{item.pattern}</code></p> : null}
                  {values ? <p>One of {values.join(", ")}</p> : null}
                </dd>
              </div>
            );
          })}
        </dl>
      </section>
      <section>
        <h3>
          Relations
          {edit && own ? (
            <button aria-label="Add relation" className="icon-button" onClick={() => edit(forms.newRelation(project, info))} title="Add relation" type="button">
              <Icon name="plus" />
            </button>
          ) : null}
        </h3>
        {info.relations.length ? null : <p className="muted">None</p>}
        <dl className="members">
          {info.relations.map((item) => (
            <div key={item.name}>
              <dt>
                <SelectForChat reference={{ kind: "relation", class: info.name, name: item.name }} />
                {item.name} <span className="muted"><Icon name="arrow-right" size={12} /> {item.target}</span>
                {edit && design && own?.relations?.[item.name] !== undefined ? (
                  <MemberActions
                    edit={() => edit(forms.editRelation(project, design, info.name, item.name))}
                    path={[...at, "relations", item.name]}
                  />
                ) : null}
              </dt>
              <dd>
                {item.description ? <p>{item.description}</p> : null}
                <p>
                  {item.required ? "Required" : "Optional"}, {item.many ? "any number" : "at most one"}
                </p>
              </dd>
            </div>
          ))}
        </dl>
      </section>
      {info.metrics.length || (edit && own) ? (
        <section>
          <h3>
            Metrics
            {edit && own ? (
              <button aria-label="Add metric" className="icon-button" onClick={() => edit(forms.newMetric(info))} title="Add metric" type="button">
                <Icon name="plus" />
              </button>
            ) : null}
          </h3>
          {info.metrics.length ? null : <p className="muted">None</p>}
          <dl className="members">
            {info.metrics.map((item) => (
              <div key={item.name}>
                <dt>
                  <SelectForChat reference={{ kind: "metric", class: info.name, name: item.name }} />
                  {item.name}
                  {edit && design && own?.metrics?.[item.name] !== undefined ? (
                    <MemberActions
                      edit={() => edit(forms.editMetric(design, info.name, item.name))}
                      digest={item.digest}
                      path={[...at, "metrics", item.name]}
                    />
                  ) : null}
                </dt>
                <dd>
                  {item.description ? <p>{item.description}</p> : null}
                  {item.synonyms.length ? <p>Also called {item.synonyms.join(", ")}</p> : null}
                  <p><code>{item.definition}</code></p>
                  <ReviewNote {...item} />
                </dd>
              </div>
            ))}
          </dl>
        </section>
      ) : null}
    </>
  );
}
