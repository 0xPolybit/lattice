/** A conversation with an agent that is installed on this computer. */

import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { actions, ContextPicker, referenceLabel, type Reference } from "./ChatContext";
import mark from "../../../assets/brand/lattice-mark.svg";
import lightMark from "../../../assets/brand/lattice-mark-light.svg";
import ChatReply from "./ChatReply";
import type { Agent, Api, Chat, Editor } from "./api";

const icons = {
  send: "M12 20V4m-7 7 7-7 7 7",
  stop: "M6 6h12v12H6z",
  attach: "M20 11 11 20a6 6 0 0 1-8-8L13 2a4 4 0 0 1 6 6L9 18a2 2 0 0 1-3-3l9-9",
  actions: "M14 2 4 14h7l-1 8 10-12h-7z",
  settings: "M3 7h4m4 0h10M3 17h11m4 0h3M7 4h4v6H7zM14 14h4v6h-4z",
  plus: "M5 12h14M12 5v14",
  down: "m6 9 6 6 6-6",
  close: "M5 5l14 14M5 19 19 5",
  arrow: "M5 19 19 5M7 5h12v12",
};

function Icon({ name }: { name: keyof typeof icons }) {
  return <svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill={name === "stop" ? "currentColor" : "none"}
    stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d={icons[name]} /></svg>;
}

function Brand() {
  return <picture><source media="(prefers-color-scheme: dark)" srcSet={lightMark} /><img alt="" src={mark} width="24" height="24" /></picture>;
}

function Working({ tool }: { tool?: string }) {
  const [start] = useState(() => Date.now());
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => setSeconds(Math.floor((Date.now() - start) / 1000)), 1000);
    return () => clearInterval(timer);
  }, [start]);
  return <div className="working" role="status"><span className="pulse" />
    {tool ? `Working · ${tool.replaceAll("_", " ")}` : "Working"}
    <time aria-hidden="true">{Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, "0")}</time>
  </div>;
}

export type ChatDefaults = { agent: string; model: string; effort: string };

