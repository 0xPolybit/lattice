/** A conversation with an agent that is installed on this computer. */

import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import type { Agent, Api, Chat, Editor } from "./api";

export default function ChatPage({ api, editor }: { api: Api; editor: Editor }) {
  const [agents, setAgents] = useState<Agent[] | null>(null);
  const [choice, setChoice] = useState("");
  const [chat, setChat] = useState<Chat>({ conversation: 0, agent: null, running: false, entries: [] });
  const [message, setMessage] = useState("");
  const [agreed, setAgreed] = useState(false);
  const [error, setError] = useState("");
  const [sending, setSending] = useState(false);
  const [sent, setSent] = useState(0);
  const end = useRef<HTMLDivElement>(null);

  // The server keeps the conversation, so it is still there after a reload or another page.
  useEffect(() => {
    api<{ agents: Agent[] }>("agents")
      .then((value) => setAgents(value.agents))
      .catch((reason: Error) => setError(reason.message));
  }, [api]);

  useEffect(() => {
    let live = true;
    let timer = 0;
    const poll = () =>
      api<Chat>("chat")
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
  }, [api, sent]);

  useEffect(() => {
    // Newer browsers return a promise here, which React would take for a cleanup function.
    void end.current?.scrollIntoView({ block: "nearest" });
  }, [chat.entries.length]);

  const agent = agents?.find((item) => item.id === (choice || chat.agent)) ?? agents?.[0];
  const mustAgree = agent !== undefined && !agent.consented;

  const act = (action: "send" | "stop" | "new", body?: unknown) => {
    setError("");
    return editor
      .chat(action, body)
      .then(() => setSent((old) => old + 1))
      .catch((reason: Error) => {
        setError(reason.message);
        throw reason;
      });
  };

  const send = (event?: FormEvent) => {
    event?.preventDefault();
    if (!agent || sending || chat.running || !message.trim() || (mustAgree && !agreed)) return;
    setSending(true);
    act("send", { agent: agent.id, message, consent: mustAgree && agreed })
      .then(() => {
        setMessage((draft) => (draft === message ? "" : draft));
        setAgreed(false);
        setAgents((old) => old!.map((item) => (item.id === agent.id ? { ...item, consented: true } : item)));
      })
      .catch(() => {})
      .finally(() => setSending(false));
  };

  const keys = (event: KeyboardEvent) => {
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      send();
    }
  };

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
        <h1>Chat</h1>
        <p>
          No agent was found. Install Claude Code, Codex, or OpenCode, sign in to it, and start{" "}
          <code>lattice explore</code> again. Any other agent can connect with <code>lattice mcp</code>.
        </p>
      </div>
    );
  }
  const name = agents.find((item) => item.id === chat.agent)?.name ?? agent.name;

  return (
    <div className="chat">
      <div className="chat-head">
        <label>
          Agent{" "}
          <select
            disabled={sending || chat.running}
            onChange={(event) => {
              setChoice(event.target.value);
              setAgreed(false);
              act("new").catch(() => {});
            }}
            value={agent.id}
          >
            {agents.map((item) => (
              <option key={item.id} value={item.id}>
                {item.name}
              </option>
            ))}
          </select>
        </label>
        <button disabled={sending || !chat.entries.length} onClick={() => act("new").catch(() => {})} type="button">
          New chat
        </button>
        <p className="muted">{agent.limits}</p>
      </div>
      <div aria-live="polite" className="chat-log" role="log">
        {chat.entries.length ? null : (
          <p className="muted">
            Ask about this project, or ask for a change. A change shows up as a suggestion that you review.
          </p>
        )}
        {chat.entries.map((entry, index) =>
          entry.kind === "tool" ? (
            <p className="muted" key={index}>
              Used <code>{entry.text}</code>
            </p>
          ) : (
            <div className={`message ${entry.kind}`} key={index}>
              <p className="who">{entry.kind === "you" ? "You" : entry.kind === "text" ? name : "Problem"}</p>
              <p>{entry.text}</p>
            </div>
          ),
        )}
        {chat.running ? <p className="muted">{name} is working…</p> : null}
        <div ref={end} />
      </div>
      <form className="chat-form" onSubmit={send}>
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
        <textarea
          aria-label="Message"
          onChange={(event) => setMessage(event.target.value)}
          onKeyDown={keys}
          placeholder="Which orders have no customer?"
          rows={3}
          value={message}
        />
        <div className="actions">
          <button className="primary" disabled={sending || chat.running || !message.trim() || (mustAgree && !agreed)} type="submit">
            Send
          </button>
          {chat.running ? (
            <button onClick={() => act("stop").catch(() => {})} type="button">
              Stop
            </button>
          ) : null}
        </div>
      </form>
    </div>
  );
}
