import { createRoot } from "react-dom/client";
import { httpApi, httpEditor } from "./api";
import App from "./App";
import "./explorer.css";
import "./page.css";

// The token arrives in the fragment. Keep it for this tab and take it out of the address bar.
const given = new URLSearchParams(location.hash.slice(1)).get("token");
if (given) {
  sessionStorage.setItem("lattice-token", given);
  history.replaceState(null, "", location.pathname);
}

const token = sessionStorage.getItem("lattice-token") ?? "";
const api = httpApi(token);
const editor = httpEditor(token);
createRoot(document.getElementById("root")!).render(<App api={api} editor={editor} />);
