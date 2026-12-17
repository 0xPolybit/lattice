# Shop developer walkthrough

Run this with at least three developers who have not worked on Lattice. Give each a clean checkout and the same task prompt. Record their Rust and Python toolchain availability before starting. Count time spent installing prerequisites separately so the results show where setup time goes.

## Task prompt

Install Lattice from the repository. Using the shop example with the borrowed Product and Offer terms, import the sample products and offers and confirm that the records pass validation. Export the ontology and prove that another tool can read it. Finally, demonstrate an optional field addition that passes compatibility checks and a minimum price change that fails. Find the relevant instructions starting from the repository README.

## What to record

| Participant | OS and toolchains | Setup minutes | Task minutes | Steps completed without help | First obstacle | Help given |
| --- | --- | --- | --- | --- | --- | --- |
| | | | | | | |

Start task timing when the participant opens the README. Stop after the last requested check or at a 45-minute cap. Record failed commands and the page that helped them recover. Ask which step was hardest after they finish. Record failures and incomplete attempts alongside successes. Keep personal information out of the notes.

The automated reference run is the [shop interoperability example](../examples/shop-interoperability/README.md). It checks behavior in CI. Independent walkthroughs supply the usability evidence and remain uncollected.
