# Status and roadmap

Version {{ version }}. Badges: {bdg-success}`available` works today; {bdg-info}`partial` partly built or partly
verified; {bdg-warning}`planned` not built yet, and any page that describes it is describing intent.

## Engine

| Feature | Status |
|---|---|
| Constraint library: cruise, turn, climb, specific excess power, ceiling | {bdg-success}`available` |
| Takeoff ground roll (Mattingly Case 6, integrated) and obstacle-clearance takeoff | {bdg-success}`available` |
| Hot-day (ISA offset) evaluation | {bdg-success}`available` |
| Balanced field (Torenbeek), one-engine-inoperative and FAR 23/25 climb gradients | {bdg-success}`available` |
| Landing roll and stall | {bdg-success}`available` |
| Jet lapse models (high-bypass, low-bypass, turbojet) | {bdg-success}`available` |
| Propeller power lapse (piston, pressure ratio) | {bdg-info}`partial` piston model still to verify |
| Turbocharged / flat-rated engines, engine decks | {bdg-warning}`planned` |
| Mission (fixed, cruise, loiter, with reserve factor) | {bdg-success}`available` |
| Weight closure, simple parametric model | {bdg-success}`available` |
| Statistical empty weight: Raymer (Table 3.1), Roskam (Part I) and custom variants | {bdg-success}`available` some Roskam rows missing |
| Component weight buildups (Raymer GA, transport, fighter; Roskam Part V; Torenbeek; Nicolai) | {bdg-success}`available` |
| Drag polar from a component buildup (`[aero_buildup]`) and from SU2 CFD (`[aero_cfd]`) | {bdg-success}`available` CFD partly verified |
| Program cost (Raymer DAPCA IV) as objective | {bdg-success}`available` |
| 3D weight surface, minimum search, point picking | {bdg-success}`available` |
| Units (SI and imperial display, unit strings) | {bdg-success}`available` |

## Methods, requirements and layouts

| Feature | Status |
|---|---|
| Mattingly / Nicolai master equation | {bdg-success}`available` |
| Torenbeek (Eq. 9.19, 9.25, 9.26) and Loftin / Scholz takeoff and landing, with overlays on one diagram | {bdg-success}`available` jets only |
| Raymer, Nicolai and Roskam Part I constraint sets as overlays | {bdg-success}`available` |
| Aircraft-class presets (fighter, trainer, transport, bomber, patrol, tactical, MALE and HALE UAS, light) | {bdg-info}`partial` many values are placeholders |
| Military requirements library (MIL-STD-3013, JSSG-2001B) with sources, and the Requirements tab | {bdg-success}`available` |
| FAR/CS 23 and 25 requirement presets | {bdg-success}`available` engine-out rules for 23.67 and 25 climb only |
| Layouts: canard, tandem wing, flying wing, blended wing body, twin boom | {bdg-info}`partial` coefficients are mostly placeholders |
| Lift systems: STOL, lift plus cruise, tiltrotor, vectored thrust | {bdg-info}`partial` placeholders |

## Layout and outer mold line

The `acd-oml` crate lays out the sized aircraft: [Layout and outer mold line](../theory/oml.md) has the methods,
[Layout and OML](../workflow/layout-and-oml.md) the workflow.

| Feature | Status |
|---|---|
| Layout from the sizing result: wing and airfoil, tail volumes, fuselage and compartments, engines and inlets, landing gear, fuel volume, mass and balance with static margin, area rule | {bdg-info}`partial` many sizes are rules of thumb, flagged on the theory page |
| Rotors: tiltrotor and lift-plus-cruise placement from the disk loading | {bdg-info}`partial` placement only, no rotor aerodynamics |
| Mesh and STL export | {bdg-success}`available` through the crate; no command yet |
| `acd oml` command and `[oml]` overrides ([PR 151](https://github.com/BennyGodwinM/Constraint-Optimization/pull/151)) | {bdg-warning}`planned` |
| STEP and IGES export, faceted ([PR 164](https://github.com/BennyGodwinM/Constraint-Optimization/pull/164)) | {bdg-warning}`planned` |
| SVG three-view drawing and OpenVSP script ([PR 165](https://github.com/BennyGodwinM/Constraint-Optimization/pull/165)) | {bdg-warning}`planned` OpenVSP script not yet run against OpenVSP |
| Blended wing body, joined wing and box wing layouts ([PR 183](https://github.com/BennyGodwinM/Constraint-Optimization/pull/183)) | {bdg-warning}`planned` closest simpler arrangement until then |
| Layout feeds back into sizing (geometry-based drag and weights) | {bdg-warning}`planned` |

## Optimization

| Feature | Status |
|---|---|
| OpenMDAO optimizer with exact derivatives, KKT, multipliers | {bdg-success}`available` |
| Sensitivities, multistart, parametric, Pareto, extra design variables | {bdg-success}`available` |
| Wing geometry design variables (aspect ratio, sweep, thickness) with Korn wave drag | {bdg-info}`partial` weight scalings flagged for verification |
| Optimizer in the desktop app | {bdg-success}`available` |
| Multi-objective trade study (Rust solver) in the app and CLI | {bdg-success}`available` |

## Interfaces and output

| Feature | Status |
|---|---|
| `acd` CLI (run, pareto, check, example, classes, new, tools, update, mdo, engine) | {bdg-success}`available` |
| `acd oml` command and the `[oml]` project table ([PR 151](https://github.com/BennyGodwinM/Constraint-Optimization/pull/151)) | {bdg-warning}`planned` open pull request |
| `acd-mdo` CLI | {bdg-success}`available` |
| Desktop app: Overview, Editor, Diagram, 3D surface, Buildup, Trade study, OpenMDAO, Requirements, Tools, Reports | {bdg-success}`available` |
| In-app guide, Quick tour, themes, preset library with undo | {bdg-success}`available` |
| HTML, JSON, CSV, PDF and Excel reports | {bdg-success}`available` |
| LaTeX and Markdown reports of a project | {bdg-warning}`planned` |
| External tools: CalculiX, MYSTRAN | {bdg-info}`partial` partly verified formats |
| External tools: ASWING, DUST, MBDyn | {bdg-info}`partial` template decks only |
| External tool: SU2 with Gmsh (CFD polar and surrogate) | {bdg-info}`partial` mesh half verified |
| External tools: AVL (vortex lattice) and XFOIL (airfoil) | {bdg-info}`partial` verified against AVL 3.40 and XFOIL 6.99 runs; not bundled yet |
| Auto-update from GitHub Releases (`acd update`, UI check at startup) | {bdg-success}`available` |
| Windows release (exe, bundled Python) | {bdg-success}`available` |
| macOS | {bdg-warning}`planned` in progress |

## Known issues

* The Rust engine's one-dimensional search handles only the three weight objectives; wing area and installed thrust are
  objectives of the trade study and of `acd-mdo`.
* Torenbeek's and Loftin's formulations apply to jets; for propeller aircraft they fall back to the master equation.

## How this guide stays honest

* Every number in the examples is produced by running the programs (`docs/tools/run_examples.py`) and
  every figure by `docs/tools/make_figures.py`; screenshots are captured from the real app
  (`docs/tools/capture_screenshots.sh`).
* When a feature lands, change its badge here and on its pages, and re-run the tools.
