import "@fontsource-variable/manrope";
import "@fontsource-variable/geist-mono";
import React from "react";
import ReactDOM from "react-dom/client";
import App, { parseDocSlug } from "./App";
import { loadDoc } from "./docs";
import "./index.css";

// A docs page arrives with its text already in the HTML. Fetch the same page before React takes
// over, so that it is not replaced by a loading message.
const slug = parseDocSlug(window.location.pathname);
// A failure here is reported by the docs page itself.
if (slug !== null) await loadDoc(slug).catch(() => {});

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
