import { useEffect, useState } from "react";
import Icon from "./icons";
import type { Api, Checks, Questions } from "./api";

type Line = { text: string; page?: "Checks" | "Questions" };

/** One line above the first view: the first thing that fails, or that nothing does. */
export default function Status({ api, version, go }: { api: Api; version: number; go: (page: "Checks" | "Questions") => void }) {
  const [line, setLine] = useState<Line | null>(null);
  useEffect(() => {
    let live = true;
    Promise.allSettled([api<Checks>("checks"), api<Questions>("questions")]).then(([checks, questions]) => {
      if (!live) return;
      const found = checks.status === "fulfilled" ? checks.value : null;
      const problems = found ? found.design.filter((item) => item.severity === "error").length + found.errors.length : 0;
      const failed = questions.status === "fulfilled" ? questions.value.questions.find((item) => !item.passed) : undefined;
      const asked = questions.status === "fulfilled" ? questions.value.questions.length : 0;
      if (!found || found.record_error) setLine({ text: "The checks could not finish.", page: "Checks" });
      else if (problems) setLine({ text: `The checks found ${problems} ${problems === 1 ? "error" : "errors"}.`, page: "Checks" });
      else if (questions.status === "rejected") setLine({ text: "The questions could not run.", page: "Questions" });
      else if (failed) setLine({ text: `Failing question: ${failed.question}`, page: "Questions" });
      else setLine({ text: asked ? `Checks pass, and so do all ${asked} questions.` : "Checks pass." });
    });
    return () => {
      live = false;
    };
  }, [api, version]);

  if (!line) return null;
  return line.page ? (
    <p className="status fail" role="status">
      {line.text}{" "}
      <button className="text-button" onClick={() => go(line.page!)} type="button">
        Open {line.page}
      </button>
    </p>
  ) : (
    <p className="badge pass" role="status" title={line.text}>
      <Icon name="check" size={12} />
      Passing<span className="sr-only">. {line.text}</span>
    </p>
  );
}
