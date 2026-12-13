# Decision log and design space

Two report-only aids for explaining a design. Neither feeds the sizing, and neither needs a feasible design point for the log itself.

## Decision log

Add one `[[decision]]` table per decision (see [project file](../reference/project-file.md)):

```toml
[[decision]]
date = "2026-02-03"
title = "Engine type (revised)"
choice = "Single piston engine with a constant-speed propeller"
alternatives = ["Fixed-pitch propeller", "Single turboprop"]
rationale = "Keeps eta_p near 0.8 across climb and cruise."
status = "decided"          # open, decided or superseded
affects = ["propulsion", "mission"]
```

The file is validated when it loads: the date must be a real calendar date written as a quoted `YYYY-MM-DD` string, the title must not be empty, the choice may be empty only while the status is `open`, `affects` must name top-level project tables, and the same date and title cannot appear twice. A mistake stops `acd check` and `acd run` with a message naming the entry.

The log is listed newest first (entries on the same date: the later one in the file first) by `acd decisions examples/decisions_light.toml` (`--status open` filters, `--json` writes it out), as the last five entries in the `acd run` output, as a "Decision log" section of the HTML report and as `decisions.csv`. Use `superseded` rather than deleting an old entry, so the record shows what changed and why.

## Design-space summary

`acd run <file> --pareto w0,thrust` also summarises the explored design space, from the same feasible candidates as the Pareto front (every feasible cell of the `[sweep]` grid plus the constraint boundary, each closed with the weight sizing). It is printed as a "Design space" block and, with `--out`, added to the HTML report.

For each design variable (W/S and the thrust or power loading) it gives the range explored and its value at the optimum of each metric (takeoff weight, empty weight, fuel weight, wing area, installed thrust or power, cost). For each metric it gives the best value and the constraint that is active there. A thrust constraint is active when its requirement is within 0.5 percent of the required loading at that W/S, the same rule that lists the active constraints of the design point; a wing-loading limit (stall, landing) is active when W/S is within 0.5 percent of it. An optimum in the interior of the feasible region reports no active constraint.

## In the app

Both views live on the **Trade study** tab, under the switch **Pareto front / Design space / Decisions** (the `?` next to it opens the help topic).

- **Decisions** is a read-only table, newest first: date, title, choice, a status chip (decided, open, superseded) and the sections each decision affects. Click a title to see the alternatives considered and the rationale in the detail pane. Edit the `[[decision]]` tables in the project file (Editor tab or a text editor); the view updates when the project does.
- **Design space** shows the range explored for each design variable, its value at the optimum of each metric, and for each metric the best value with the constraint active there. It uses the candidates of the same background run as the Pareto front, so there is no extra solve: press **Run trade study** (or tick **live**) first.

:::{figure} /_static/screenshots/ui-decisions-dark.png
:alt: The Decisions view on the Trade study tab
:class: screenshot

The decision log with the detail pane (dark scheme).
:::

:::{figure} /_static/screenshots/ui-design-space-light.png
:alt: The Design space view on the Trade study tab
:class: screenshot

The design-space summary (light scheme).
:::

## Limits

The log is your record: nothing checks that a decision matches the numbers in the project. The summary is only as fine as the `[sweep]` grid, and the best value of a metric is the best candidate on that grid, not a refined optimum. The example log is a PLACEHOLDER.

Example: `examples/decisions_light.toml`.
