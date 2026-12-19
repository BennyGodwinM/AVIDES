# Reports and output files

## Design review packages (PDR and CDR)

`acd review --pdr project.toml --out DIR` (or `--cdr`) assembles a review package from the
project and its solution: `review.md`, `review.html` (diagram inlined), `review.pdf`,
`constraint_diagram.svg`, `requirements_trace.csv` and `design_buildup.pdf`. The sections follow
the public NASA PDR template (NID 7120.99) and the AFSC technical-review outcomes for PDR and CDR:
review purpose, system overview, mission, requirements traceability, constraint diagram, sizing
results, mass buildup, trade study (when present), a generated risk and open-item list, entry
criteria and success or exit criteria, action items and sign-off.

Add `--class fighter` (any id from `acd classes`) to trace that requirements-library class to the
project's constraints; unmatched requirements become open items. The checklist marks an item
`[x]` only where the project data supports it, `[ ]` where the data shows a gap, and `[?]` where
a person must decide. Interfaces, sponsor agreement, owners and dates are bracketed
placeholders. The Report tab has "Write PDR package" and "Write CDR package" buttons (no class
trace there). The output has no timestamp, so it is identical for identical input.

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
**Write full design report** button at the top of the Reports tab; the browser version has download buttons for the PDF and HTML) writes a conceptual design report in the
style of NASA and AIAA design studies. Four files come out of one build:

| File | Contents |
|---|---|
| `design_report.html` | Self-contained page with a contents sidebar, numbered sections, SVG figures and print styles |
| `design_report.pdf` | Title page, contents with page numbers, numbered tables and figures, references. Tables align numbers on the decimal point; charts use the same colour-blind-safe palette as the app. The geometry section draws the sized outer mold line: top, side and front views, airfoil sections, span and fuselage distributions, the area-rule plot and the CG envelope. Bar charts show the mass, drag, fuel-burn and cost breakdowns, and a plot shows the weight-closure convergence. The aerodynamics section adds a vortex-lattice analysis of the sized surfaces and panel-method section polars, and the optimisation section shows the native optimiser's convergence, design variables, constraint margins and sensitivities |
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

**Units.** `--units imperial` (or `units = "imperial"` in the project) puts every computed value, table
column header, figure axis and unit column of the full report in ft, kt, lb, lbf, psf, ft/min, nmi and
slug/ft3 (propeller power loading in hp/lbf). Where the SI report prints a second column in ft or
ft/min next to the m or m/s one, the Imperial report shows that quantity once. Some text stays SI on
purpose: the nomenclature table (its Unit column is the symbol's SI unit), the "All project inputs"
listing (headed "Value (SI)", it is the raw project data), temperatures in kelvin, the emission
indices per km or per tonne-km, electrical, thermal and noise quantities (W, VA, K, dB), and any
requirement name you typed yourself, such as "Takeoff 1500 m". Specific fuel consumption is printed
as 1/h in both systems, which is numerically the same as lb/(lbf h). The SI output is unchanged.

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
| `design_checks.csv` | Every section check: section, name, value, range, pass/warn/fail ([design checks](design-checks.md)) | Spreadsheet review, CI gating |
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
| `design_buildup.pdf` | The full buildup (5 pages for the fighter): weight table, weight surface over the design space, mission with weight at the end of each segment, margins, the requirements traceability table, the model inputs and, with `--pareto`, the trade study |
| `report.xlsx` | Workbook with sheets *Inputs*, *Constraint curves*, *Design point*, *Weight buildup*, *Mission*, *Requirements*, *Surface grid* and (with `--pareto`) *Pareto* |

### Requirements traceability

The buildup PDF, the HTML report and the *Requirements* sheet of the workbook list every enabled constraint with the requirement it traces to, the source (for example `MIL-STD-3013 3.2.8 (PDF p. 28)` or `FAR 25.121`) and the basis: `spec` (the number is printed in the cited specification), `derived`, `program` (the program sets the value), `regulation` (a regulation is named in the constraint) or `user` (no citation). Constraints written by the requirement presets carry their citation in the name; a constraint you write yourself shows as `user` unless you put the citation in its name, for example `Takeoff 1500 ft (MIL-STD-3013 3.2.8)`.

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

LaTeX source of the full design report is available (`design_report.tex`, above); Markdown output of the project's own reports is {bdg-warning}`planned`; this manual's LaTeX sources are on the [downloads page](../downloads.md).

## Plot your own figures

Everything in the plots in this guide was made from these output files with a short Python
script ([`docs/tools/make_figures.py`](https://github.com/BennyGodwinM/AVIDES/blob/main/docs/tools/make_figures.py)).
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

## Compliance matrix

The PDF buildup, the HTML report and the Excel workbook (sheet "Compliance") carry a
compliance matrix. Each enabled requirement is listed with its source (for example
"MIL-STD-3013 3.2.8 (PDF p. 28)" or "FAR 25.121") and its basis (spec, derived, book,
program, regulation or user). It is checked against the solved design point:

- **Required** is the thrust or power loading the requirement demands at the design wing
  loading, or the wing-loading ceiling in N/m² for stall and landing limits.
- **Provided** is the installed loading, or the design W/S.
- **Margin** is provided over required, minus one. A requirement within 0.5 % of zero margin
  is marked "pass (sizing)": it is one of the requirements that sizes the design.
- **FAIL** appears when a requirement cannot be met at the design point.

In the app the same matrix is the Compliance view of the Requirements tab, with filter chips
(All, Sizing, Fail, or one source) and a "Tightest margin first" toggle. On the command line,
`acd compliance project.toml --sort margin` lists the tightest requirement first.

## Analyses not included

Sections for modules that did not run for a project are no longer shown as inline placeholders. They are listed once, in the closing appendix "Analyses not included in this report", so the body only contains computed results.
