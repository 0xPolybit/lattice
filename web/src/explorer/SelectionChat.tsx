import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import type { Api, Editor } from "./api";
import Icon from "./icons";
import ChatPage, { type ChatDefaults } from "./Chat";
import Suggestions from "./Suggestions";
import { referenceLabel, type Reference } from "./ChatContext";

type Selection = {
  enabled: boolean;
  contains: (reference: Reference) => boolean;
  toggle: (reference: Reference) => void;
  add: (references: Reference[]) => void;
  open: (references: Reference[], prompt?: string) => void;
};

const Context = createContext<Selection | null>(null);
export const useSelection = () => useContext(Context);

export function SelectForChat({ reference, ask = false }: { reference: Reference; ask?: boolean | "icon" }) {
  const selection = useSelection();
  if (!selection) return null;
  const label = referenceLabel(reference);
  if (selection.enabled) {
    return <input type="checkbox" aria-label={`Select ${label}`} className="select-item"
      checked={selection.contains(reference)} onChange={() => selection.toggle(reference)} />;
  }
  if (!ask) return null;
  return <button type="button" className={ask === "icon" ? "icon-button" : undefined} aria-label={`Ask about ${label}`}
    title={ask === "icon" ? "Ask" : undefined} onClick={() => selection.open([reference])}>
    <Icon name="chat-circle" />{ask === "icon" ? null : "Ask"}
  </button>;
}

export function SelectionProvider({ api, editor, defaults, enabledProviders, applied, version, heading, children }: {
  api: Api;
  editor?: Editor;
  defaults: ChatDefaults;
  enabledProviders: string[];
  heading: ReactNode;
  applied: () => void;
  version: number;
  children: ReactNode;
}) {
  const [enabled, setEnabled] = useState(false);
  const [selected, setSelected] = useState<Reference[]>([]);
  const [pending, setPending] = useState(false);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState("");
  const [popup, setPopup] = useState<{ id: string; scope: Reference[]; prompt: string; initial: ChatDefaults }>();
  const dialog = useRef<HTMLDialogElement>(null);
  const invoker = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (popup) dialog.current?.showModal();
  }, [popup]);

  const open = async (scope: Reference[], prompt = "") => {
    if (!editor || pending || popup) return;
    setError("");
    setPending(true);
    invoker.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    try {
      const response = await editor.chat("open", { references: scope }) as { session: string };
      setPopup({ id: response.session, scope, prompt, initial: defaults });
    } catch (reason) {
      setError((reason as Error).message);
    } finally {
      setPending(false);
    }
  };

  const close = async () => {
    if (!editor || !popup || pending) return;
    if (running && !window.confirm("Stop the agent and close this conversation?")) return;
    setPending(true);
    setError("");
    try {
      await editor.chat("close", {}, popup.id);
      setPopup(undefined);
      setRunning(false);
      requestAnimationFrame(() => invoker.current?.focus());
    } catch (reason) {
      setError((reason as Error).message);
    } finally {
      setPending(false);
    }
  };

  const same = (a: Reference, b: Reference) => JSON.stringify(a) === JSON.stringify(b);
  const historical = selected.some((item) => "as_of" in item && item.as_of);
  const value = editor ? {
    enabled,
    contains: (reference: Reference) => selected.some((item) => same(item, reference)),
    toggle: (reference: Reference) => setSelected((old) => old.some((item) => same(item, reference))
      ? old.filter((item) => !same(item, reference))
      : old.length < 12 ? [...old, reference] : old),
    add: (references: Reference[]) => setSelected((old) => [
      ...old, ...references.filter((reference) => !old.some((item) => same(item, reference))),
    ].slice(0, 12)),
    open,
  } : null;

  return (
    <Context.Provider value={value}>
      {heading || editor ? <header className="workspace-head">
        {heading}
        {editor ? <div className="selection-tools" aria-label="Ask about project items">
          <button type="button" aria-pressed={enabled} onClick={() => { setEnabled(!enabled); setSelected([]); }}>
            {enabled ? "Exit selection" : "Select items"}
          </button>
          {enabled ? <>
            <span role="status">{selected.length} selected{selected.length === 12 ? " (limit reached)" : ""}</span>
            <button type="button" disabled={!selected.length} onClick={() => setSelected([])}>Clear</button>
            <button type="button" disabled={pending || selected.length < 2}
              onClick={() => void open(selected, "Compare these items and explain the important differences.")}>Compare</button>
            <button type="button" disabled={pending || !selected.length || Boolean(historical)}
              onClick={() => void open(selected, "Suggest a change for me to review: ")}>Suggest change</button>
            <button className="primary" type="button" disabled={pending || !selected.length} onClick={() => void open(selected)}>Ask</button>
          </> : null}
        </div> : null}
      </header> : null}
      {error && !popup ? <p role="alert">{error}</p> : null}
      {children}
      {popup && editor ? (
        <dialog ref={dialog} className="selection-chat" aria-label="Ask about selection" onCancel={(event) => {
          event.preventDefault();
          void close();
        }}>
          {error ? <p role="alert">{error}</p> : null}
          <Suggestions api={api} editor={editor} applied={applied} version={version} />
          <ChatPage key={popup.id} api={api} editor={editor} active session={popup.id} scope={popup.scope}
            onClose={() => void close()} initial={popup.initial} enabled={enabledProviders} prompt={popup.prompt} onRunning={setRunning} />
        </dialog>
      ) : null}
    </Context.Provider>
  );
}
