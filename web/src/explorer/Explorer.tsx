import { useSelection } from "./SelectionChat";
import { useCallback, useEffect, useMemo, useState } from "react";
import { keyOf, type Api, type Detail, type Edge, type GraphData, type Key, type Node, type Project, type RecordRow } from "./api";
import { Failure, RecordDetails, shortId, show } from "./Details";
import { Raw, useEdit } from "./Edit";
import * as forms from "./forms";
import Graph from "./Graph";
import Icon from "./icons";

const PAGE = 50;
const NUMBER = /^(integer|float|number|decimal)$/;
/** The width at which the explorer's three columns fit, as in explorer.css. */
const WIDE = "(min-width: 1001px)";

function useWide() {
  const [wide, setWide] = useState(() => window.matchMedia(WIDE).matches);
  useEffect(() => {
    const query = window.matchMedia(WIDE);
    const update = () => setWide(query.matches);
    query.addEventListener("change", update);
    return () => query.removeEventListener("change", update);
  }, []);
  return wide;
}

/** Joins two parts of the graph, keeping one copy of each node and link. */
function merge(old: GraphData, more: GraphData): GraphData {
  const nodes = [...old.nodes];
  const position = new Map(nodes.map((node, index) => [keyOf(node), index]));
  const moved = more.nodes.map((node) => {
    const known = position.get(keyOf(node));
    if (known !== undefined) return known;
    position.set(keyOf(node), nodes.length);
    return nodes.push(node) - 1;
  });
  const added = more.edges.map((edge) => ({ ...edge, from: moved[edge.from], to: moved[edge.to] }));
  const edges = new Map<string, Edge>();
  for (const edge of [...old.edges, ...added]) edges.set(`${edge.from} ${edge.relation} ${edge.to}`, edge);
  return { nodes, edges: [...edges.values()], total: old.total };
}

function without(data: GraphData, gone: Set<string>): GraphData {
  const nodes: Node[] = [];
  const position = new Map<number, number>();
  data.nodes.forEach((node, index) => {
    if (!gone.has(keyOf(node))) position.set(index, nodes.push(node) - 1);
  });
  const edges = data.edges.flatMap((edge) => {
    const from = position.get(edge.from);
    const to = position.get(edge.to);
    return from === undefined || to === undefined ? [] : [{ ...edge, from, to }];
  });
  return { nodes, edges, total: data.total };
}

