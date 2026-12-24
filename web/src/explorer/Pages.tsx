import { SelectForChat, useSelection } from "./SelectionChat";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { keyOf, type Api, type Checks, type Design, type Duplicates, type Params, type Edge, type Key, type Node, type Project, type Questions } from "./api";
import { ClassDetails, Failure, ReviewNote, show } from "./Details";
import { useEdit } from "./Edit";
import * as forms from "./forms";
import Graph from "./Graph";
import Icon from "./icons";
import Menu from "./Menu";

function useData<T>(api: Api, route: string, version: number, params?: Params) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    api<T>(route, params)
      .then((value) => {
        if (!live) return;
        setData(value);
        setError("");
      })
      .catch((reason: Error) => live && setError(reason.message));
    return () => {
      live = false;
    };
  }, [api, route, version, params]);
  return { data, error };
}

export function OntologyPage({
  project,
  design,
  colorOf,
  start,
}: {
  /** A class that another page asked to open. */
  start: string;
  project: Project;
  design: Design | null;
  colorOf: (name: string) => string;
}) {
  const edit = useEdit();
  const selection = useSelection();
  const [name, setName] = useState(start);
  const { nodes, edges } = useMemo(() => {
    const nodes: Node[] = project.classes.map((item) => ({ class: item.name, id: item.name, label: item.name }));
    const position = new Map(project.classes.map((item, index) => [item.name, index]));
    const edges: Edge[] = project.classes.flatMap((item, from) =>
      item.relations.flatMap((relation) => {
        const to = position.get(relation.target);
        return to === undefined ? [] : [{ from, to, relation: relation.name }];
      }),
    );
    for (const [from, item] of project.classes.entries()) {
      const to = item.parent === null ? undefined : position.get(item.parent);
      if (to !== undefined) edges.push({ from, to, relation: "is a" });
    }
    return { nodes, edges };
  }, [project]);
  // A renamed or removed class leaves the selection behind.
  const info = project.classes.find((item) => item.name === name) ?? project.classes[0];
  return (
    <div className="explorer inspecting">
      <aside aria-label="Classes and enums" className="pane classes">
        <h3>
          Classes
          {edit ? (
            <button aria-label="Add class" className="icon-button" onClick={() => edit(forms.newClass(project))} title="Add class" type="button">
              <Icon name="plus" />
            </button>
          ) : null}
        </h3>
        <ul>
          {project.classes.map((item) => (
            <li key={item.name}>
              <SelectForChat reference={{ kind: "class", name: item.name }} />
              <button
                aria-pressed={item.name === info?.name}
                className="row-button"
                onClick={() => setName(item.name)}
                type="button"
              >
                <span className="swatch" style={{ background: colorOf(item.name) }} />
                <span className="grow">{item.name}</span>
                <span className="count">{item.count}</span>
              </button>
            </li>
          ))}
        </ul>
        <h3>
          Enums
          {edit ? (
            <button aria-label="Add enum" className="icon-button" onClick={() => edit(forms.newEnum(project))} title="Add enum" type="button">
              <Icon name="plus" />
            </button>
          ) : null}
        </h3>
        {project.enums.length === 0 ? <p className="muted">None</p> : null}
        <ul>
          {project.enums.map((item) => (
            <li key={item.name}>
              <SelectForChat reference={{ kind: "enum", name: item.name }} />
              <details className="enum-details" open={selection?.enabled}><summary><Icon name="caret-right" size={12} /><span className="grow">{item.name}</span> <span className="count">{item.values.length}</span></summary>
              <ul>{item.values.map((value) => <li key={value}>
                <SelectForChat reference={{ kind: "enum_value", name: item.name, value }} /> {value}
              </li>)}</ul>
              <ReviewNote {...item} />
              {selection?.enabled ? null : <div className="actions">
                <SelectForChat ask reference={{ kind: "enum", name: item.name }} />
                {edit && design?.ontology.enums?.[item.name] ? <Menu label={`Actions for ${item.name}`}>
                  <button onClick={() => edit(forms.editEnum(design, item.name))} type="button">
                    Edit
                  </button>
                  <button onClick={() => edit(forms.rename(`Rename ${item.name}`, ["enums", item.name]))} type="button">
                    Rename
                  </button>
                  <button onClick={() => edit(forms.renameValue(item.name, item.values))} type="button">
                    Rename a value
                  </button>
                  <button onClick={() => edit(forms.markReviewed(item.name, ["enums", item.name], item.digest))} type="button">
                    Mark as reviewed
                  </button>
                  <button className="danger" onClick={() => edit(forms.remove(`Remove ${item.name}`, ["enums", item.name]))} type="button">
                    Remove
                  </button>
                </Menu> : null}
              </div>}
              </details>
            </li>
          ))}
        </ul>
      </aside>
      <section aria-label="Ontology graph" className="main">
        <Graph
          colorOf={colorOf}
          edges={edges}
          nodes={nodes}
          onSelect={(node) => selection?.enabled ? selection.toggle({ kind: "class", name: node.class }) : setName(node.class)}
          isSelected={selection?.enabled ? (node) => selection.contains({ kind: "class", name: node.class }) : undefined}
          selected={info ? keyOf({ class: info.name, id: info.name }) : null}
        />
      </section>
      <aside aria-label="Selected class" className="pane details">
        {info ? <ClassDetails colorOf={colorOf} design={design} info={info} project={project} /> : null}
      </aside>
    </div>
  );
}

