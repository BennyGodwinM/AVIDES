# A tour of the window

The desktop app, `acd-ui.exe`, has one window: a **sidebar** on the left (the project and the
inputs you change most often) and **steps** and **tabs** across the top: Requirements, Size, Configuration, Optimize, Shape and Report (plus Analyze and Help), each with its own tabs ( this tour covers the main ones, and the [desktop app reference](../reference/ui.md) lists every tab, including Design studies, Performance, Energy, Vehicle studies and Propulsion). It is built with
[egui](https://github.com/emilk/egui), draws everything itself, and looks the same on every
machine. Anything that changes re-solves the project on a background thread, so the window never
freezes; if you drag a slider faster than the solver can follow, stale results are dropped and
only the newest one is shown. Transitions (tab underline, sidebar, drop-downs, the busy
indicator) are short, about 0.15 s, so the window feels immediate.

:::{figure} /_static/screenshots/ui-overview.png
:alt: The Overview tab: key numbers, a small constraint diagram, the weight buildup and constraint margins
:class: screenshot
:name: fig-window

The window on the **Overview** tab. Sidebar on the left, tabs on top, status bar at the bottom
("solved in 1.2 ms on 4 threads").
:::

Three things are always available:

* **The menu button** (top left) shows or hides the sidebar, which gives the plots the whole window.
* **? Guide** (top right) opens the searchable in-app guide: every equation, symbol and pitfall,
  with an optional **Quick tour** of five steps. Small **?** marks next to controls open the matching topic.
  See [In-app help](#in-app-help) below.
* **The moon icon** switches between the dark and the light theme and remembers your choice.

## The sidebar

**Project.** The name of the loaded project; **Reset** (reloads the bundled fighter); a path box
with **Load** (type or paste the path of a `.toml` project) and **Save** (writes the project as
currently set, back to its own file or to the path in the box); and **New from class**, a
drop-down of the aircraft-class presets (fighter, trainer, transport, bomber, patrol, tactical,
MALE and HALE UAS, light). Picking one replaces the project with that preset; see
[Aircraft-class presets](../requirements-library.md).

:::{figure} /_static/screenshots/ui-class-menu.png
:alt: The New from class drop-down open
:class: screenshot

**New from class** lists the presets. Every value they load is an editable starting point.
:::

**Setup.** The choices that change *how* the project is evaluated:

* **Units**: *SI* or *Imperial*. Display only; the project file and the engine work in SI. Axis
  labels, slider labels and tables follow. See [Units](../reference/units.md).
* **Minimize**: takeoff weight, empty weight or fuel weight. The design point moves to the
  minimum of the chosen objective along the same envelope.
* **Method**: the constraint formulation used for the main curves: Mattingly, Torenbeek or
  Loftin / Scholz. **Overlay methods on the diagram** draws any combination of them at once.
  See [Methods and perspectives](../theory/methods.md).
* **Layout** and **Lift system**: conventional, canard, tandem wing, flying wing, blended wing
  body, twin boom; and none, STOL, lift plus cruise, tiltrotor, vectored thrust. See
  [Layouts and lift systems](../theory/layouts.md).
* **Weight model**: the simple fractions model, Raymer or Roskam statistical empty weight, and
  their custom variants (with a class picker for the book tables). See
  [Weight models](../theory/weights.md).

:::{figure} /_static/screenshots/ui-objective-menu.png
:alt: The Minimize drop-down open
:class: screenshot

The **Minimize** drop-down. Wing area and installed thrust are also objectives in the
**Trade study** and **OpenMDAO** tabs.
:::

:::{figure} /_static/screenshots/ui-diagram-si.png
:alt: The same diagram in SI units
:class: screenshot

The fighter again with *Units* set to SI: wing loading in N/m² and the payload slider in kg.
:::

**Aerodynamics.** Sliders for **CD0**, **K1**, and **CLmax** clean, takeoff and landing.
**Weights.** **payload**, **fixed fraction**, **wing kg/m²** and **engine T/W** (W/N for propeller
aircraft). Each value box beside a slider accepts typed numbers, and sliders **never clamp**: a
value outside the slider's travel, such as a turboprop's `engine_specific = 450`, is kept as is.
Everything else in the project (constraints, mission, lapse model, layout numbers) is edited on
the **Editor** tab.

(tab-overview)=
## Tab: Overview

The dashboard. Seven key numbers (minimum takeoff weight, wing loading, T/W, wing area, installed
thrust, cruise L/D, spare margin), each with its change since the last edit, a small copy of the
constraint diagram and of the weight buildup, and the constraint margins. The headline names the
**driving constraint**, the one that sets the design point, and a **spare margin** says how much the
next constraint has to spare. Click a card's *open* link to jump to its tab.

Most tabs below are listed only with the **Advanced** switch at the right of the step bar on; see
[the step bar](../reference/ui.md#the-design-pipeline).

(tab-mission)=
## Tab: Mission

The first screen of a new project. **Mission** holds the payload and crew, range, cruise speed or Mach, cruise
altitude, reserve and any hover or combat time. **Performance it must meet** lists every requirement of the
project with its speed, distance or rate and the altitude, and a box to leave it out. Payload and range are
marked *needed* until you set them; values marked *typical* are the class's starting values. Extra mission legs
and FAR or MIL requirement sets are added in the Editor.

(tab-editor)=
## Tab: Editor

:::{figure} /_static/screenshots/ui-editor.png
:alt: The Editor tab with the aerodynamics section and the presets column
:class: screenshot

The **Editor**: every input of the project in collapsible sections, with presets and a change list on the right.
:::

The full project, section by section (project, aerodynamics, propulsion, masses, mission,
constraints, sweep, layout, weights), with unit-aware fields, inline validation ("valid" or the
reason an edit is rejected) and **?** help on every field. An invalid edit stays visible in the editor and
is passed on to the solver as soon as it is valid again. **Undo**, **Redo** (Ctrl+Z, Ctrl+Y) and
**Revert to preset** step through your edits. The right-hand column holds the **Presets**: pick a built-in
preset, **save the current project as your own preset** (name and description; stored in the
`acd/presets` folder of your user configuration), import or export a `.toml` file, and a live
**Changes** list showing what differs from the loaded project, in SI. See
[Editing and creating presets](../workflow/presets.md).

(tab-constraint-diagram)=
## Tab: Diagram

:::{figure} /_static/screenshots/ui-diagram.png
:alt: The constraint diagram tab
:class: screenshot

The **Diagram** tab for the lightweight fighter.
:::

Wing loading W/S on the horizontal axis; required T/W (or P/W) on the vertical axis.

* Each **coloured line** is one thrust-type constraint (cruise, turn, climb, specific excess
  power, ceiling, takeoff). The aircraft must sit **above** every line.
* The **thick green line**, "feasible above", is the envelope: the highest requirement at each
  wing loading.
* **Dashed vertical lines** are wing-loading ceilings from stall and landing constraints. The
  aircraft must sit to the **left** of them.
* The **yellow dot** is the design point: the minimum of the objective along the envelope.
* Hover for coordinates, drag to pan, scroll to zoom, double-click to reset the view; click an
  entry in the legend to hide a line.

With **Overlay methods** ticked, each method draws its own family of curves and envelope in a
distinct colour on the same axes, so you can see where the textbooks agree and where they do not.

:::{figure} /_static/screenshots/ui-methods-overlay.png
:alt: The diagram with Torenbeek and Loftin / Scholz overlays
:class: screenshot

Torenbeek and Loftin / Scholz overlaid on the Mattingly diagram. Cruise, turn, climb and Ps
curves are the master equation in every method; takeoff and landing differ.
:::

(tab-3d-weight-surface)=
## Tab: 3D surface

:::{figure} /_static/screenshots/ui-surface-rotated.png
:alt: The 3D surface of takeoff weight over wing loading and thrust-to-weight, rotated
:class: screenshot
:name: fig-surface-tour

The surface after dragging to rotate. The white curve is the constraint envelope draped on the
surface; the dot is the minimum.
:::

The height of the surface is the chosen objective at every combination of wing loading and thrust
loading. Only the **feasible region** is drawn. The envelope from the 2D diagram appears as the
white curve along the lower edge, because adding more thrust than required only adds weight. The
dot marks the minimum, with its value. Drag to rotate, scroll to zoom, and **click a point** to pick
it: the label then shows that design's wing loading, thrust loading and weight, so you can read off
how much a non-optimal choice costs.

(tab-buildup)=
## Tab: Buildup

:::{figure} /_static/screenshots/ui-buildup.png
:alt: The Buildup tab
:class: screenshot

The **Buildup** tab: the design point, the weight breakdown, and each constraint's margin.
:::

The design point (objective, W/S, T/W, wing area, active constraints), the weight breakdown
(payload, fuel, wing, engines, other empty weight), and the **margin** of every constraint at the
design point: how far above its requirement the aircraft sits. The active constraint shows
`+0.0 %`. An entry reading *unreachable* means the condition cannot be flown at that wing loading.

(tab-trade-study)=
## Tab: Trade study

:::{figure} /_static/screenshots/ui-pareto-run.png
:alt: The Trade study tab with a Pareto front
:class: screenshot

A two-objective trade study: takeoff weight against installed thrust. The star is the best
weighted-sum design; click anywhere on the front to inspect another point.
:::

Pick two or three objectives from takeoff weight, empty weight, fuel weight, wing area and installed
thrust or power; give each a weight; press **Run trade study** (or tick **live** to re-run on every
edit). The app evaluates thousands of candidate designs in parallel, keeps the **non-dominated**
ones (the Pareto front) and a weighted-sum sweep, and shows the numbers of the selected point. See
[Optimizing](../workflow/optimizing.md) and [Optimization](../theory/optimization.md).

The switch above the controls also offers **Design space** (the range explored per design variable,
the best value per metric and the constraint active at each optimum, from the same run) and
**Decisions** (the read-only decision log with alternatives and rationale). See
[Decision log and design space](../workflow/decisions.md).

(tab-openmdao)=
## Tab: OpenMDAO

:::{figure} /_static/screenshots/ui-mdo-run.png
:alt: The OpenMDAO tab after a run
:class: screenshot

After **Run optimizer**: status chips (OPTIMAL, KKT satisfied, derivatives verified), the engine summary,
the comparison with the Rust solution, and the Lagrange multipliers.
:::

Runs the Python/OpenMDAO engine on the current project: choose the optimizer (SLSQP, COBYLA,
trust-constr), the objective, multistart count, tolerance, optional Pareto front, design of experiments (sample the design space and rank which variables move the objective) and parametric study, and
press **Run optimizer**. The result lists the optimum against the Rust solution, KKT status,
derivative check, the active constraints with their multipliers, and the post-optimal sensitivities.
**Engine** shows whether Python with OpenMDAO was found ("ready: Python 3.13, OpenMDAO 3.45") and
**Engine location** lets you point to another. See [The `[mdo]` table](../reference/mdo-table.md).

Pick **Engine: Native Rust (no Python)** on this tab (or set `engine = "native"` in `[mdo]`) to use the built-in Rust optimizer instead: it needs no Python and starts instantly. It covers the standard sizing problem (wing loading and thrust loading, any blend of weight, wing area, installed-thrust and cost objectives, multistart, design variables on any numeric project parameter, `[mdo.geometry]` wing-geometry variables with any weight method, bounds written with units, Pareto fronts, parametric studies, design of experiments, post-optimal sensitivities and the saved report and CSV files). Only COBYLA, trust-constr, pyOptSparse optimizers, Sobol sampling with more than 24 variables and plugins fall back to OpenMDAO, and the result's `native_fallback` field says why. In the browser version the native engine is the only one, and the Optimizer menu offers SLSQP only.

(tab-requirements)=
## Tab: Requirement sets

Browse the bundled requirements library by aircraft class. Each requirement shows its wording, values, basis
(specification, book, derived or program-defined), the source paragraph and page with the quoted text, the definitions it
follows, and the sizing constraint it maps to, marked when the open project already has one. Further views list the
definitions, the textbook typical values and the source documents. The tab never changes the project; apply a set from
the Editor's constraint menus. See [Requirements library](../requirements-library.md).

(tab-aircraft-database)=
## Tab: Aircraft database

:::{figure} /_static/screenshots/ui-fleet.png
:alt: The Aircraft database tab with the empty-weight fraction of fighters against take-off mass
:class: screenshot

Empty-weight fraction against take-off mass for the fighter class: the fitted power law with its 95 percent
prediction band, and the example project as a star, below the band's centre.
:::

About 1,900 historical aircraft to compare your design with. Filter by class, propulsion, first-flight years or name,
plot any two quantities (log axes optional) with a fit and a 95 percent band, hover a point for its numbers and source,
and read your design's percentile among its peers. See [Historical aircraft database](../workflow/aircraft-database.md).

(tab-tools)=
## Tab: Tools

:::{figure} /_static/screenshots/ui-tools.png
:alt: The Tools tab
:class: screenshot

The **Tools** tab: model inputs for the wing, a material, and one card per external program.
:::

Hooks to external analysis programs: ASWING, DUST, MBDyn, MYSTRAN and CalculiX. Each card shows
whether the program is installed, its **verification status** ("template only" or "partly
verified"), a **Write deck only** button that creates the input file without running anything, and a
**Run** button. Nothing runs automatically. See [External tools](../external-tools/index.md).

(tab-versions)=
## Tab: Versions

The **Versions** tab keeps snapshots of the design and compares any two of them (or one against your working
copy): results with bars, margins, overlaid constraint diagrams, every changed input and the cause of each result change.
Ctrl+Shift+S saves a quick snapshot from any tab. See [Versions and comparison](../workflow/versions.md).

:::{figure} /_static/screenshots/ui-versions-results.png
:alt: The Versions tab
:class: screenshot

The **Versions** tab.
:::

(tab-reports)=
## Tab: Reports

:::{figure} /_static/screenshots/ui-report.png
:alt: The Reports tab
:class: screenshot

The **Reports** tab: formats, output folder and a preview of the headline numbers.
:::

Tick the formats (PDF summary, PDF full buildup, Excel workbook, HTML, JSON, CSV), choose an output
folder, press **Write reports**. A trade study computed on the Trade study tab is included in the PDF
and Excel files. See [Reports](../workflow/reports.md).

(in-app-help)=
## In-app help

:::{figure} /_static/screenshots/ui-guide-window.png
:alt: The in-app Guide window showing the takeoff roll constraint
:class: screenshot

The **Guide** window open on the takeoff roll constraint: equation, symbols, effect on the design and pitfalls.
:::

The in-app guide is a searchable, linked reference of short topics: for each input or constraint,
the equation, what each symbol means, how it changes the design, and where it goes wrong. Every
topic also links to the matching page of this manual (the `help-*` anchors in the
[parameter glossary](../reference/parameters.md) and the [help map](../reference/help-map.md)). A short
**Quick tour** of the window can be started from the Guide window or the start screen; *Skip*, *Done* or
*Don't show again* close it. To learn the workflow itself, take the **Design a four-seat light aircraft**
tutorial from the start screen.

:::{figure} /_static/screenshots/ui-overview-light.png
:alt: The Overview tab in the light theme
:class: screenshot

The light theme, for printing or bright rooms.
:::

## When something goes wrong

Failures in the status bar at the bottom are drawn in red (hover for the full text). If the OpenMDAO engine cannot start because Python packages are missing, the message says so in plain words and suggests the **Native Rust engine** or `pip install -r python/requirements.txt`, instead of a raw traceback.