export default function Explorer({
  api,
  project,
  colorOf,
  version,
  target,
  retry,
}: {
  api: Api;
  project: Project;
  colorOf: (name: string) => string;
  /** Changes when the user asks for fresh data. */
  version: number;
  /** A record that another page asked to open. */
  target: Key | null;
  retry: () => void;
}) {
  const [view, setView] = useState<"graph" | "records">("graph");
  const [search, setSearch] = useState("");
  const [date, setDate] = useState("");
  const [filter, setFilter] = useState("");
  const [hidden, setHidden] = useState<string[]>([]);
  const [gone, setGone] = useState(new Set<string>());
  const [graph, setGraph] = useState<GraphData>({ nodes: [], edges: [], total: 0 });
  const [table, setTable] = useState<{ total: number; rows: RecordRow[] }>({ total: 0, rows: [] });
  const [tableClass, setTableClass] = useState("");
  const [offset, setOffset] = useState(0);
  const [rangeStart, setRangeStart] = useState<string | null>(null);
  const [selected, setSelected] = useState<Key | null>(target);
  const [detail, setDetail] = useState<Detail | null>(null);
  const [error, setError] = useState("");
  const [loaded, setLoaded] = useState(false);
  const [detailError, setDetailError] = useState("");
  const edit = useEdit();
  const selection = useSelection();
  const reference = (key: Key) => ({ kind: "record" as const, class: key.class, id: key.id, as_of: asOf });
  const wide = useWide();
  const none = project.records === 0 ? (
    <>
      This project has no records yet.{" "}
      {edit && !date && project.classes.some((item) => !item.abstract) ? (
        <>Choose a class from <strong>New record</strong> to add one.</>
      ) : (
        <>Add one with <code>lattice add record</code>.</>
      )}
    </>
  ) : (
    "No records match."
  );

  const asOf = date ? `${date}T23:59:59Z` : undefined;
  const fail = useCallback((reason: Error) => setError(reason.message), []);

  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      api<GraphData>("graph", { q: search, hide: hidden, as_of: asOf })
        .then(async (data) => {
          // A record opened from another page is added to the sample, with its links.
          if (target) {
            data = merge(data, await api<GraphData>("neighbors", { class: target.class, id: target.id, as_of: asOf }));
          }
          if (!live) return;
          setGraph(data);
          setGone(new Set());
          setLoaded(true);
          setError("");
        })
        .catch((reason: Error) => live && setError(reason.message));
    }, 200);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [api, search, hidden, asOf, version, target]);

  useEffect(() => {
    if (view !== "records") return;
    let live = true;
    api<{ total: number; rows: RecordRow[] }>("records", {
      class: tableClass,
      hide: hidden,
      q: search,
      offset,
      limit: PAGE,
      as_of: asOf,
    })
      .then((data) => {
        if (!live) return;
        setTable(data);
        setError("");
      })
      .catch((reason: Error) => live && setError(reason.message));
    return () => {
      live = false;
    };
  }, [api, view, tableClass, hidden, search, offset, asOf, version]);

  useEffect(() => setOffset(0), [tableClass, hidden, search, asOf]);

  useEffect(() => {
    let live = true;
    setDetailError("");
    setDetail(null);
    if (!selected) return;
    api<Detail>("record", { class: selected.class, id: selected.id, as_of: asOf })
      .then((data) => live && setDetail(data))
      // The record may not exist at the chosen date.
      .catch((reason: Error) => {
        if (!live) return;
        setDetailError(reason.message);
      });
    return () => {
      live = false;
    };
  }, [api, selected, asOf, version]);

  const expand = (node: Key) => {
    api<GraphData>("neighbors", { class: node.class, id: node.id, as_of: asOf })
      .then((more) => {
        setGone((old) => new Set([...old].filter((key) => !more.nodes.some((item) => keyOf(item) === key))));
        setGraph((old) => merge(old, more));
        setView("graph");
      })
      .catch(fail);
  };

  const visible = useMemo(() => without(graph, gone), [graph, gone]);
  const matching = (name: string) => name.toLowerCase().includes(filter.toLowerCase());
  const columns = project.classes.find((item) => item.name === tableClass)?.attributes ?? [];
  const info = project.classes.find((item) => item.name === detail?.record.class);
  const fraction = (shown: number, total: number) => (shown === total ? total : `${shown} / ${total}`);

  return (
    <div className={selected ? "explorer inspecting" : "explorer"}>
      <aside aria-label="Classes and relations" className="pane classes">
        {/* Beside the graph it is always open; on a narrow screen it starts closed, under the graph. */}
        <details className="graph-filters" open={wide}>
          <summary>Classes and relations</summary>
        {project.classes.length + Object.keys(project.relations).length > 8 ? (
          <label className="search">
            <Icon name="magnifying-glass" />
            <input
              aria-label="Filter classes and relations"
              onChange={(event) => setFilter(event.target.value)}
              placeholder="Filter"
              type="search"
              value={filter}
            />
          </label>
        ) : null}
        <h3>Classes {hidden.length > 0 && <button className="text-button" type="button" onClick={() => setHidden([])}>Show all</button>}</h3>
        <ul>
          {project.classes
            .filter((item) => matching(item.name))
            .map((item) => (
              <li key={item.name}>
                <label className="class-row" title={hidden.includes(item.name) ? `Show ${item.name}` : `Hide ${item.name}`}>
                  <input
                    className="swatch"
                    style={{ color: colorOf(item.name) }}
                    checked={!hidden.includes(item.name)}
                    onChange={() =>
                      setHidden((old) =>
                        old.includes(item.name) ? old.filter((name) => name !== item.name) : [...old, item.name],
                      )
                    }
                    type="checkbox"
                  />
                  <span className="grow">{item.name}</span>
                  <span className="count">
                    {fraction(visible.nodes.filter((node) => node.class === item.name).length, item.count)}
                  </span>
                </label>
              </li>
            ))}
        </ul>
        <h3>Relations</h3>
        <ul>
          {Object.entries(project.relations)
            .filter(([name]) => matching(name))
            .map(([name, total]) => (
              <li className="class-row" key={name}>
                <Icon name="arrow-right" size={12} />
                <span className="grow">{name}</span>
                <span className="count">
                  {fraction(visible.edges.filter((edge) => edge.relation === name).length, total)}
                </span>
              </li>
            ))}
        </ul>
        </details>
      </aside>

      <section aria-label="Records" className="main">
        <div className="toolbar">
          <div aria-label="View" className="switch" role="group">
            {(["graph", "records"] as const).map((name) => (
              <button aria-pressed={view === name} key={name} onClick={() => setView(name)} type="button">
                <Icon name={name === "graph" ? "graph" : "table"} />{name === "graph" ? "Graph" : "Records"}
              </button>
            ))}
          </div>
          <label className="search">
            <Icon name="magnifying-glass" />
            <input
              aria-label="Search records"
              enterKeyHint="search"
              onChange={(event) => setSearch(event.target.value)}
              placeholder="Search records"
              type="search"
              value={search}
            />
          </label>
          {view === "records" ? (
            <select aria-label="Class" onChange={(event) => setTableClass(event.target.value)} value={tableClass}>
              <option value="">All classes</option>
              {project.classes.map((item) => (
                <option key={item.name}>{item.name}</option>
              ))}
            </select>
          ) : null}
          <div className="toolbar-end">
            <label className="field" title="Show the records as they were at the end of a day">
              As of
              <input onChange={(event) => setDate(event.target.value)} type="date" value={date} />
            </label>
            {edit && !asOf ? (
              <label className="field">
                <span className="sr-only">New record of</span>
                <select
                  className="new-record"
                  onChange={(event) => {
                    const info = project.classes.find((item) => item.name === event.target.value);
                    if (info) edit(forms.recordForm(project, info, (text) => new Raw(text)));
                  }}
                  value=""
                >
                  <option value="">New record</option>
                  {project.classes
                    .filter((item) => !item.abstract)
                    .map((item) => (
                      <option key={item.name}>{item.name}</option>
                    ))}
                </select>
              </label>
            ) : null}
          </div>
          <span aria-live="polite" className="sr-only">
            {view === "graph"
              ? `${visible.nodes.length} of ${graph.total} records, ${visible.edges.length} of ${project.links} links`
              : `${table.total} records`}
          </span>
        </div>
        {error || project.record_error ? <Failure message={error || project.record_error!} retry={retry} /> : null}
        {view === "graph" ? (
          <>
            {visible.nodes.length < graph.total ? (
              <p className="note" title="Search, or select a record and show its links, to see more.">
                Showing {visible.nodes.length} of {graph.total} records
              </p>
            ) : null}
            {!loaded && !error ? (
              <p className="empty" role="status">
                Loading records…
              </p>
            ) : null}
            {loaded && visible.nodes.length === 0 ? <p className="empty">{none}</p> : null}
            <Graph
              colorOf={colorOf}
              edges={visible.edges}
              nodes={visible.nodes}
              onExpand={selection?.enabled ? undefined : expand}
              onSelect={(node) => selection?.enabled ? selection.toggle(reference(node)) : setSelected(node)}
              isSelected={selection?.enabled ? (node) => selection.contains(reference(node)) : undefined}
              selected={selected ? keyOf(selected) : null}
            />
          </>
        ) : (
          <>
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th scope="col">{tableClass ? "ID" : "Name"}</th>
                  {tableClass ? (
                    columns.map((column) => (
                      <th className={NUMBER.test(column.type) ? "number" : undefined} key={column.name} scope="col">
                        {column.name}
                      </th>
                    ))
                  ) : (
                    <>
                      <th scope="col">Class</th>
                      <th scope="col">ID</th>
                    </>
                  )}
                </tr>
              </thead>
              <tbody>
                {table.rows.map((row, index) => (
                  <tr
                    aria-selected={selected !== null && keyOf(selected) === keyOf(row)}
                    key={keyOf(row)}
                    onClick={selection?.enabled ? undefined : () => setSelected(row)}
                  >
                    <th scope="row">
                      {selection?.enabled ? <input type="checkbox" className="select-item" aria-label={`Select ${row.class} / ${row.id}`}
                        checked={selection.contains(reference(row))}
                        onChange={(event) => {
                          const shift = (event.nativeEvent as MouseEvent).shiftKey;
                          const start = table.rows.findIndex((item) => keyOf(item) === rangeStart);
                          if (shift && start >= 0) {
                            selection.add(table.rows.slice(Math.min(start, index), Math.max(start, index) + 1).map(reference));
                          } else {
                            selection.toggle(reference(row));
                          }
                          setRangeStart(keyOf(row));
                        }} /> : null}
                      <button className="cell-button" onClick={() => setSelected(row)} title={row.id} type="button">
                        <span className="swatch" style={{ background: colorOf(row.class) }} />
                        {tableClass ? shortId(row.id) : row.label}
                      </button>
                    </th>
                    {tableClass ? (
                      columns.map((column) => (
                        <td className={NUMBER.test(column.type) ? "number" : undefined} key={column.name}>{column.name in row.attrs ? show(row.attrs[column.name]) : ""}</td>
                      ))
                    ) : (
                      <>
                        <td>{row.class}</td>
                        <td title={row.id}>{shortId(row.id)}</td>
                      </>
                    )}
                  </tr>
                ))}
              </tbody>
            </table>
            {table.total === 0 && !error ? <p className="empty">{none}</p> : null}
          </div>
          <div className="pager">
            <span className="grow">{table.total} {table.total === 1 ? "record" : "records"}</span>
            {table.total > PAGE ? (
              <>
                <span>{offset + 1}–{Math.min(offset + PAGE, table.total)}</span>
                <button aria-label="Previous" className="icon-button" disabled={offset === 0} onClick={() => setOffset(offset - PAGE)} title="Previous" type="button">
                  <Icon name="caret-left" />
                </button>
                <button aria-label="Next" className="icon-button" disabled={offset + PAGE >= table.total} onClick={() => setOffset(offset + PAGE)} title="Next" type="button">
                  <Icon name="caret-right" />
                </button>
              </>
            ) : null}
          </div>
          </>
        )}
      </section>

      {selected ? <aside aria-label="Selected record" className="pane details">
        <button aria-label="Close" className="icon-button close-details" onClick={() => setSelected(null)} title="Close" type="button">
          <Icon name="x" />
        </button>
        {detail ? (
          <RecordDetails
            api={api}
            asOf={asOf}
            project={project}
            colorOf={colorOf}
            detail={detail}
            info={info}
            onExpand={expand}
            onHide={(node) => {
              setGone((old) => new Set(old).add(keyOf(node)));
              setSelected(null);
            }}
            onSelect={setSelected}
          />
        ) : detailError ? (
          <Failure message={detailError} retry={retry} />
        ) : (
          <p className="empty" role="status">Loading…</p>
        )}
      </aside> : null}
    </div>
  );
}
