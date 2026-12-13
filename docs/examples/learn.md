# Learn: worked textbook examples and tutorial

The **Learn** tab of the desktop app, and `acd learn` on the command line, bundle worked examples
from the textbooks the methods come from. Each example gives the book, chapter and pages, the
inputs the book starts from, the answer the book prints, what to look at in the app, and a
**check** that compares our solver with the published number. The comparison is computed every
time you look at it, so it cannot go stale.

## In the app

Open the **Learn** tab. Press **Open in app** on an example to load its project into the session
and jump to the Diagram tab. The check table shows our value, the book's value, the relative error
and the tolerance, which is set by how many digits the book prints.

The guided tutorial has six steps: your first constraint diagram, adding a constraint, reading the
design point, switching method overlays, running the optimizer and exporting a report. Each step
shows a short explanation, a button to jump to the right tab, and a hint for when it is done.
Press **Done, next** to move on. Your progress is kept in `learn_progress` in the per-user
configuration folder (the same folder as the first-run tour marker; `ACD_CONFIG_DIR` overrides it).

## On the command line

```text
acd learn                          # list the examples
acd learn mattingly-aaf-turn-09    # write mattingly-aaf-turn-09.toml and print the comparison
acd learn sadraey-4-4-stall --out stall.toml
```

The command exits with an error when a check falls outside its tolerance.

## Bundled examples

| id | Book | Reference |
| --- | --- | --- |
| `mattingly-aaf-supercruise` | Mattingly, Heiser and Pratt, *Aircraft Engine Design* 2e | Ch. 2, Sec. 2.4.1, p. 51 |
| `mattingly-aaf-turn-09` | same | Ch. 2, combat turn 2, p. 52 |
| `mattingly-aaf-turn-16` | same | Ch. 2, combat turn 1, p. 51 |
| `sadraey-4-4-stall` | Sadraey, *Aircraft Design: A Systems Engineering Approach* | Ch. 4, Example 4.4, Eq. 4.31 |

The entries live in `data/learning/` (one `<id>.toml` entry and one `<id>.project.toml` project
each) and are embedded in the program. To add an example, add the two files, list them in
`crates/acd-core/src/learn.rs`, and the test `every_example_loads_solves_and_matches_its_book_within_tolerance`
covers it.
