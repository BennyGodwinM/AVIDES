# Reports and output files

## The HTML buildup report

`acd run --out DIR` writes `report.html`: a self-contained page (no network, no scripts needed
to read it) with the constraint diagram, the design point, the weight buildup, the mission table
and the constraint margins. `acd-mdo run --out DIR` writes `mdo_report.html`, which adds the active
set with multipliers, the derivative check, the sensitivities and any Pareto or parametric
studies.

:::{figure} /_static/screenshots/report-fighter-full.png
:alt: The complete HTML report for the fighter
:class: screenshot
:name: fig-report-full

`report.html` for the fighter project, full page.
:::

:::{figure} /_static/screenshots/mdo-report-trainer-top.png
:alt: The OpenMDAO report for the turboprop trainer
:class: screenshot

`mdo_report.html` for the turboprop trainer, with the constraint diagram and optimizer
analysis.
:::

## The full engineering design report

`acd run project.toml --full --out DIR` (also `acd report project.toml --full`, `--format full`, or the
"Full engineering design report" box on the Reports tab) writes a conceptual design report in the
style of NASA and AIAA design studies. Four files come out of one build:

| File | Contents |
|---|---|
| `design_report.html` | Self-contained page with a contents sidebar, numbered sections, SVG figures and print styles |
| `design_report.pdf` | Title page, contents with page numbers, numbered tables and figures, references |
| `design_report.tex` | LaTeX source (pgfplots figures, longtables, bibliography); build with `pdflatex` twice |
| `design_report_data.xlsx` | A contents sheet, one sheet per table and one per figure series |

Sections: executive summary, introduction and nomenclature, requirements and concept of operations
(requirement list, compliance matrix, traceability matrix), mission profiles, configuration selection
(every arrangement re-solved against the same requirements), constraint analysis (all textbook methods
overlaid and one derivation table per requirement), sizing and weight closure with iteration history,
aerodynamics, propulsion, weights and loading, stability, performance (speeds, climb, ceilings,
Ps map, envelope, payload-range), structures and loads, geometry, subsystems, cost, optimisation and
Pareto front, sensitivities and Monte Carlo uncertainty, risk register, verification, references, and
appendices with every input, an atmosphere table and the assumptions. Every value carries a unit and a
source or method. Symbols follow aerospace convention (subscripted coefficients such as C_D0 (C with subscript D0), Greek letters for angles and ratios) from one table in `acd_core::symbols`, with a nomenclature table at the front. Add `--pareto w0,cost` to use your own trade-study objectives.

Sections for modules that are still being built (OML three-view, loads, rotorcraft, compliance,
review packages, CFD polars) show a dashed "pending module" note and fill in when the data exists.
The LaTeX file needs a TeX installation (TeX Live or MiKTeX) with `pgfplots`; the HTML, PDF and Excel
files do not.

## Data files

| File | Contents | Use it for |
|---|---|---|
| `solution.json` | Everything from the Rust engine: curve, surface, design point, per-constraint margins | Your own scripts and plots |
| `curve.csv` | Wing loading, required loading, driving constraint, objective along the envelope | Plotting the diagram in Excel or Python |
| `surface.csv` | The objective over the (W/S, loading) grid | 3D plots; empty where infeasible |
| `mdo.json` | Everything from the optimizer, including every sensitivity | Programmatic post-processing |
| `mdo_constraints.csv` | Each constraint: value, active flag, multiplier, margin | Tables in reports |
| `mdo_sensitivities.csv` | Each input: derivative and elasticity | Tornado charts |
| `mdo_pareto.csv`, `mdo_parametric.csv` | The study results | Trade plots |

All values in the files are **SI** regardless of the display units; see [Units](../reference/units.md).

## PDF and Excel reports

```console
$ acd run examples/fighter.toml --format all --pareto w0,thrust --out report
```

`--format` takes `pdf`, `xlsx`, `html`, `json`, `csv` or `all`. In the app, use the **Reports** tab.

| File | Contents |
|---|---|
| `design_summary.pdf` | One page: headline numbers, the constraint diagram, design point, weight buildup bar, mission table, constraint margins |
| `design_buildup.pdf` | The full buildup (5 pages for the fighter): weight table, weight surface over the design space, mission with weight at the end of each segment, margins, the model inputs and, with `--pareto`, the trade study |
| `report.xlsx` | Workbook with sheets *Inputs*, *Constraint curves*, *Design point*, *Weight buildup*, *Mission*, *Surface grid* and (with `--pareto`) *Pareto* |

:::{figure} /_static/screenshots/report-pdf-summary-1.png
:alt: The one-page PDF design summary
:class: screenshot

`design_summary.pdf`: everything about the design point on one page.
:::

:::{figure} /_static/screenshots/report-pdf-buildup-2.png
:alt: A page of the full PDF buildup report
:class: screenshot

A page of `design_buildup.pdf`: the weight table, the objective over the design space with the constraint boundary, the mission and the margins.
:::

LaTeX and Markdown output of the *project's own* reports are {bdg-warning}`planned`; this manual's LaTeX sources are on the [downloads page](../downloads.md).

## Plot your own figures

Everything in the plots in this guide was made from these output files with a short Python
script ([`docs/tools/make_figures.py`](https://github.com/BennyGodwinM/Constraint-Optimization/blob/main/docs/tools/make_figures.py)).
For example, to redraw the envelope in Python:

```python
import json
import matplotlib.pyplot as plt

s = json.load(open("out/solution.json"))
ws = [c["ws"] for c in s["curve"]]            # N/m^2
req = [c["required"] for c in s["curve"]]     # T/W (None where infeasible)
plt.plot(ws, [r if r is not None else float("nan") for r in req])
d = s["design"]
plt.plot([d["ws"]], [d["loading"]], "o")
plt.show()
```
