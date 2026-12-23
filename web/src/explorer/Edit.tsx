/** The one dialog every edit goes through: a form, then what would change, then Apply. */

import { createContext, useContext, useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import type { Change, Editor, Preview, Work } from "./api";

export type Field = {
  name: string;
  label: string;
  kind: "text" | "long" | "number" | "check" | "select" | "list" | "json";
  options?: string[];
  /** Words to suggest in a text field. */
  suggest?: (values: Values) => Promise<string[]>;
  hint?: string;
  required?: boolean;
};

/** A field while it is edited: a tick, or text. */
export type Values = Record<string, string | boolean>;

export type Spec = {
  title: string;
  /** With no fields, the dialog goes straight to the preview. */
  fields?: Field[];
  initial?: Record<string, unknown>;
  /** A suggestion to look at, in place of fields and changes. */
  proposal?: string;
  /** `after` holds each filled field, typed; `changed` names the ones that differ from `initial`. */
  changes: (after: Record<string, unknown>, changed: string[]) => Change[];
};

/** A number sent as it was typed, so that a long decimal is not rounded. */
export class Raw {
  constructor(readonly text: string, label = "Each value") {
    if (!/^-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?$/.test(text)) throw new Error(`${label} must be a number.`);
  }
}

const asText = (kind: Field["kind"], value: unknown): string | boolean => {
  if (kind === "check") return value === true || value === "true";
  if (value === undefined || value === null) return "";
  if (kind === "json") return JSON.stringify(value, null, 2);
  if (kind === "list") return Array.isArray(value) ? value.join("\n") : String(value);
  return String(value);
};

/** `undefined` for an empty field. */
function typed(field: Field, value: string | boolean): unknown {
  if (typeof value === "boolean") return value || undefined;
  const text = field.kind === "long" || field.kind === "json" ? value : value.trim();
  if (text.trim() === "") return undefined;
  if (field.kind === "number") {
    return new Raw(text, field.label);
  }
  if (field.kind === "list") return text.split("\n").map((line) => line.trim()).filter(Boolean);
  if (field.kind === "json") {
    try {
      return JSON.parse(text) as unknown;
    } catch {
      throw new Error(`${field.label} is not valid JSON.`);
    }
  }
  return text;
}

const EditContext = createContext<((spec: Spec) => void) | null>(null);

/** Opens an edit, or `null` where nothing can be changed. */
export const useEdit = () => useContext(EditContext);

export function EditProvider({
  editor,
  applied,
  children,
}: {
  editor: Editor | undefined;
  applied: () => void;
  children: ReactNode;
}) {
  const [spec, setSpec] = useState<Spec | null>(null);
  return (
    <EditContext.Provider value={editor ? setSpec : null}>
      {children}
      {editor && spec ? <EditDialog applied={applied} close={() => setSpec(null)} editor={editor} spec={spec} /> : null}
    </EditContext.Provider>
  );
}

function EditDialog({
  spec,
  editor,
  applied,
  close,
}: {
  spec: Spec;
  editor: Editor;
  applied: () => void;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const fields = spec.fields ?? [];
  const [values, setValues] = useState<Values>(() =>
    Object.fromEntries(fields.map((field) => [field.name, asText(field.kind, spec.initial?.[field.name])])),
  );
  const [review, setReview] = useState<{ work: Work; preview: Preview } | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const show = (work: Work) => {
    setBusy(true);
    setError("");
    editor
      .preview(work)
      .then((preview) => setReview({ work, preview }))
      .catch((reason: Error) => setError(reason.message))
      .finally(() => setBusy(false));
  };

  const submit = (event?: FormEvent) => {
    event?.preventDefault();
    try {
      const after: Record<string, unknown> = {};
      const changed: string[] = [];
      for (const field of fields) {
        after[field.name] = typed(field, values[field.name]);
        if (values[field.name] !== asText(field.kind, spec.initial?.[field.name])) changed.push(field.name);
      }
      const changes = spec.changes(after, changed);
      if (changes.length === 0) setError("Nothing was changed.");
      else show({ changes });
    } catch (reason) {
      setError((reason as Error).message);
    }
  };

  useEffect(() => {
    dialog.current?.showModal();
    if (spec.proposal) show({ proposal: spec.proposal });
    else if (fields.length === 0) submit();
    // The dialog is made again for each edit.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const apply = () => {
    if (!review) return;
    setBusy(true);
    setError("");
    editor
      .apply(review.work, review.preview.base)
      .then(() => {
        applied();
        close();
      })
      .catch((reason: Error) => {
        setError(reason.message);
        setBusy(false);
      });
  };

  return (
    <dialog aria-label={spec.title} className="edit" onClose={close} ref={dialog}>
      <h2>{spec.title}</h2>
      {error ? (
        <p className="banner" role="alert">
          {error}
        </p>
      ) : null}
      {review ? (
        <Review preview={review.preview} />
      ) : fields.length === 0 ? (
        error ? null : <p role="status">Checking…</p>
      ) : (
        <form id="edit-form" onSubmit={submit}>
          {fields.map((field) => (
            <FieldInput
              field={field}
              key={field.name}
              set={(value) => setValues((old) => ({ ...old, [field.name]: value }))}
              values={values}
            />
          ))}
        </form>
      )}
      <div className="actions">
        {review ? (
          <>
            <button className="primary" disabled={busy} onClick={apply} type="button">
              Apply
            </button>
            {fields.length ? (
              <button onClick={() => setReview(null)} type="button">
                Back
              </button>
            ) : null}
          </>
        ) : fields.length ? (
          <button className="primary" disabled={busy} form="edit-form" type="submit">
            Review changes
          </button>
        ) : null}
        <button onClick={close} type="button">
          Cancel
        </button>
      </div>
    </dialog>
  );
}

function FieldInput({ field, values, set }: { field: Field; values: Values; set: (value: string | boolean) => void }) {
  const id = `edit-${field.name}`;
  const value = values[field.name];
  const [words, setWords] = useState<string[]>([]);
  // The suggestions depend on the other fields, such as the relation that a link is for.
  const others = JSON.stringify({ ...values, [field.name]: "" });
  useEffect(() => {
    let live = true;
    field.suggest?.(values).then((found) => live && setWords(found));
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [others]);

  if (field.kind === "check") {
    return (
      <label className="check">
        <input checked={value === true} onChange={(event) => set(event.target.checked)} type="checkbox" />
        {field.label}
      </label>
    );
  }
  const common = { id, value: value as string, required: field.required, "aria-describedby": field.hint ? `${id}-hint` : undefined };
  return (
    <div className="form-field">
      <label htmlFor={id}>{field.label}</label>
      {field.kind === "select" ? (
        <select {...common} onChange={(event) => set(event.target.value)}>
          <option value="">{field.required ? "Choose…" : "None"}</option>
          {field.options?.map((option) => (
            <option key={option}>{option}</option>
          ))}
        </select>
      ) : field.kind === "long" || field.kind === "list" || field.kind === "json" ? (
        <textarea
          {...common}
          onChange={(event) => set(event.target.value)}
          rows={field.kind === "json" ? 10 : 3}
          spellCheck={field.kind === "long"}
        />
      ) : (
        <>
          <input
            {...common}
            autoComplete="off"
            inputMode={field.kind === "number" ? "decimal" : undefined}
            list={field.suggest ? `${id}-words` : undefined}
            onChange={(event) => set(event.target.value)}
          />
          {field.suggest ? (
            <datalist id={`${id}-words`}>
              {words.map((word) => (
                <option key={word} value={word} />
              ))}
            </datalist>
          ) : null}
        </>
      )}
      {field.hint || field.kind === "list" ? (
        <p className="muted" id={`${id}-hint`}>
          {field.hint ?? "One per line."}
        </p>
      ) : null}
    </div>
  );
}

function Lines({ title, items, tone }: { title: string; items: string[]; tone?: "fail" }) {
  return items.length ? (
    <section>
      <h3 className={tone}>{title}</h3>
      <ul>
        {items.map((item) => (
          <li key={item}>{item}</li>
        ))}
      </ul>
    </section>
  ) : null;
}

export function Review({ preview }: { preview: Preview }) {
  return (
    <div className="review">
      <Lines items={preview.problems} title="Records that would fail the checks" tone="fail" />
      <Lines items={preview.failing} title="Questions that would fail" tone="fail" />
      <Lines items={preview.breaking} title="Breaks users of the design" />
      <Lines items={preview.notes} title="Note" />
      {preview.files.map((file) => (
        <section key={file.file}>
          <h3>{file.file}</h3>
          <pre className="diff">
            {file.diff.split("\n").map((line, index) => (
              <span className={line.startsWith("+") ? "added" : line.startsWith("-") ? "removed" : undefined} key={index}>
                {line}
                {"\n"}
              </span>
            ))}
          </pre>
        </section>
      ))}
    </div>
  );
}
