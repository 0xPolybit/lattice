import { useState } from "react";
import { Button } from "../vendor/affectui/button-clean";
import demo from "./data/shop-demo.json";

export default function ShopDemo() {
  const [changed, setChanged] = useState(false);
  const result = changed ? demo.changed : demo.original;
  const failures = result.questions.filter((line) => line.startsWith("FAIL")).length;

  return (
    <section aria-labelledby="demo-title" className="workflow-section" id="demo">
      <div className="section-wrap mx-auto grid w-full max-w-[1440px] gap-10 px-5 py-20 sm:px-8 md:grid-cols-2 md:py-28 lg:px-12">
        <div className="section-intro">
          <h2 id="demo-title">Catch a wrong answer before it ships.</h2>
          <p>
            Order <code>ord-101</code> has already shipped. Mark it pending to see what happens
            when a valid status gives the shop the wrong answer.
          </p>
          <Button onClick={() => setChanged(!changed)} variant="primary">
            {changed ? "Restore shipped status" : "Mark shipped order as pending"}
          </Button>
          <p className="demo-note">Interactive replay of the real CLI on the shop fixture.</p>
        </div>
        <div aria-live="polite" aria-atomic="true" className="demo-result">
          <div><code>lattice check-data</code><p>{result.validation}</p></div>
          <div>
            <code>lattice test</code>
            <p className={failures ? "demo-fail" : undefined}>
              {failures ? `${failures} of ${result.questions.length} questions failed` : `All ${result.questions.length} questions passed`}
            </p>
          </div>
          <div>
            <h3>Which orders are still waiting for payment?</h3>
            <p>Expected <code>{demo.original.pending.join(", ")}</code></p>
            <p>Found <code>{result.pending.join(", ")}</code></p>
            {changed && <p className="demo-fail">Unexpected order <code>ord-101</code></p>}
          </div>
        </div>
      </div>
    </section>
  );
}
