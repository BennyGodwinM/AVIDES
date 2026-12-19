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

There are seven guided tutorials at the top of the tab; the last three open their own project when you press **Start tutorial** (and **Reload project** reopens it) and build a novel configuration step by step: see [Tutorials: novel configurations](../tutorials/index.md). Each step shows a short explanation, a
button to jump to the right tab, and a hint for when it is done. Press **Done, next** to move on.

| Tutorial | Steps | Where it takes you |
| --- | --- | --- |
| Your first design | six: first constraint diagram, adding a constraint, reading the design point, method overlays, the optimizer, exporting a report | Diagram, Editor, Overview, OpenMDAO, Reports |
| Reading the compliance matrix | four: open an example, find a FAIL and a sizing row, use the filter chips, click a row to scroll to its constraint | Requirements (Compliance view), Editor |
| Using the design assistant | four: the Explain this design panel, the cost of each requirement, what moves the design point, trying the best lever | Diagram, Editor |
| Compare textbook methods | four: pick Raymer, overlay Nicolai and Torenbeek, find where they disagree, compare the design point per method | Diagram, Overview |

Your progress is kept in `learn_progress` in the per-user configuration folder (the same folder as
the first-run tour marker; `ACD_CONFIG_DIR` overrides it): one line per tutorial, each a list of
finished step numbers. Files from before the extra tutorials still load. **Reset progress** clears
one tutorial.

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
| `roskam-3-1-1-stall` | Roskam, *Airplane Design Part I* | Ch. 3, Example 3.1.1, p. 92 |
| `roskam-3-7-2-far23-landing` | same | Ch. 3, Sec. 3.7 FAR 23 landing, pp. 171-172 |
| `roskam-3-3-6-navy-landing` | same | Ch. 3, Sec. 3.3 military landing, pp. 115-116 |
| `roskam-3-6-5-jet-vmax` | same | Ch. 3, Example 3.6.5, p. 168 (installed T/W, 4 points) |
| `nicolai-6-5-best-ws-accel` | Nicolai and Carichner, *Aircraft Design* Vol. 1 | Ch. 6, Example 6.5, p. 161 (best W/S for Ps, n = 1) |
| `nicolai-6-6-best-ws-combat` | same | Ch. 6, Example 6.6, p. 162 (n = 5; book prints 27, Eq. 6.8 gives 25.4, so tolerance 7 %) |
| `nicolai-5-1-cruise-fraction` | same | Ch. 5, Example 5.1, pp. 134-138 (cruise Breguet fraction) |
| `raymer-asw-box-3-1` | Raymer, *Aircraft Design* 6e | Ch. 3, Box 3.1, p. 46 (three segment fractions) |

The entries live in `data/learning/` (one `<id>.toml` entry and one `<id>.project.toml` project
each) and are embedded in the program. To add an example, add the two files, list them in
`crates/acd-core/src/learn.rs`, and the test `every_example_loads_solves_and_matches_its_book_within_tolerance`
covers it.

Check kinds: `required_loading` (optionally `installed = true` to apply the engine lapse),
`max_wing_loading`, `best_wing_loading` (W/S at the minimum of a constraint curve) and
`mission_fraction` (one named Breguet segment flown alone at beta = 1, or the whole mission).

Not included: the full takeoff-weight iterations of Raymer Box 3.1 (W0 = 56 702 lb), Nicolai
Example 5.1 and Roskam Chapter 2. They need the mission and empty-weight iteration with book-specific
adjustments (stores drops, a fixed-weight combat burn), which are validated in `crates/acd-validation`
rather than as single project files. Raymer's Chapter 5 has no worked numeric example to check.