/** The IDs of the rows in `from` that no row of `other` has. */
function missing(from: unknown[], other: unknown[]): string[] {
  const ids = (rows: unknown[]) =>
    rows.map((row) => (row !== null && typeof row === "object" && "id" in row ? String(row.id) : show(row)));
  const present = new Set(ids(other));
  return ids(from).filter((id) => !present.has(id));
}

export function QuestionsHeading({ project }: { project: Project }) {
  const edit = useEdit();
  return (
    <>
      <h1>Questions</h1>
      {edit ? (
        <button onClick={() => edit(forms.questionForm(project))} type="button">
          <Icon name="plus" />
          Add question
        </button>
      ) : null}
    </>
  );
}

export function QuestionsPage({
  api,
  project,
  design,
  version,
  open,
  retry,
}: {
  api: Api;
  project: Project;
  design: Design | null;
  version: number;
  open: (key: Key) => void;
  retry: () => void;
}) {
  const edit = useEdit();
  const [failedOnly, setFailedOnly] = useState(false);
  const written = design?.questions?.questions ?? [];
  const { data, error } = useData<Questions>(api, "questions", version);
  if (error) return <Failure message={error} retry={retry} />;
  if (!data) return <p className="page muted">Running the questions…</p>;
  const failed = data.questions.filter((item) => !item.passed).length;
  return (
    <div className="page report-page">
      {data.questions.length === 0 ? (
        <p>
          This project has no questions yet. Save them with their expected rows in{" "}
          <code>competency-questions.json</code>, as the{" "}
          <a href="https://0xpolybit.github.io/lattice/docs/testing/" rel="noreferrer" target="_blank">
            testing guide
          </a>{" "}
          shows.
        </p>
      ) : (
        <div className="report-status">
          <h2>{failed ? `${failed} of ${data.questions.length} failed` : `All ${data.questions.length} passed`}</h2>
          {failed > 0 && <label className="check"><input type="checkbox" checked={failedOnly}
            onChange={(event) => setFailedOnly(event.target.checked)} />Failed only</label>}
        </div>
      )}
      <ul className="cards question-list">
        {data.questions.filter((item) => !failedOnly || !failed || !item.passed).map((item) => (
          <li key={item.number}>
            <SelectForChat ask="icon" reference={{ kind: "question", number: item.number, text: item.question }} />
            <details open={!item.passed}>
              <summary>
                <span className={item.passed ? "result pass" : "result fail"} title={item.passed ? "Passed" : "Failed"}>
                  <Icon name={item.passed ? "check-circle" : "x-circle"} size={18} />
                  <span className="sr-only">{item.passed ? "Passed: " : "Failed: "}</span>
                </span>
                <span className="grow">{item.question}</span>
                <Icon name="caret-right" size={14} />
              </summary>
              {item.passed ? null : (
                <>
                  {missing(item.actual, item.expected).map((id) => (
                    <p key={id}>
                      Unexpected row:{" "}
                      <button className="text-button" onClick={() => open({ class: item.class, id })} type="button">
                        {id}
                      </button>
                    </p>
                  ))}
                  {missing(item.expected, item.actual).map((id) => (
                    <p key={id}>
                      Missing row: <code>{id}</code>
                    </p>
                  ))}
                </>
              )}
              {edit && written[item.number - 1] !== undefined ? (
                <div className="actions">
                  <button onClick={() => edit(forms.questionForm(project, item.number, written[item.number - 1]))} type="button">
                    Edit
                  </button>
                  {item.passed ? null : (
                    <button
                      onClick={() => edit(forms.useAnswer(item.number, written[item.number - 1], item.actual))}
                      type="button"
                    >
                      Use current answer
                    </button>
                  )}
                  {data.questions.length > 1 ? (
                    <button onClick={() => edit(forms.removeQuestion(item.number))} type="button">
                      Remove
                    </button>
                  ) : null}
                </div>
              ) : null}
              <div className="compare">
                {item.passed ? null : <div>
                  <h4>Expected</h4>
                  <pre>{JSON.stringify(item.expected, null, 2)}</pre>
                </div>}
                <div>
                  <h4>{item.passed ? "Answer" : "Actual"}</h4>
                  <pre>{JSON.stringify(item.actual, null, 2)}</pre>
                </div>
              </div>
            </details>
          </li>
        ))}
      </ul>
    </div>
  );
}

export function ChecksHeading({ retry }: { retry: () => void }) {
  return (
    <>
      <h1>Checks</h1>
      <button onClick={retry} type="button">
        <Icon name="arrows-clockwise" />
        Run again
      </button>
    </>
  );
}

