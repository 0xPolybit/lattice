/** A conversation with an agent that is installed on this computer. */

import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { actions, ContextPicker, referenceLabel, type Reference } from "./ChatContext";
import ChatReply from "./ChatReply";
import type { Agent, Api, Chat, Editor } from "./api";

export type ChatDefaults = { agent: string; model: string; effort: string };

export default function ChatPage({ api, editor, active, session, scope = [], initial, prompt = "", onSettings, onRunning }: {
  api: Api;
  editor: Editor;
  active: boolean;
  session?: string;
  scope?: Reference[];
  initial?: ChatDefaults;
  prompt?: string;
  onSettings?: (settings: ChatDefaults) => void;
  onRunning?: (running: boolean) => void;
}) {
  const [agents, setAgents] = useState<Agent[] | null>(null);
  const [choice, setChoice] = useState(initial?.agent ?? "");
  const [chat, setChat] = useState<Chat>({ conversation: 0, agent: null, running: false, entries: [] });
  const [references, setReferences] = useState<Reference[]>([]);
  const [picker, setPicker] = useState<string | null>(null);
  const actionMenu = useRef<HTMLDetailsElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const [model, setModel] = useState(initial?.model ?? "");
  const [effort, setEffort] = useState(initial?.effort ?? "");
  const [attachments, setAttachments] = useState<{ name: string; text: string; size: number }[]>([]);
  const [reading, setReading] = useState(false);
  const files = useRef<HTMLInputElement>(null);
  const log = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const [showLatest, setShowLatest] = useState(false);
  const [message, setMessage] = useState(prompt);
  const [agreed, setAgreed] = useState(false);
  const [error, setError] = useState("");
  const [sending, setSending] = useState(false);
  const [sent, setSent] = useState(0);

  // The server keeps the conversation, so it is still there after a reload or another page.
  useEffect(() => {
    if (!active) return;
    api<{ agents: Agent[] }>("agents")
      .then((value) => setAgents(value.agents))
      .catch((reason: Error) => setError(reason.message));
  }, [api, active]);

  useEffect(() => {
    if (!active) return;
    let live = true;
    let timer = 0;
    const poll = () =>
      api<Chat>("chat", { session })
        .then((value) => {
          if (!live) return;
          setChat(value);
          if (value.running) timer = window.setTimeout(poll, 500);
        })
        .catch((reason: Error) => live && setError(reason.message));
    poll();
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [api, sent, active, session]);

  useEffect(() => {
    // Newer browsers return a promise here, which React would take for a cleanup function.
    if (follow.current && log.current) log.current.scrollTop = log.current.scrollHeight;
  }, [chat.entries.length]);

  const agent = agents?.find((item) => item.id === (chat.entries.length ? chat.agent : choice || chat.agent)) ?? agents?.[0];
  const agentId = agent?.id ?? "";
  const currentModel = chat.entries.length ? chat.settings?.model ?? "" : model;
  const currentEffort = chat.entries.length ? chat.settings?.effort ?? "" : effort;
  useEffect(() => {
    onSettings?.({ agent: agentId, model: currentModel, effort: currentEffort });
  }, [agentId, currentModel, currentEffort, onSettings]);
  useEffect(() => {
    onRunning?.(sending || chat.running);
  }, [sending, chat.running, onRunning]);
  const mustAgree = agent !== undefined && !agent.consented;

  const settingsLocked = sending || chat.running || chat.entries.length > 0;
  const addFiles = async (picked: File[]) => {
    if (!picked.length || reading || sending) return;
    setError("");
    if (picked.length + attachments.length > 5 ||
        [...picked, ...attachments].reduce((sum, file) => sum + file.size, 0) > 256 * 1024) {
      setError("Attach up to five text files totaling at most 256 KiB.");
      return;
    }
    setReading(true);
    try {
      const added = await Promise.all(picked.map(async (file) => {
        if (!/\.(txt|md|markdown|ya?ml|jsonl?|csv)$/i.test(file.name)) {
          throw new Error("Choose a text, Markdown, YAML, JSON, JSONL or CSV file.");
        }
        const text = new TextDecoder("utf-8", { fatal: true }).decode(await file.arrayBuffer());
        if (text.includes("\0")) throw new Error("Choose a UTF-8 text file.");
        return { name: file.name, size: file.size, text };
      }));
      setAttachments((old) => [...old, ...added]);
    } catch (reason) {
      setError((reason as Error).message);
    } finally {
      setReading(false);
    }
  };

  const act = (action: "send" | "stop" | "new", body?: unknown) => {
    setError("");
    return editor
      .chat(action, body, session)
      .then(() => setSent((old) => old + 1))
      .catch((reason: Error) => {
        setError(reason.message);
        throw reason;
      });
  };

  const send = (event?: FormEvent) => {
    event?.preventDefault();
    if (!agent || reading || sending || chat.running || !message.trim() || (mustAgree && !agreed)) return;
    setSending(true);
    follow.current = true;
    setShowLatest(false);
    act("send", {
      agent: agent.id,
      message,
      consent: mustAgree && agreed,
      settings: chat.entries.length ? chat.settings : { model: model.trim() || null, effort: effort || null },
      references,
      attachments: attachments.map(({ name, text }) => ({ name, text })),
    })
      .then(() => {
        setMessage((draft) => (draft === message ? "" : draft));
        setAgreed(false);
        setAttachments([]);
        setReferences([]);
        setAgents((old) => old!.map((item) => (item.id === agent.id ? { ...item, consented: true } : item)));
      })
      .catch(() => {})
      .finally(() => setSending(false));
  };

  const keys = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing || event.ctrlKey || event.metaKey || event.altKey) return;
    const caret = event.currentTarget.selectionStart;
    const before = message.slice(0, caret);
    if (!sending && references.length + scope.length < 12 && event.key === "@" && (!before || /\s$/.test(before)) && !before.includes("`")) {
      event.preventDefault();
      setPicker("");
      return;
    }
    if (!before && event.key === "/") {
      event.preventDefault();
      if (actionMenu.current) {
        actionMenu.current.open = true;
        actionMenu.current.querySelector("button")?.focus();
      }
      return;
    }
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      send();
    }
  };

  if (!active) return null;

  if (!agents) {
    return (
      <p className="page" role="status">
        {error || "Looking for agents…"}
      </p>
    );
  }
  if (!agent) {
    return (
      <div className="page">
        <h1>{session ? "Ask about selection" : "Chat"}</h1>
        <p>
          No agent was found. Install Claude Code, Codex, or OpenCode, sign in to it, and start{" "}
          <code>lattice explore</code> again. Any other agent can connect with <code>lattice mcp</code>.
        </p>
      </div>
    );
  }
  const activity = chat.entries.reduce<{ start: number; text: string[]; kind: Chat["entries"][number]["kind"] }[]>((groups, entry, index) => {
    const last = groups.at(-1);
    if (entry.kind === "tool" && last?.kind === "tool") last.text.push(entry.text);
    else groups.push({ start: index, text: [entry.text], kind: entry.kind });
    return groups;
  }, []);
  const name = agents.find((item) => item.id === chat.agent)?.name ?? agent.name;

  return (
    <div className="chat">
      <div className="chat-head">
        <h1>{session ? "Ask about selection" : "Chat"}</h1>
        <button disabled={sending || !chat.entries.length} onClick={() => act("new").catch(() => {})} type="button">
          New chat
        </button>

      </div>
      {scope.length ? <div className="chat-scope">
        <ul aria-label="Selected project items">
          {scope.map((reference) => <li key={JSON.stringify(reference)}>{referenceLabel(reference)}</li>)}
        </ul>
        <p>The agent can still read the wider project through Lattice tools.</p>
      </div> : null}
      <div aria-live="polite" className="chat-log" ref={log} role="log" onScroll={(event) => {
        const pane = event.currentTarget;
        follow.current = pane.scrollHeight - pane.clientHeight - pane.scrollTop < 48;
        setShowLatest(!follow.current);
      }}>
        <div className="chat-column">
        {chat.entries.length ? null : (
          <p className="muted">
            Ask about this project, or ask for a change. A change shows up as a suggestion that you review.
          </p>
        )}
        {activity.map((entry) =>
          entry.kind === "tool" ? (
            <details className="chat-activity" key={entry.start}>
              <summary>{entry.text.length === 1 ? "Used 1 tool" : `Used ${entry.text.length} tools`}</summary>
              <ul>{entry.text.map((tool, index) => <li key={index}><code>{tool}</code></li>)}</ul>
            </details>
          ) : (
            <div className={`message ${entry.kind}`} key={entry.start}>
              <p className="who">{entry.kind === "you" ? "You" : entry.kind === "text" ? name : "Problem"}</p>
              {entry.kind === "text" ? <ChatReply text={entry.text[0]} /> : <p>{entry.text[0]}</p>}
            </div>
          ),
        )}
        {chat.running ? <p className="muted">{name} is working…</p> : null}
        </div>
      </div>
      <form className="chat-form chat-column" onSubmit={send}>
        {showLatest ? <button type="button" onClick={() => {
          if (log.current) log.current.scrollTop = log.current.scrollHeight;
        }}>Jump to latest</button> : null}
        <details className="chat-activity">
          <summary>Agent access</summary>
          <p>{agent.limits}</p>
          {settingsLocked ? <p>Start a new chat to change the model or effort.</p> : null}
        </details>
        {error ? (
          <p className="banner" role="alert">
            {error}
          </p>
        ) : null}
        {mustAgree ? (
          <label className="check">
            <input checked={agreed} onChange={(event) => setAgreed(event.target.checked)} type="checkbox" />
            {agent.name} may send this project, including its records, to its provider.
          </label>
        ) : null}
        {attachments.length ? (
          <ul className="chat-files" aria-label="Attachments">
            {attachments.map((file, index) => (
              <li key={index}>
                <details><summary>{file.name}</summary><pre>{file.text.slice(0, 500)}</pre></details>
                <button aria-label={`Remove ${file.name}`} disabled={sending} type="button"
                  onClick={() => setAttachments((old) => old.filter((_, at) => at !== index))}>×</button>
              </li>
            ))}
          </ul>
        ) : null}
        {references.length ? <ul className="chat-files" aria-label="Project references">
          {references.map((reference, index) => <li key={JSON.stringify(reference)}>
            <button disabled={sending} aria-label={`Remove ${referenceLabel(reference)}`}
              type="button" onClick={() => setReferences((old) => old.filter((_, at) => at !== index))}>
              {referenceLabel(reference)} ×
            </button>
          </li>)}
        </ul> : null}
        {picker !== null ? <ContextPicker api={api} initialQuery={picker} close={() => {
          setPicker(null);
          requestAnimationFrame(() => input.current?.focus());
        }} add={(reference) => {
          setReferences((old) => old.length + scope.length < 12 && !old.some((item) => JSON.stringify(item) === JSON.stringify(reference))
            ? [...old, reference] : old);
          setPicker(null);
          requestAnimationFrame(() => input.current?.focus());
        }} /> : null}
        <textarea
          ref={input}
          aria-label="Message"
          onChange={(event) => setMessage(event.target.value)}
          onKeyDown={keys}
          placeholder="Which orders have no customer?"
          rows={3}
          value={message}
        />
        <div className="chat-controls">
          <input ref={files} hidden type="file" multiple accept=".txt,.md,.markdown,.yaml,.yml,.json,.jsonl,.csv"
            onChange={(event) => {
              void addFiles(Array.from(event.target.files ?? []));
              event.target.value = "";
            }} />
          <button disabled={reading || sending} type="button" onClick={() => files.current?.click()}>
            {reading ? "Reading…" : "Attach files"}
          </button>
          <button disabled={sending || references.length + scope.length >= 12} type="button" onClick={() => setPicker("")}>@ Context</button>
          <details ref={actionMenu} className="chat-actions">
            <summary>/ Actions</summary>
            <ul>
              {actions.map(([label, prompt]) => <li key={label}><button type="button" onClick={() => {
                setMessage((draft) => draft ? `${prompt}\n\n${draft}` : prompt);
                if (actionMenu.current) actionMenu.current.open = false;
                input.current?.focus();
              }}>{label}</button></li>)}
            </ul>
          </details>
          <label>
            Agent
            <select disabled={settingsLocked} onChange={(event) => {
              setChoice(event.target.value);
              setAgreed(false);
              setModel("");
              setEffort("");
            }} value={agent.id}>
              {agents.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}
            </select>
          </label>
          <label>
            Model
            <input disabled={settingsLocked} maxLength={128}
              onChange={(event) => setModel(event.target.value)}
              placeholder={agent.id === "opencode" ? "provider/model#variant" : "Agent default"}
              value={chat.entries.length ? chat.settings?.model ?? "" : model} />
          </label>
          {agent.efforts.length > 0 ? (
            <label>
              Effort
              <select disabled={settingsLocked} onChange={(event) => setEffort(event.target.value)}
                value={chat.entries.length ? chat.settings?.effort ?? "" : effort}>
                <option value="">Agent default</option>
                {agent.efforts.map((level) => <option key={level}>{level}</option>)}
              </select>
            </label>
          ) : null}

          {chat.running ? (
            <button className="primary chat-send" onClick={() => act("stop").catch(() => {})} type="button">Stop</button>
          ) : (
            <button className="primary chat-send" disabled={reading || sending || !message.trim() || (mustAgree && !agreed)}
              type="submit">Send</button>
          )}
        </div>
      </form>
    </div>
  );
}
