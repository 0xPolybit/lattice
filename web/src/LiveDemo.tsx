import NumberFlow from "@number-flow/react";
import { useMemo, useState } from "react";
import { Button } from "./components/ui/button";
import snapshots from "./data/shop-demo.json";
import { demoApi, type Snapshot } from "./demoApi";
import App from "./explorer/App";
import "./explorer/explorer.css";

export default function LiveDemo() {
  const [changed, setChanged] = useState(false);
  const snapshot = (changed ? snapshots.changed : snapshots.original) as unknown as Snapshot;
  const api = useMemo(() => demoApi(snapshot), [snapshot]);
  const questions = snapshot.questions.questions;
  const failed = questions.filter((question) => !question.passed).length;

  return (
    <>
      <div className="demo-bar">
        <p>
          Change one status and watch a correct answer turn wrong. Order <code>ord-101</code> has shipped: mark it pending,
          and the data stays valid.
        </p>
        <Button onClick={() => setChanged(!changed)} size="sm">
          {changed ? "Restore shipped status" : "Mark shipped order as pending"}
        </Button>
        <p aria-live="polite" className={failed ? "fail" : "pass"}>
          <NumberFlow value={questions.length - failed} /> of {questions.length} questions passed
        </p>
      </div>
      {/* Scrolling must move the page, so only ctrl+wheel and pinch reach the graph's zoom. */}
      <div className="live-demo" onWheelCapture={(event) => event.ctrlKey || event.stopPropagation()}>
        {/* A new key starts the explorer afresh, on the page that shows what changed. */}
        <App api={api} embedded key={String(changed)} start={changed ? "Questions" : "Explorer"} />
      </div>
    </>
  );
}
