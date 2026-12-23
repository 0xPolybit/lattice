import { useEffect, useRef, useState } from "react";
import type { Api, Project, RecordRow } from "./api";

export type Reference =
  | { kind: "class" | "enum"; name: string }
  | { kind: "record"; class: string; id: string };

export const referenceLabel = (reference: Reference) => reference.kind === "record"
  ? `${reference.class} / ${reference.id}`
  : reference.name;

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
  const [records, setRecords] = useState<RecordRow[]>([]);
  const [error, setError] = useState("");
  const term = query.trim().toLowerCase();

  useEffect(() => {
    dialog.current?.showModal();
    let live = true;
    api<Project>("project")
      .then((data) => { if (live) setProject(data); })
      .catch((reason: Error) => { if (live) setError(reason.message); });
    return () => { live = false; };
  }, [api]);

  useEffect(() => {
    if (!term) return;
    let live = true;
    const timer = window.setTimeout(() => {
      api<{ rows: RecordRow[] }>("records", { q: term, limit: 8 })
        .then(({ rows }) => { if (live) setRecords(rows); })
        .catch((reason: Error) => { if (live) setError(reason.message); });
    }, 150);
    return () => { live = false; clearTimeout(timer); };
  }, [api, term]);

  const names = (items: { name: string }[] = []) => items.filter((item) => item.name.toLowerCase().includes(term))
    .sort((a, b) => Number(b.name.toLowerCase() === term) - Number(a.name.toLowerCase() === term)).slice(0, 8);
  const references: Reference[] = [
    ...names(project?.classes).map(({ name }) => ({ kind: "class" as const, name })),
    ...names(project?.enums).map(({ name }) => ({ kind: "enum" as const, name })),
    ...records.map(({ class: owner, id }) => ({ kind: "record" as const, class: owner, id })),
  ];

  return (
    <dialog className="edit chat-context" ref={dialog} onClose={close} aria-label="Add project context">
      <h2>Add project context</h2>
      <input autoFocus aria-label="Search classes, enums and records" value={query} onChange={(event) => {
        setRecords([]);
        setError("");
        setQuery(event.target.value);
      }} onKeyDown={(event) => {
        if (event.key === "ArrowDown") {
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
        {references.map((reference) => (
          <li key={JSON.stringify(reference)}>
            <button type="button" onClick={() => add(reference)}>
              {referenceLabel(reference)} <small>{reference.kind}</small>
            </button>
          </li>
        ))}
      </ul>
      <button type="button" onClick={close}>Cancel</button>
    </dialog>
  );
}
