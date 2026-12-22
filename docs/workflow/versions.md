# Versions and comparison

Design work is a sequence of "what if" steps. The **Versions** tab (and the `acd snapshot` and
`acd diff` commands) keep every step you want to keep, and answer three questions about any two
of them: *what did I change*, *what happened to the result*, and *which change caused it*.

:::{figure} /_static/screenshots/ui-versions-results.png
:alt: The Versions tab comparing two versions of the fighter
:class: screenshot
:name: fig-versions-results

The Versions tab. The timeline on the left shows the history with its branch; the right side compares
version A with version B. Bars are centred on zero and saturate at 50 %; green is an improvement, red a penalty.
:::

## Snapshots

A snapshot is a named copy of the project file together with the result it produced. Snapshots live in a folder
named after the project, next to it: `fighter.toml` keeps its history in `fighter.acd-snapshots/`. Each
snapshot is one small JSON file holding

- the project text exactly as saved (comments and layout included),
- a name, a free-text note, tags and a time stamp,
- the **parent** it descended from, which makes the history a tree, and
- a summary of the result (design point, masses, per-constraint margins, driving constraints, method).

Because the result is stored, comparing two snapshots needs no solve. **Re-solve** (or `acd snapshot resolve`) refreshes
the stored result after the models change, and `acd diff --resolve` re-solves both sides on the spot.

Saving after you restored an older version starts a **branch**: the new snapshot's parent is the one you restored, and
the timeline draws it in its own lane. Tags name one snapshot at a time, like git tags, and a tag, a name, an id
(`s0003`) or `latest` / `head` all identify a snapshot on the command line.

A project that has never been saved to a file keeps its history in the per-user config folder (`unsaved.acd-snapshots`)
until you give it a path.

In the browser version there are no files, so the snapshots are kept in the browser's local storage for that site
(`avides.versions`). They survive closing the tab but belong to that browser profile; clearing the site's data deletes
them, so export the project file if the history matters.

### Automatic snapshots

Before the app replaces many inputs at once it keeps your current state as an *automatic* snapshot, badged `auto` in the
timeline: before a restore, before a requirements set is imported in the editor, and before a CFD polar is applied to the project. An automatic snapshot is skipped when the
project equals the latest snapshot, and only the newest 30 are kept (named and tagged ones are never pruned).

## Baselines

A **baseline** is a snapshot for a review gate (SRR, SFR, PDR, CDR, or your own text on the command line) that the app
and `acd` will not change: renaming, editing the note, re-solving and deleting are all refused. To correct one, save a
new baseline. In the app, pick the gate under **Save a version** and press **Save baseline**.

Each baseline stores its result, a SHA-256 of its content and the hash of the baseline before it. Click one to see
whether it still verifies, or run `acd snapshot verify project.toml`. This detects a file edited by hand. It is not a
signature, so someone who rewrites the files and recomputes every hash is not detected.

The **Baseline history** view plots takeoff mass, empty mass, cruise range and cost per aircraft across the baselines,
with the margin to each target. Set targets on the Editor's Project card, or in the project file:

```toml
[targets]
max_takeoff_mass = "4600 kg"
max_empty_mass = "2100 kg"
min_range = "700 km"
max_unit_cost = 12000000      # USD, compared with the Raymer DAPCA IV estimate
```

A positive margin means the target is met. Each baseline is judged against the targets it was saved with.

The **Baseline difference report** (Reports tab, or `acd snapshot report project.toml SRR PDR`) is a Markdown file with
both hashes and their check, the changed inputs, the changed results, the targets and each constraint's status in both,
under the project's [marking](../reference/outputs.md) banner.

```text
acd snapshot baseline fighter.toml --name SRR --gate SRR
acd snapshot verify fighter.toml
acd snapshot report fighter.toml SRR PDR --out difference.md
```

## The Versions tab

| Control | Effect |
|---|---|
| **Save baseline** | Save a locked snapshot for the gate picked beside it |
| **Save snapshot** | Save the working copy with the name and note typed above (a default name `v3` is used when empty) |
| **Ctrl+Shift+S** | Quick snapshot from any tab |
| **A** and **B** chips | Choose what to compare. The *Working copy* row stands for your unsaved current inputs |
| Click a version | Show its note and actions: **Restore…**, **Edit** (rename, note, tags), **Re-solve**, **Delete…** |
| **swap** | Exchange A and B |

**Restore** replaces the working copy with the version after a confirmation. Your current inputs are first kept as an
automatic snapshot, and the file on disk changes only when you save.

### Results

