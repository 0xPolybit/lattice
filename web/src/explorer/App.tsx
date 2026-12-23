import { useEffect, useState } from "react";
import lightMark from "../../../assets/brand/lattice-mark-light.svg";
import mark from "../../../assets/brand/lattice-mark.svg";
import type { Api, Design, Editor, Key, Project } from "./api";
import ChatPage, { type ChatDefaults } from "./Chat";
import { SelectionProvider } from "./SelectionChat";
import { Failure } from "./Details";
import { EditProvider } from "./Edit";
import Explorer from "./Explorer";
import { ChecksPage, OntologyPage, QuestionsPage } from "./Pages";
import Status from "./Status";
import Suggestions from "./Suggestions";

const PAGES = ["Explorer", "Ontology", "Questions", "Checks", "Chat"] as const;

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
  const [chatDefaults, setChatDefaults] = useState<ChatDefaults>({ agent: "", model: "", effort: "" });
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
              <source media="(prefers-color-scheme: dark)" srcSet={lightMark} />
              <img alt="" height="28" src={mark} width="28" />
            </picture>
            Lattice
          </p>
          <p className="project-name">{project.name ?? "Unnamed project"}</p>
          <ul>
            {PAGES.filter((name) => editable || name !== "Chat").map((name) => (
              <li key={name}>
                <button aria-current={page === name ? "page" : undefined} onClick={() => setPage(name)} type="button">
                  {name}
                </button>
              </li>
            ))}
          </ul>
          <button className="refresh" onClick={retry} type="button">
            Refresh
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
          {page === "Explorer" ? <Status api={api} go={setPage} version={version} /> : null}
          <SelectionProvider api={api} editor={editable && page !== "Chat" && page !== "Checks" ? editor : undefined}
            defaults={chatDefaults} applied={retry} version={version}>
          {editable ? <ChatPage api={api} editor={editor} active={page === "Chat"} onSettings={setChatDefaults} /> : null}
          {page === "Explorer" ? (
            <Explorer api={api} colorOf={colorOf} project={project} retry={retry} target={target} version={version} />
          ) : page === "Ontology" ? (
            <OntologyPage colorOf={colorOf} design={design} project={project} />
          ) : page === "Questions" ? (
            <QuestionsPage api={api} design={design} open={open} project={project} retry={retry} version={version} />
          ) : page === "Chat" && editable ? null : (
            <ChecksPage api={api} open={open} retry={retry} version={version} />
          )}
          </SelectionProvider>
        </Content>
      </EditProvider>
    </div>
  );
}
