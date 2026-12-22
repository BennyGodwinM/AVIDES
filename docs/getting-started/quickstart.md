# Quickstart

In five minutes you will solve the bundled lightweight-fighter project three ways: with the
command-line solver, with the desktop app, and with the OpenMDAO optimizer. The commands below
assume the release folder is on your `PATH`; from a source checkout, use
`cargo run --release -p acd --` in place of `acd`.

## 1. Solve it from the command line

```console
$ acd run examples/fighter.toml
```

```{literalinclude} /_generated/fighter/run.txt
:language: text
```

Read the output top to bottom:

* **objective**: the minimum takeoff weight found along the envelope of all constraints.
* **W/S** and **T/W**: the wing loading and sea-level static thrust-to-weight ratio of that
  design point. A propeller aircraft prints **P/W** (power-to-weight, W/N) instead.
* **wing area**: the wing area that wing loading implies at that takeoff weight.
* **active**: the constraint that sets the thrust requirement at the design point. Here the
  1,500 ft takeoff run sets the engine size, so a shorter field would need more thrust and a
  longer one less.
* **buildup**: where the takeoff weight goes.

Ask for SI units without editing the file:

```console
$ acd run examples/fighter.toml --units si
```

```{literalinclude} /_generated/fighter/run-si.txt
:language: text
```

## 2. Write the reports

```console
$ acd run examples/fighter.toml --out out
```

This writes four files into `out\`: `report.html` (open it in any browser), `solution.json`,
`curve.csv` (the diagram) and `surface.csv` (the 3D surface). See
[Output files](../reference/outputs.md). Add `--format all` for the PDF summary, the full PDF buildup and an Excel workbook ([Reports](../workflow/reports.md)).

:::{figure} /_static/screenshots/report-fighter-top.png
:alt: The HTML report for the fighter project
:class: screenshot
:name: fig-report-quick

The first screen of `report.html`: constraint diagram, design point and weight buildup.
:::

## 3. Open the desktop app

Double-click `acd-ui.exe`, or run it from a terminal. It opens on the same fighter project, on the Overview tab, with
everything already solved (the start screen offers the **Design a four-seat light aircraft** tutorial). Open the **Diagram** tab and drag the **CLmax takeoff** slider: the takeoff curve moves, the
design point slides, and the buildup updates in a few milliseconds because every re-solve runs
on a background thread.

:::{figure} /_static/screenshots/ui-diagram-clmax-to.png
:alt: The constraint diagram after raising CLmax takeoff to 2.7
:class: screenshot

Raising CLmax (takeoff) from 2.0 to 2.7 pulls the takeoff curve (red) down. The design point
moves to the wing-loading limit set by the stall and landing constraints (the dashed vertical
line).
:::

Switch to the **3D weight surface** and **Buildup** tabs to see the same design from two other
angles. [A tour of the window](tour.md) explains every control.

**Starting your own project.** **Project > New project** asks for a name, the aircraft class and the arrangement.
**Programme and marking** records who it is for and prints your marking on exports, and **Where this class's starting
values come from** says which groups of starting values were read from a source and which are unverified.

## 4. Optimize with OpenMDAO

```console
$ acd-mdo run examples/fighter.toml --out out-mdo
```

```{literalinclude} /_generated/fighter/mdo.txt
:language: text
```

The optimizer finds the same optimum as the Rust engine ("same optimum as the Rust engine") and
adds three things the grid search cannot: the **Lagrange multiplier** (λ) of each active
constraint, a **KKT check** that proves the point is a true optimum, and **top drivers**, the
inputs to which the answer is most sensitive. Here, the mission fuel fractions and the payload
have elasticities near ±1 to ±2: a 1 % change in the start-and-takeoff fuel fraction moves the
optimum takeoff weight by about 2.3 %.

## 5. Make it your own

Copy `examples\fighter.toml`, change a number, and run again. Good first edits:

* Change `distance = "1500 ft"` in the takeoff constraint to `"2500 ft"` and watch the active
  constraint change from takeoff to the specific-excess-power requirement.
* Set `objective = "fuel_weight"` to minimize fuel instead of takeoff weight.
* Raise `cd0` from `0.020` to `0.026` to see the cost of a dirtier configuration.

When you are ready to build a project from a requirements sheet, continue with the
[workflow](../workflow/index.md), or jump to a [short example](../examples/short/index.md).