/** One kind of check: whether it passed, and what it found. */
function CheckGroup({ title, failed, children, summary, icon }: { title: string; failed: boolean; summary: string; children?: ReactNode; icon?: ReactNode }) {
  return (
    <section className="check-group">
      <h2>
        {icon ?? <span className={failed ? "result fail" : "result pass"}><Icon name={failed ? "x-circle" : "check-circle"} size={18} /></span>}
        <span className="grow">{title}</span>
        <span className="muted">{summary}</span>
      </h2>
      {children}
    </section>
  );
}

/** Records that probably mean the same thing. They are not errors, so the list only offers a merge. */
function DuplicatesGroup({
  api,
  project,
  version,
  open,
}: {
  api: Api;
  project: Project;
  version: number;
  open: (key: Key) => void;
}) {
  const edit = useEdit();
  const [by, setBy] = useState("");
  const params = useMemo(() => {
    const [class_, attribute] = by.split(".");
    return { class: class_, by: attribute };
  }, [by]);
  const { data, error } = useData<Duplicates | null>(api, "duplicates", version, params);
  if (error) return <p className="banner">{error}</p>;
  if (!data) return null;
  // Unique text is compared already; any other text, such as a name, can be chosen.
  const others = project.classes.flatMap((info) =>
    info.attributes.filter((item) => item.type === "string" && !item.unique).map((item) => `${info.name}.${item.name}`),
  );
  const { total, groups } = data;
  return (
    <CheckGroup failed={false} icon={<span className="result"><Icon name={total ? "copy" : "check-circle"} size={18} /></span>}
      summary={total ? `${total} to look at` : "None found"} title="Duplicates">
      <p className="compare">
        <label htmlFor="compare">Compare</label>
        <select id="compare" onChange={(event) => setBy(event.target.value)} value={by}>
          <option value="">Unique fields</option>
          {others.map((name) => <option key={name}>{name}</option>)}
        </select>
      </p>
      <ul className="cards">
        {groups.map((group) => (
          <li key={`${group.class} ${group.attribute} ${group.value}`}>
            <span className="badge">{group.class}</span>
            {group.attribute} “{group.value}”
            <span className="matches">
              {group.records.map((record) => (
                <button className="text-button" key={record.id} onClick={() => open(record)} title={record.id} type="button">
                  {record.id}
                </button>
              ))}
              {edit ? (
                <button onClick={() => edit(forms.mergeRecords(api, group.class, group.records[0].id, group.records.map((record) => record.id)))} type="button">
                  Merge…
                </button>
              ) : null}
            </span>
          </li>
        ))}
      </ul>
      {total > groups.length ? <p className="muted">{total - groups.length} more not shown</p> : null}
    </CheckGroup>
  );
}

export function ChecksPage({
  api,
  project,
  version,
  open,
  retry,
}: {
  api: Api;
  project: Project;
  version: number;
  open: (key: Key) => void;
  retry: () => void;
}) {
  const { data, error } = useData<Checks>(api, "checks", version);
  if (error) return <Failure message={error} retry={retry} />;
  if (!data) return <p className="page muted">Checking…</p>;
  // Data findings name a record as 'Class:id', which becomes a button that opens it.
  const linked = (message: string) =>
    message.split(/('[A-Za-z][A-Za-z0-9_]*:[^']+')/).map((part, index) => {
      if (index % 2 === 0) return part;
      const text = part.slice(1, -1);
      const colon = text.indexOf(":");
      return (
        <button
          className="text-button"
          key={index}
          onClick={() => open({ class: text.slice(0, colon), id: text.slice(colon + 1) })}
          type="button"
        >
          {text}
        </button>
      );
    });
  return (
    <div className="page report-page">
      <CheckGroup failed={data.design.some((item) => item.severity === "error")} summary={data.summary} title="Ontology">
      <ul className="cards">
        {data.design.map((item, index) => (
          <li key={index}>
            <span className={item.severity === "error" ? "badge fail" : "badge"}>{item.severity}</span>
            <code>{item.code}</code> line {item.line}: {item.message}
            {item.help ? <p className="muted">{item.help}</p> : null}
          </li>
        ))}
      </ul>
      </CheckGroup>
      <CheckGroup failed={Boolean(data.record_error) || data.errors.length > 0} title="Records"
        summary={data.record_error ? "Could not be checked" : `${data.errors.length} errors, ${data.warnings.length} warnings`}>
      {data.record_error ? <p className="banner">{data.record_error}</p> : null}
      <ul className="cards">
        {data.errors.map((message) => (
          <li key={message}>
            <span className="badge fail">error</span>
            {linked(message)}
          </li>
        ))}
        {data.warnings.map((message) => (
          <li key={message}>
            <span className="badge">warning</span>
            {linked(message)}
          </li>
        ))}
      </ul>
      </CheckGroup>
      <DuplicatesGroup api={api} open={open} project={project} version={version} />
    </div>
  );
}
