import { useEffect, useRef, useState } from "react";
import type { Api, Design, Project, RecordRow } from "./api";

export type Reference =
  | { kind: "class" | "enum"; name: string }
  | { kind: "attribute" | "relation" | "metric"; class: string; name: string }
  | { kind: "enum_value"; name: string; value: string }
  | { kind: "document"; id: string; source: string }
  | { kind: "question"; number: number; text: string }
  | { kind: "record"; class: string; id: string; as_of?: string }
  | { kind: "link"; class: string; id: string; relation: string; target_class: string; target_id: string; as_of?: string };

export function referenceLabel(reference: Reference): string {
  switch (reference.kind) {
    case "record": return `${reference.class} / ${reference.id}${reference.as_of ? ` · ${reference.as_of.slice(0, 10)}` : ""}`;
    case "link": return `${reference.id} → ${reference.relation} → ${reference.target_id}${reference.as_of ? ` · ${reference.as_of.slice(0, 10)}` : ""}`;
    case "document": return reference.source;
    case "question": return `Question ${reference.number} · ${reference.text}`;
    case "attribute":
    case "relation":
    case "metric": return `${reference.class}.${reference.name}`;
    case "enum_value": return `${reference.name}.${reference.value}`;
    default: return reference.name;
  }
}

export const actions = [
  ["Explain", "Explain the selected items."],
  ["Compare", "Compare the selected items and describe the important differences."],
  ["Check", "Check the selected items against the ontology."],
  ["Summarize", "Summarize the selected items."],
  ["Suggest a change", "Suggest a change for me to review: "],
];

export function ContextPicker({ api, initialQuery, add, close }: {
  api: Api;
  initialQuery: string;
  add: (reference: Reference) => void;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState(initialQuery);
  const [project, setProject] = useState<Project>();
  const [questions, setQuestions] = useState<Reference[]>([]);
  const [documents, setDocuments] = useState<{ id: string; source: string }[]>([]);
  const [records, setRecords] = useState<RecordRow[]>([]);
  const [error, setError] = useState("");
  const [prefix, search] = /^(class|attribute|relation|metric|enum|record|question|document):\s*(.*)$/i.exec(query.trim())?.slice(1) ??
    ["", query.trim()];
  const filter = prefix.toLowerCase();
  const term = search.toLowerCase();

  useEffect(() => {
    dialog.current?.showModal();
    let live = true;
    api<Project>("project")
      .then((data) => { if (live) setProject(data); })
      .catch((reason: Error) => { if (live) setError(reason.message); });
    api<Design>("design").then((data) => {
      if (!live) return;
      setQuestions((data.questions?.questions ?? []).flatMap((item, index) => {
        const text = (item as { question?: unknown })?.question;
        return typeof text === "string" ? [{ kind: "question", number: index + 1, text }] : [];
      }));
    }).catch(() => { /* Schema and record search still work without an authored question list. */ });
    return () => { live = false; };
  }, [api]);

  useEffect(() => {
    if (!term || (filter && filter !== "record")) return;
    let live = true;
    const timer = window.setTimeout(() => {
      api<{ rows: RecordRow[] }>("records", { q: term, limit: 8 })
        .then(({ rows }) => { if (live) setRecords(rows); })
        .catch((reason: Error) => { if (live) setError(reason.message); });
    }, 150);
    return () => { live = false; clearTimeout(timer); };
  }, [api, filter, term]);

  useEffect(() => {
    if (filter !== "document") return;
    let live = true;
    const timer = window.setTimeout(() => {
      api<{ documents: { id: string; source: string }[] }>("documents", { q: term })
        .then(({ documents }) => { if (live) setDocuments(documents); })
        .catch((reason: Error) => { if (live) setError(reason.message); });
    }, 150);
    return () => { live = false; clearTimeout(timer); };
  }, [api, filter, term]);

  const schema: Reference[] = [
    ...(project?.classes ?? []).flatMap((item): Reference[] => [
      { kind: "class", name: item.name },
      ...item.attributes.map(({ name }): Reference => ({ kind: "attribute", class: item.name, name })),
      ...item.relations.map(({ name }): Reference => ({ kind: "relation", class: item.name, name })),
      ...item.metrics.map(({ name }): Reference => ({ kind: "metric", class: item.name, name })),
    ]),
    ...(project?.enums ?? []).flatMap((item): Reference[] => [
      { kind: "enum", name: item.name },
      ...item.values.map((value): Reference => ({ kind: "enum_value", name: item.name, value })),
    ]),
    ...questions,
  ];
  const matches = schema.filter((item) => (!filter || item.kind === filter ||
    (filter === "enum" && item.kind === "enum_value")) && referenceLabel(item).toLowerCase().includes(term));
  const references: Reference[] = [
    ...matches.sort((a, b) => Number(referenceLabel(b).toLowerCase() === term) -
      Number(referenceLabel(a).toLowerCase() === term)).slice(0, 16),
    ...documents.map(({ id, source }) => ({ kind: "document" as const, id, source })),
    ...records.map(({ class: owner, id }) => ({ kind: "record" as const, class: owner, id })),
  ];

  const groups = new Map<Reference["kind"], Reference[]>();
  for (const item of references) {
    const group = groups.get(item.kind);
    if (group) group.push(item);
    else groups.set(item.kind, [item]);
  }
  const labels: Record<Reference["kind"], string> = {
    class: "Classes", attribute: "Attributes", relation: "Relations", metric: "Metrics", enum: "Enums",
    enum_value: "Enum values", document: "Ingested documents", question: "Questions", record: "Records", link: "Links",
  };
  return (
    <dialog className="edit chat-context" ref={dialog} onClose={close} aria-label="Add project context">
      <h2>Add project context</h2>
      <input autoFocus aria-label="Search project items" placeholder="Try record:ord or document:" value={query} onChange={(event) => {
        setRecords([]);
        setDocuments([]);
        setError("");
        setQuery(event.target.value);
      }} onKeyDown={(event) => {
        if (!event.nativeEvent.isComposing && (event.key === "ArrowDown" || event.key === "Enter")) {
          event.preventDefault();
          dialog.current?.querySelector<HTMLButtonElement>(".chat-results button")?.focus();
        }
      }} />
      {error ? <p role="alert">{error}</p> : null}
      <ul className="chat-results" onKeyDown={(event) => {
        if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
        const buttons = Array.from(event.currentTarget.querySelectorAll("button"));
        const index = buttons.indexOf(event.target as HTMLButtonElement);
        const next = index + (event.key === "ArrowDown" ? 1 : -1);
        event.preventDefault();
        if (next < 0) dialog.current?.querySelector("input")?.focus();
        else buttons[next]?.focus();
      }}>
        {Array.from(groups, ([kind, items]) => (
          <li key={kind}>
            <p>{labels[kind]}</p>
            <ul aria-label={labels[kind]}>
              {items.map((reference) => (
                <li key={JSON.stringify(reference)}>
                  <button type="button" onClick={() => add(reference)}>{referenceLabel(reference)}</button>
                </li>
              ))}
            </ul>
          </li>
        ))}
      </ul>
      <button type="button" onClick={close}>Cancel</button>
    </dialog>
  );
}
