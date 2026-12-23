import { useEffect, useState } from "react";
import lightMark from "../../../assets/brand/lattice-mark-light.svg";
import mark from "../../../assets/brand/lattice-mark.svg";
import type { Api, Design, Editor, Key, Project } from "./api";
import ChatPage, { type ChatDefaults } from "./Chat";
import { SelectionProvider } from "./SelectionChat";
import { Failure } from "./Details";
import { EditProvider } from "./Edit";
import Explorer from "./Explorer";
import { ChecksPage, OntologyPage, QuestionsHeading, QuestionsPage } from "./Pages";
import Status from "./Status";
import Suggestions from "./Suggestions";
import Settings, { readPreferences } from "./Settings";

const PAGES = ["Explorer", "Ontology", "Questions", "Checks", "Chat", "Settings"] as const;

const paths = {
  Explorer: "M10 4a6 6 0 1 0 0 12 6 6 0 1 0 0-12m5 11 6 6",
  Ontology: "M9 3h6v5H9zM3 16h6v5H3zM15 16h6v5h-6zM12 8v4M6 16v-4h12v4",
  Questions: "M4 4h16v13H9l-5 4zM10 9a2 2 0 1 1 3 1.7q-1 .5-1 1.3M12 14h.01",
  Checks: "M21 12a9 9 0 1 1-9-9 9 9 0 0 1 9 9M8 12l3 3 5-6",
  Chat: "M21 11a9 8 0 0 1-9 8 10 10 0 0 1-4-.8L3 20l1.5-4A8 8 0 0 1 3 11a9 8 0 0 1 18 0M8 10h8M8 13h5",
  Settings: "M4 7h16M4 17h16M8 4v6M16 14v6",
  Refresh: "M20 10a8 8 0 1 0-1 7M20 4v6h-6",
};

function PageIcon({ name }: { name: keyof typeof paths }) {
  return <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    strokeLinecap="round" strokeLinejoin="round" strokeWidth="1.7" aria-hidden="true"><path d={paths[name]} /></svg>;
}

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
              <img alt="" height="28" src={mark} width="28" />
            </picture>
            Lattice
          </p>
          <p className="project-name">{project.name ?? "Unnamed project"}</p>
          <ul>
            {PAGES.filter((name) => (editable || name !== "Chat") && (!embedded || name !== "Settings")).map((name) => (
              <li key={name}>
                <button aria-current={page === name ? "page" : undefined} onClick={() => { setShowProviders(false); setPage(name); }} type="button">
                  <PageIcon name={name} />{name}
                </button>
              </li>
            ))}
          </ul>
          <button className="refresh" onClick={retry} type="button">
            <PageIcon name="Refresh" />Refresh
          </button>
          <p className="muted">
            {editable ? "Each change is shown before it is saved." : "Read-only. Change the files to change the data."}
          </p>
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
            heading={page === "Settings" ? <h1>Settings</h1> : page === "Questions" ? <QuestionsHeading project={project} /> : page === "Explorer" || page === "Ontology" ? <><h1>{page}</h1>
              {page === "Explorer" ? <Status api={api} go={setPage} version={version} /> :
                <span className="muted">{project.classes.length} {project.classes.length === 1 ? "class" : "classes"} · {project.enums.length} {project.enums.length === 1 ? "enum" : "enums"}</span>}</> : null}
            defaults={chatDefaults} enabledProviders={preferences.enabled} applied={retry} version={version}>
          {editable ? <ChatPage api={api} editor={editor} active={page === "Chat"} initial={preferences.chat} enabled={preferences.enabled}
            onProviders={() => { setShowProviders(true); setPage("Settings"); }} onSettings={setChatDefaults} /> : null}
          {page === "Explorer" ? (
            <Explorer api={api} colorOf={colorOf} project={project} retry={retry} target={target} version={version} />
          ) : page === "Ontology" ? (
            <OntologyPage colorOf={colorOf} design={design} project={project} />
          ) : page === "Questions" ? (
            <QuestionsPage api={api} design={design} open={open} project={project} retry={retry} version={version} />
          ) : page === "Settings" ? (
            <Settings api={api} design={design} editable={editable} value={preferences} showProviders={showProviders} update={(next) => {
              if (next.chat !== preferences.chat) setChatDefaults(next.chat);
              setPreferences(next);
            }} />
          ) : page === "Chat" && editable ? null : (
            <ChecksPage api={api} open={open} retry={retry} version={version} />
          )}
          </SelectionProvider>
        </Content>
      </EditProvider>
    </div>
  );
}
