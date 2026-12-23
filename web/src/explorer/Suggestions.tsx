/** Changes that an agent suggests, waiting for a person. */

import { useCallback, useEffect, useState } from "react";
import type { Api, Editor, Proposal } from "./api";
import { useEdit } from "./Edit";

export default function Suggestions({
  api,
  editor,
  applied,
  version,
}: {
  api: Api;
  editor: Editor;
  applied: () => void;
  version: number;
}) {
  const edit = useEdit();
  const [waiting, setWaiting] = useState<Proposal[]>([]);
  const [error, setError] = useState("");

  const read = useCallback(() => {
    api<{ proposals: Proposal[] }>("proposals")
      .then((value) => setWaiting(value.proposals))
      // The server is gone or restarted; the rest of the page says so when it is used.
      .catch(() => setWaiting([]));
  }, [api]);

  // An agent in a terminal can add one at any time.
  useEffect(() => {
    read();
    const timer = setInterval(read, 3000);
    return () => clearInterval(timer);
  }, [read, version]);

  if (!waiting.length || !edit) return null;
  return (
    <details aria-label="Suggestions" className="suggestions">
      <summary>Suggestions ({waiting.length})</summary>
      {error ? (
        <p className="banner" role="alert">
          {error}
        </p>
      ) : null}
      <ul>
        {waiting.map((item) => (
          <li key={item.id}>
            <p>{item.summary}</p>
            <div className="actions">
              <button
                onClick={() => edit({ title: item.summary, proposal: item.id, changes: () => [] })}
                type="button"
              >
                Review
              </button>
              <button
                onClick={() =>
                  editor
                    .discard(item.id)
                    .then(() => {
                      setError("");
                      applied();
                    })
                    .catch((reason: Error) => setError(reason.message))
                }
                type="button"
              >
                Discard
              </button>
            </div>
          </li>
        ))}
      </ul>
    </details>
  );
}