export default function ChatPage({ api, editor, active, session, scope = [], initial, prompt = "", onClose, onSettings, onRunning, enabled, onProviders }: {
  api: Api;
  editor: Editor;
  active: boolean;
  session?: string;
  scope?: Reference[];
  initial?: ChatDefaults;
  prompt?: string;
  onClose?: () => void;
  onSettings?: (settings: ChatDefaults) => void;
  onRunning?: (running: boolean) => void;
  enabled: string[];
  onProviders?: () => void;
}) {
  const [agents, setAgents] = useState<Agent[] | null>(null);
  const [choice, setChoice] = useState(initial?.agent ?? "");
  const [chat, setChat] = useState<Chat>({ conversation: 0, agent: null, running: false, entries: [] });
  const [references, setReferences] = useState<Reference[]>([]);
  const [picker, setPicker] = useState<string | null>(null);
  const actionMenu = useRef<HTMLDialogElement>(null);
  const settings = useRef<HTMLDialogElement>(null);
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

  useEffect(() => {
    setChoice(initial?.agent ?? "");
    setModel(initial?.model ?? "");
    setEffort(initial?.effort ?? "");
    setAgreed(false);
  }, [initial]);

  const connected = agents?.filter((item) => enabled.includes(item.id));
  const agent = chat.entries.length
    ? agents?.find((item) => item.id === chat.agent)
    : connected?.find((item) => item.id === choice) ?? connected?.[0];
  const disconnected = agent !== undefined && !enabled.includes(agent.id);
  const agentId = agent?.id ?? "";
  const currentModel = chat.entries.length ? chat.settings?.model ?? "" : choice === agentId ? model : "";
  const currentEffort = chat.entries.length ? chat.settings?.effort ?? "" : choice === agentId ? effort : "";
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

  const act = (action: "send" | "stop" | "new" | "fork" | "branch", body?: unknown) => {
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
    if (!agent || disconnected || reading || sending || chat.running || !message.trim() || (mustAgree && !agreed)) return;
    setSending(true);
    follow.current = true;
    setShowLatest(false);
    act("send", {
      agent: agent.id,
      message,
      consent: mustAgree && agreed,
      settings: chat.entries.length ? chat.settings : { model: currentModel.trim() || null, effort: currentEffort || null },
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
        actionMenu.current.showModal();
        actionMenu.current.querySelector("button")?.focus();
      }
      return;
    }
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      send();
    }
  };

  const closeButton = onClose ? <button className="close-chat" type="button" aria-label="Close" title="Close" onClick={onClose}>
    <Icon name="close" /><span className="sr-only">Close</span>
  </button> : null;
  if (!active) return null;

  if (!agents) {
    return (
      <p className="page" role="status">{closeButton}
        {error || "Looking for agents…"}
      </p>
    );
  }
  if (!agent) {
    return (
      <div className="page">{closeButton}
        <h1>{session ? "Ask about selection" : "Chat"}</h1>
        <p>
          {chat.entries.length ? "The provider for this conversation is no longer available." :
            "Connect an installed provider in Settings to start a chat."}
        </p>
        {onProviders && <button type="button" onClick={onProviders}>Open Settings</button>}
        {chat.entries.length > 0 && <button type="button" onClick={() => act("new").catch(() => {})}>New chat</button>}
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
    <div className={chat.entries.length ? "chat" : "chat fresh"}>
      <div className="chat-head">
        <h1>{session ? "Ask about selection" : "Chat"}</h1>
        {disconnected && <p role="status">Reconnect {agent.name} in Settings to continue.</p>}
        {(chat.branches ?? 1) > 1 ? <select aria-label="Conversation branch" disabled={sending || chat.running} value={chat.branch}
          onChange={(event) => act("branch", Number(event.target.value)).catch(() => {})}>
          {Array.from({ length: chat.branches! }, (_, at) => <option key={at} value={at}>{at ? `Fork ${at}` : "Original"}</option>)}
        </select> : null}
        {chat.entries.length > 0 ? <button className="new-chat" disabled={sending || chat.running} onClick={() => act("new").catch(() => {})} type="button">
          <Icon name="plus" /> New chat
        </button> : null}
        {closeButton}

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
        {!chat.entries.length && <div className="chat-welcome">
          <Brand />
          <h2>{session ? "What would you like to know?" : "Ask about your project"}</h2>
          {!message && <div className="starters">
            {(session ? ["Explain this selection", "Check for inconsistencies"] :
              ["How are my classes connected?", "Check my records for gaps", "Suggest a new question"]).map((example) =>
              <button type="button" key={example} onClick={() => { setMessage(example); input.current?.focus(); }}>
                {example}<Icon name="arrow" />
              </button>)}
          </div>}
        </div>}
        {activity.map((entry) =>
          entry.kind === "tool" ? (
            <details className="chat-activity" key={entry.start}>
              <summary>{entry.text.length === 1 ? "Used 1 tool" : `Used ${entry.text.length} tools`}</summary>
              <ul>{entry.text.map((tool, index) => <li key={index}><code>{tool}</code></li>)}</ul>
            </details>
          ) : (
            <div className={`message ${entry.kind}`} key={`${chat.conversation}-${entry.start}`}>
              {entry.kind !== "you" && <p className="who">{entry.kind === "text" ? <><Brand />{name}</> : "Problem"}</p>}
              {entry.kind === "text" ? <ChatReply text={entry.text[0]} busy={sending || chat.running}
                fork={() => { follow.current = true; act("fork", entry.start).then(() => input.current?.focus()).catch(() => {}); }}
                followUp={() => { setMessage((draft) => draft || "Explain that with an example from this project."); input.current?.focus(); }} /> : <p>{entry.text[0]}</p>}
            </div>
          ),
        )}
        {chat.running ? <Working tool={activity.at(-1)?.kind === "tool" ? activity.at(-1)?.text.at(-1) : undefined} /> : null}
        </div>
      </div>
      <form className="chat-form chat-column" onSubmit={send}>
        {showLatest ? <button type="button" onClick={() => {
          if (log.current) log.current.scrollTop = log.current.scrollHeight;
        }}>Jump to latest</button> : null}
        {error ? (
          <p className="banner" role="alert">
            {error}
          </p>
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
          placeholder={session ? "Ask about these items…" : "Ask a question, @ mention an item, or / choose an action"}
          rows={2}
          value={message}
        />
        <div className="chat-controls">
          <input ref={files} hidden type="file" multiple accept=".txt,.md,.markdown,.yaml,.yml,.json,.jsonl,.csv"
            onChange={(event) => {
              void addFiles(Array.from(event.target.files ?? []));
              event.target.value = "";
            }} />
          <button className="chat-icon" aria-label="Attach files" title="Attach files" disabled={reading || sending} type="button" onClick={() => files.current?.click()}>
            <Icon name="attach" />
          </button>
          <button className="chat-icon mention" aria-label="Add project context" title="Add project context (@)" disabled={sending || references.length + scope.length >= 12} type="button" onClick={() => setPicker("")}>@</button>
          <button className="chat-icon" aria-label="Actions" title="Actions (/)" type="button" onClick={() => actionMenu.current?.showModal()}><Icon name="actions" /></button>
          <dialog ref={actionMenu} className="edit chat-panel" aria-label="Actions">
            <h2>Actions</h2>
            {actions.map(([label, prompt]) => <button className="action-choice" type="button" key={label} onClick={() => {
              setMessage((draft) => draft ? `${prompt}\n\n${draft}` : prompt);
              actionMenu.current?.close();
              input.current?.focus();
            }}>{label}<Icon name="arrow" /></button>)}
            <button type="button" onClick={() => actionMenu.current?.close()}>Cancel</button>
          </dialog>
          <button type="button" className="model-choice" aria-haspopup="dialog" title="Agent, model, effort and access" onClick={() => settings.current?.showModal()}>
            <Icon name="settings" /><span>{[agent.name, currentModel, currentEffort].filter(Boolean).join(" · ")}</span><Icon name="down" />
          </button>
          <dialog ref={settings} className="edit chat-panel" aria-label="Agent settings" onKeyDown={(event) => {
            if (!event.nativeEvent.isComposing && event.key === "Enter" && event.target instanceof HTMLInputElement) {
              event.preventDefault();
              settings.current?.close();
            }
          }}>
          <h2>Agent settings</h2>
          <label>
            Agent
            <select disabled={settingsLocked} onChange={(event) => {
              setChoice(event.target.value);
              setAgreed(false);
              setModel("");
              setEffort("");
            }} value={agent.id}>
              {(settingsLocked ? agents : connected ?? []).map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}
            </select>
          </label>
          <label>
            Model
            <input disabled={settingsLocked} maxLength={128}
              onChange={(event) => { setChoice(agentId); setModel(event.target.value); }}
              placeholder={agent.id === "opencode" ? "provider/model#variant" : "Agent default"}
              value={chat.entries.length ? chat.settings?.model ?? "" : choice === agentId ? model : ""} />
          </label>
          {agent.efforts.length > 0 ? (
            <label>
              Effort
              <select disabled={settingsLocked} onChange={(event) => { setChoice(agentId); setEffort(event.target.value); }}
                value={chat.entries.length ? chat.settings?.effort ?? "" : choice === agentId ? effort : ""}>
                <option value="">Agent default</option>
                {agent.efforts.map((level) => <option key={level}>{level}</option>)}
              </select>
            </label>
          ) : null}

          <p className="muted">{agent.limits}</p>
          {settingsLocked && <p>Start a new chat to change these settings.</p>}
          <button type="button" onClick={() => settings.current?.close()}>Done</button>
          </dialog>
          {chat.running ? (
            <button className="primary chat-send" onClick={() => act("stop").catch(() => {})} type="button" aria-label="Stop" title="Stop"><Icon name="stop" /></button>
          ) : (
            <button className="primary chat-send" disabled={disconnected || reading || sending || !message.trim() || (mustAgree && !agreed)}
              type="submit" aria-label="Send" title="Send"><Icon name="send" /><span className="sr-only">Send</span></button>
          )}
        </div>
        {mustAgree ? (
          <label className="check">
            <input checked={agreed} onChange={(event) => setAgreed(event.target.checked)} type="checkbox" />
            {agent.name} may send this project, including its records, to its provider.
          </label>
        ) : null}
      </form>
    </div>
  );
}
