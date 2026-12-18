# Shop developer walkthrough

Run this with at least three developers who have not worked on Lattice. Give each a clean checkout and the same task prompt. Record their Rust and Python toolchain availability before starting. Count time spent installing prerequisites separately so the results show where setup time goes.

## Task prompt

Install Lattice from the repository. Using the shop example with the borrowed Product and Offer terms, import the sample products and offers and confirm that the records pass validation. Export the ontology and prove that another tool can read it. Finally, demonstrate an optional field addition that passes compatibility checks and a minimum price change that fails. Find the relevant instructions starting from the repository README.

## What to record

| Participant | OS and toolchains | Setup minutes | Task minutes | Steps completed without help | First obstacle | Help given |
| --- | --- | --- | --- | --- | --- | --- |
| | | | | | | |

Start task timing when the participant opens the README. Stop after the last requested check or at a 45-minute cap. Record failed commands and the page that helped them recover. Ask which step was hardest after they finish. Record failures and incomplete attempts alongside successes. Keep personal information out of the notes.

The [shop interoperability example](../examples/shop-interoperability/README.md) runs in CI.

## AI proxy results

Three OpenCode free-tier models independently followed the walkthrough on Windows with Rust 1.95 and Python 3.14.6. They built the in-checkout CLI instead of running the global install command. All three imported and validated the fixtures, read the OWL export with RDFLib 7.6.0, and reproduced both compatibility outcomes.

| Model | Reported agent elapsed including setup | First obstacle |
| --- | --- | --- |
| DeepSeek V4.1 Flash 1214 Free | About 4 min 20 s | The main quick start points to a different shop example, and the Turtle export lacked a direct RDFLib command. |
| Hy4 Flash Free | About 8 min | An older installed CLI rejected the checked-in lock format. A build from the checkout passed. |
| MiMo V2.6 Flash Free | About 4 min | The guide described the compatibility outcomes without giving the edits or commands. |

These are AI proxy runs with a preconfigured toolchain. Their elapsed times and estimates do not measure human usability or a fresh toolchain install. The example now links directly from the quick start, shows the RDFLib and diff commands, and explains how to replace a stale CLI. Hy4 also found that OWL mapping IRIs picked up a duplicate namespace. The export and CI check now cover those mappings.
