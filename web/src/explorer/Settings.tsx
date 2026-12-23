import { useEffect, useState } from "react";
import type { Agent, Api, Design } from "./api";
import Icon from "./icons";
import type { ChatDefaults } from "./Chat";
import { useEdit } from "./Edit";
import * as forms from "./forms";
import claudeIcon from "./provider-icons/claudecode.svg";
import codexIcon from "./provider-icons/codex.svg";
import antigravityIcon from "./provider-icons/antigravity.svg";
import opencodeIcon from "./provider-icons/opencode.svg";

const providers = [
  { id: "claude", name: "Claude Code", command: "claude", icon: claudeIcon },
  { id: "codex", name: "Codex", command: "codex", icon: codexIcon },
  { id: "antigravity", name: "Antigravity", command: "agy", icon: antigravityIcon },
  { id: "opencode", name: "OpenCode", command: "opencode", icon: opencodeIcon },
];

export type Preferences = {
  theme: "system" | "light" | "dark";
  enabled: string[];
  chat: ChatDefaults;
};

const defaults: Preferences = {
  theme: "system",
  enabled: ["claude", "codex", "opencode"],
  chat: { agent: "", model: "", effort: "" },
};

const storageKey = "lattice-explorer-preferences";

export function readPreferences(): Preferences {
  try {
    const saved = localStorage.getItem(storageKey);
    return saved ? { ...defaults, ...JSON.parse(saved) } : defaults;
  } catch {
    return defaults;
  }
}

export function savePreferences(value: Preferences) {
  localStorage.setItem(storageKey, JSON.stringify(value));
}

const sections = ["Appearance", "Project", "Chat", "Providers"] as const;

export default function Settings({ api, design, editable, value, update, showProviders }: {
  api: Api;
  design: Design | null;
  editable: boolean;
  showProviders: boolean;
  value: Preferences;
  update: (value: Preferences) => void;
}) {
  const edit = useEdit();
  const [section, setSection] = useState<(typeof sections)[number]>(showProviders ? "Providers" : "Appearance");
  const [agents, setAgents] = useState<Agent[] | null>(null);
  const [error, setError] = useState("");
  const [scan, setScan] = useState(0);
  const [storageError, setStorageError] = useState(false);

  useEffect(() => {
    if (!editable) return;
    let live = true;
    api<{ agents: Agent[] }>("agents").then(
      ({ agents }) => { if (live) setAgents(agents); },
      (reason: Error) => { if (live) setError(reason.message); },
    );
    return () => { live = false; };
  }, [api, editable, scan]);

  const change = (next: Preferences) => {
    update(next);
    try {
      savePreferences(next);
      setStorageError(false);
    } catch {
      setStorageError(true);
    }
  };
  const scanAgain = () => {
    setError("");
    setAgents(null);
    setScan((current) => current + 1);
  };
  const setChat = (chat: ChatDefaults) => change({ ...value, chat });
  const connected = agents?.filter(({ id }) => value.enabled.includes(id)) ?? [];
  const preferred = connected.find(({ id }) => id === value.chat.agent);

  return (
    <div className="settings-layout">
      <nav className="settings-nav" aria-label="Settings sections">
        {(editable ? sections : sections.slice(0, 2)).map((name) => (
          <button key={name} type="button" aria-current={section === name ? "page" : undefined}
            onClick={() => setSection(name)}>{name}</button>
        ))}
      </nav>
      <section className="settings-section" aria-labelledby="settings-section-title">
        <h2 id="settings-section-title">{section}</h2>
        {storageError && <p role="status">Changes apply for this visit. The browser could not save them.</p>}
        {section === "Appearance" && <div className="settings-row">
          <strong>Theme</strong>
          <div aria-label="Theme" className="switch" role="group">
            {(["system", "light", "dark"] as const).map((theme) => (
              <button aria-pressed={value.theme === theme} key={theme} onClick={() => change({ ...value, theme })} type="button">
                {theme[0].toUpperCase() + theme.slice(1)}
              </button>
            ))}
          </div>
        </div>}
        {section === "Project" && (edit && design ? [
          { title: "Project details", description: "Name, version, namespace, and other ontology metadata.", form: forms.editProject },
          { title: "Imports", description: "Reuse definitions from other ontologies.", form: forms.editImports },
          { title: "Mappings", description: "Map ontology terms to external schemas.", form: forms.editMappings },
        ].map(({ title, description, form }) => (
          <div className="settings-row" key={title}>
            <div><strong>{title}</strong><small>{description}</small></div>
            <button aria-label={`Edit ${title.toLowerCase()}`} type="button" onClick={() => edit(form(design))}>Edit</button>
          </div>
        )) : <p>Project editing is unavailable in this view.</p>)}
        {section === "Chat" && <>
          <p className="muted">Defaults apply to new chats. Conversations already in progress keep their settings.</p>
          <label className="settings-row"><strong>Default provider</strong>
            <select value={value.chat.agent} onChange={(event) => setChat({ agent: event.target.value, model: "", effort: "" })}>
              <option value="">Automatic</option>
              {value.chat.agent && !preferred && <option value={value.chat.agent}>Saved provider unavailable</option>}
              {connected.map(({ id, name }) => <option key={id} value={id}>{name}</option>)}
            </select>
          </label>
          <label className="settings-row"><span><strong>Default model</strong><small>Leave blank to use the provider’s default.</small></span>
            <input disabled={!preferred} maxLength={128} value={value.chat.model}
              onChange={(event) => setChat({ ...value.chat, model: event.target.value })} />
          </label>
          {preferred && preferred.efforts.length > 0 && <label className="settings-row"><strong>Default effort</strong>
            <select value={value.chat.effort} onChange={(event) => setChat({ ...value.chat, effort: event.target.value })}>
              <option value="">Provider default</option>
              {preferred.efforts.map((effort) => <option key={effort}>{effort}</option>)}
            </select>
          </label>}
          {!connected.length && <button type="button" onClick={() => setSection("Providers")}>Manage providers</button>}
        </>}
        {section === "Providers" && <>
          <div className="settings-row settings-intro">
            <p className="muted">Install and sign in to a provider on the device running Lattice. Connecting makes it available in chat. Chat asks before sharing project data.</p>
            <button type="button" onClick={scanAgain}><Icon name="arrows-clockwise" />Rescan</button>
          </div>
          {error ? <p role="alert">{error}</p> : !agents ? <p role="status">Looking for installed providers…</p> : providers.map(({ id, name, command, icon }) => {
            const found = agents.find((agent) => agent.id === id);
            const enabled = value.enabled.includes(id);
            return <div className="settings-row" key={id}>
              <div className="provider-identity">
                <span className="provider-icon"><img src={icon} alt="" width="18" height="18" /></span>
                <div>
                  <strong>{name}</strong>
                  <small>{found ? enabled ? "Connected to chat" : "Installed" : <>Install <code>{command}</code> on the device running Lattice.</>}</small>
                </div>
              </div>
              <button type="button" disabled={!found} aria-label={`${found ? enabled ? "Disconnect" : "Connect" : "Unavailable"} ${name}`}
                onClick={() => change({ ...value, enabled: enabled ? value.enabled.filter((item) => item !== id) : [...value.enabled, id] })}>
                {found ? enabled ? "Disconnect" : "Connect" : "Unavailable"}
              </button>
            </div>;
          })}
        </>}
      </section>
    </div>
  );
}