The headline shows how the objective moved. The table lists every sizing output for A and B with the change and the
percentage, and a bar centred on zero. **Constraint margins** shows how much headroom each requirement has at the design
point (0 % means it sets the design); a change of *driving constraint* is called out in words. When the project has a
component weight buildup, the component masses that moved are listed too.

### Diagram overlay

Both constraint diagrams on one plot. Each constraint keeps its colour; A is dashed and B solid. The arrow joins the two
design points, so you see how the optimum moved relative to the constraints.

:::{figure} /_static/screenshots/ui-versions-diagram.png
:alt: Overlaid constraint diagrams of two versions
:class: screenshot

A shorter takeoff roll (dashed A, solid B): the takeoff constraint moves and the design point slides along the envelope.
:::

### Inputs changed

Every field that differs, grouped by section, amber for changed, green for added, red for removed. Constraints that were
added, removed, enabled, disabled or edited are listed on top. Values are shown in the project's unit system.

The comparison is by **value**, not text: comments, key order, number formatting, and the unit a value was written in
(`5000 ft` or `1524`) are ignored, and constraints are matched by *name*, so reordering them is not a change. A renamed
constraint shows as one removed and one added.

:::{figure} /_static/screenshots/ui-versions-inputs.png
:alt: Field-level diff of two versions
:class: screenshot

The field diff of two versions.
:::

### What caused it

A result moves because inputs moved, but not all inputs matter equally, and they interact. The attribution replays each
changed input **on its own**:

$$
s_i = \tfrac12\big[f(A + c_i) - f(A)\big] + \tfrac12\big[f(B) - f(B - c_i)\big],
\qquad
r = f(B) - f(A) - \sum_i s_i
$$

where $f$ is the solved result (objective, fuel, wing loading, ...), $c_i$ is one change, $f(A + c_i)$ applies it to A
alone and $f(B - c_i)$ undoes it from B. Averaging the forward and backward estimates cancels the first-order
interaction. With two changes the split is exact; with more, the leftover $r$ is reported as **interaction between
inputs** rather than hidden, so the shares and the residual always add up to the total change. A large residual
means no single input explains the change. A share marked *infeasible* means that input alone breaks the design.

With more than 24 changed inputs the replays are merged by constraint (or by section) to keep the number of solves small.

:::{figure} /_static/screenshots/ui-versions-causes.png
:alt: Attribution waterfall
:class: screenshot

The waterfall runs from the objective of A to the objective of B; each bar is one input's share.
:::

## Command line

```{literalinclude} /_generated/cli/acd-snapshot-help.txt
:language: text
```

```text
acd snapshot save fighter.toml --name baseline --note "as delivered" --tag ref
acd snapshot list fighter.toml
acd snapshot restore fighter.toml baseline
```

`restore` writes the snapshot back over the file; unsaved changes in the file are kept as an automatic snapshot first.

```{literalinclude} /_generated/cli/acd-diff-help.txt
:language: text
```

Either side is a project file or `project.toml@snapshot`; with one argument a snapshot is compared with its current file.
`--markdown` writes a report-ready document (headings and tables, reused by the report writers), `--json` the full
structured comparison (with `--why`, the attribution), and `--why` adds the attribution to the text and Markdown output.

```{literalinclude} /_generated/short/diff-example.txt
:language: text
```

The last block is a real run: payload, drag and engine changes between two versions of the fighter. The three inputs
explain +495.5 kg, and the interaction between them is -0.6 kg.

## Tips

- Save a snapshot before a big change, name it for the *idea* ("short field", "clean-up drag") and keep a note on why.
- Tag the versions you would show someone (`--tag ref`, or the **Edit** dialog); a tag finds one snapshot.
- Compare a branch against its parent to see exactly what that experiment cost or bought.
- Snapshots are separate from undo: undo is per session, snapshots persist.

## Edit history

Besides snapshots, every project keeps an automatic **edit history**. Each time you pause after
changing the design, the app records one entry: when, who (your name from Settings > General), what
changed with the old and new values, and an optional reason you can type in the **Why** box.
The history sits at the top of the Versions tab and is stored inside the `.avides` file as
`[[history]]` entries, so it survives saving, closing and reopening, and travels with the file
(including through cloud sync).

**Restore to before this** puts the project back exactly as it was before that edit. Later edits stay
listed, and the restore itself is recorded as a new entry, so nothing is lost. The history is not
part of the design: comparing two versions ignores it, and the last 400 entries are kept.

## Versions travel with the file

Saved versions (named snapshots, plus the 10 newest automatic ones) are also written into the
`.avides` file as `[[snapshots]]`. Copy the file to another computer, send it to a colleague or sync
it, and the versions come with it: opening the file adds any version the local version folder does not
have yet.
