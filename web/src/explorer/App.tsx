import { useEffect, useState } from "react";
import lightMark from "../../../assets/brand/lattice-mark-light.svg";
import mark from "../../../assets/brand/lattice-mark.svg";
import type { Api, Design, Editor, Key, Project } from "./api";
import ChatPage, { type ChatDefaults } from "./Chat";
import { SelectionProvider } from "./SelectionChat";
import { Failure } from "./Details";
import { EditProvider } from "./Edit";
import Explorer from "./Explorer";
import Icon, { type IconName } from "./icons";
import { ChecksHeading, ChecksPage, OntologyPage, QuestionsHeading, QuestionsPage } from "./Pages";
import Status from "./Status";
import Suggestions from "./Suggestions";
import Settings, { readPreferences } from "./Settings";

const PAGES = ["Explorer", "Ontology", "Questions", "Checks", "Chat", "Settings"] as const;

const PAGE_ICONS: Record<(typeof PAGES)[number], IconName> = {
  Explorer: "graph",
  Ontology: "tree-structure",
  Questions: "seal-question",
  Checks: "check-circle",
  Chat: "chat-circle",
  Settings: "gear-six",
};

// Chosen to stay apart under common colour blindness. Every mark also has a text label.
const PALETTE = ["#2a78d6", "#eb6834", "#1baf7a", "#eda100", "#e87ba4", "#008300", "#4a3aa7", "#e34948"];

/** `start` and `embedded` are for a host page, which has its own `main` element. */
export default function App({
  api,
  editor,
  start = "Explorer",
  embedded = false,
}: {
  api: Api;
  /** Without one, the page only reads. */
  editor?: Editor;
  start?: (typeof PAGES)[number];
  embedded?: boolean;
}) {
  const Content = embedded ? "div" : "main";
  const [preferences, setPreferences] = useState(readPreferences);
  useEffect(() => {
    if (!embedded) document.documentElement.dataset.theme = preferences.theme;
  }, [embedded, preferences.theme]);
  const [chatDefaults, setChatDefaults] = useState<ChatDefaults>(preferences.chat);
  const [showProviders, setShowProviders] = useState(false);
  const [page, setPage] = useState(start);
  const [project, setProject] = useState<Project | null>(null);
  const [version, setVersion] = useState(0);
  const [target, setTarget] = useState<Key | null>(null);
  const [definition, setDefinition] = useState("");
  const [error, setError] = useState("");
  const [design, setDesign] = useState<Design | null>(null);
  const editable = editor !== undefined && project?.editable === true;

  useEffect(() => {
    let live = true;
    setDesign(null);
    api<Project>("project")
      .then(async (value) => {
        if (!live) return;
        setProject(value);
        setError("");
        if (editor && value.editable) {
          const files = await api<Design>("design");
          if (!files.ontology) throw new Error("Open a project with a nonempty ontology.yaml to edit it.");
          if (live) setDesign(files);
        }
      })
      .catch((reason: Error) => live && setError(reason.message));
    return () => {
      live = false;
    };
  }, [api, editor, version]);

  const retry = () => setVersion((old) => old + 1);

  if (!project) {
    return (
      <div className="lx">
        {error ? (
          <Failure message={error} retry={retry} />
        ) : (
          <p className="page" role="status">
            Loading…
          </p>
        )}
      </div>
    );
  }

  const colorOf = (name: string) =>
    PALETTE[Math.max(0, project.classes.findIndex((item) => item.name === name)) % PALETTE.length];
  const open = (key: Key) => {
    setTarget(key);
    setPage("Explorer");
  };

  return (
    <div className="lx">
      <EditProvider applied={retry} editor={editable && design ? editor : undefined}>
        <nav aria-label="Pages" className="rail">
          <p className="brand">
            <picture>
              {preferences.theme !== "light" && <source media={preferences.theme === "dark" ? undefined : "(prefers-color-scheme: dark)"} srcSet={lightMark} />}
              <img alt="Lattice" height="22" src={mark} width="22" />
            </picture>
            <span className="project-name" title={project.name ?? undefined}>{project.name ?? "Unnamed project"}</span>
            {/* An embedded page is always read-only, and its host says so. */}
            {editable || embedded ? null : <span className="badge" title="Change the files to change the data.">Read-only</span>}
            <button aria-label="Refresh" className="icon-button" onClick={retry} title="Read the files again" type="button">
              <Icon name="arrows-clockwise" />
            </button>
          </p>
          <ul>
            {PAGES.filter((name) => (editable || name !== "Chat") && (!embedded || name !== "Settings")).map((name) => (
              <li key={name}>
                <button data-page={name} aria-current={page === name ? "page" : undefined} onClick={() => { setShowProviders(false); setPage(name); }} type="button">
                  <Icon name={PAGE_ICONS[name]} size={18} />{name}
                </button>
              </li>
            ))}
          </ul>
        </nav>
        <Content className="content">
          {error ? <Failure message={error} retry={retry} /> : null}
          {project.errors && page !== "Checks" ? (
            <p className="banner" role="alert">
              The ontology has errors.{" "}
              <button className="text-button" onClick={() => setPage("Checks")} type="button">
                See the checks
              </button>
            </p>
          ) : null}
          {editable && design ? <Suggestions api={api} applied={retry} editor={editor} version={version} /> : null}
          <SelectionProvider api={api} editor={editable && page !== "Chat" && page !== "Checks" && page !== "Settings" ? editor : undefined}
            heading={page === "Settings" ? <h1>Settings</h1> : page === "Questions" ? <QuestionsHeading project={project} /> : page === "Checks" ? <ChecksHeading retry={retry} /> : page === "Explorer" || page === "Ontology" ? <><h1>{page}</h1>
              {page === "Explorer" ? <Status api={api} go={setPage} version={version} /> : null}</> : null}
            defaults={chatDefaults} enabledProviders={preferences.enabled} applied={retry} version={version}>
          {editable ? <ChatPage api={api} editor={editor} active={page === "Chat"} initial={preferences.chat} enabled={preferences.enabled}
            sources={{ classes: project.classes, openRecord: open, openClass: (name) => { setDefinition(name); setPage("Ontology"); } }}
            onProviders={() => { setShowProviders(true); setPage("Settings"); }} onSettings={setChatDefaults} /> : null}
          {page === "Explorer" ? (
            <Explorer api={api} colorOf={colorOf} project={project} retry={retry} target={target} version={version} />
          ) : page === "Ontology" ? (
            <OntologyPage colorOf={colorOf} design={design} project={project} start={definition} />
          ) : page === "Questions" ? (
            <QuestionsPage api={api} design={design} open={open} project={project} retry={retry} version={version} />
          ) : page === "Settings" ? (
            <Settings api={api} design={design} editable={editable} value={preferences} showProviders={showProviders} update={(next) => {
              if (next.chat !== preferences.chat) setChatDefaults(next.chat);
              setPreferences(next);
            }} />
          ) : page === "Chat" && editable ? null : (
            <ChecksPage api={api} open={open} project={project} retry={retry} version={version} />
          )}
          </SelectionProvider>
        </Content>
      </EditProvider>
    </div>
  );
}
