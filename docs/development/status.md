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
| Configuration pros and cons with book sections, and side-by-side sizing (Compare tab, `acd config`) | {bdg-info}`partial` many layout factors are placeholders |
| Mattingly / Nicolai master equation | {bdg-success}`available` |
| Torenbeek (Eq. 9.19, 9.25, 9.26) and Loftin / Scholz takeoff and landing, with overlays on one diagram | {bdg-success}`available` jets only |
| Raymer, Nicolai and Roskam Part I constraint sets as overlays | {bdg-success}`available` |
| Aircraft-class presets (fighter, trainer, transport, bomber, patrol, tactical, MALE and HALE UAS, light) | {bdg-info}`partial` many values are placeholders |
| Military requirements library (MIL-STD-3013, JSSG-2001B) with sources, and the Requirements tab | {bdg-success}`available` |
| FAR/CS 23 and 25 requirement presets | {bdg-success}`available` engine-out rules for 23.67 and 25 climb only |
| Layouts: canard, tandem wing, flying wing, blended wing body, twin boom | {bdg-info}`partial` coefficients are mostly placeholders |
| Layout and outer mold line (`acd oml`, crate `acd-oml`): wing, tails, fuselage, engines, gear, balance, area rule; STL and report from the command; SVG, STEP (faceted), IGES (faceted) and OpenVSP script from the library | {bdg-info}`partial` many sizes are rules of thumb; OpenVSP script not yet run against the program; SVG, STEP, IGES and OpenVSP not yet options of `acd oml` |
| Lift systems: STOL, lift plus cruise, tiltrotor, vectored thrust | {bdg-info}`partial` placeholders |

## Optimization

| Feature | Status |
|---|---|
| OpenMDAO optimizer with exact derivatives, KKT, multipliers | {bdg-success}`available` |
| Native pure-Rust optimizer (`engine = "native"`, no Python): W/S and loading, weight/area/thrust/cost objectives, multistart, Pareto, parametric | {bdg-info}`partial` finite-difference gradients; other runs fall back to Python |
| Sensitivities, multistart, parametric, Pareto, extra design variables | {bdg-success}`available` |
| Design of experiments (`[mdo] doe`, LHS/Sobol/random/grid, main effects) | {bdg-success}`available` |
| Wing geometry design variables (aspect ratio, sweep, thickness) with Korn wave drag | {bdg-info}`partial` weight scalings flagged for verification |
| Optimizer in the desktop app | {bdg-success}`available` |
| Multi-objective trade study (Rust solver) in the app and CLI | {bdg-success}`available` |

## Design analysis beyond sizing

| Feature | Status |
|---|---|
| Design-level static stability (`[stability]`: tail volumes, neutral point, static margin, derivatives) | {bdg-success}`available` report only; see [Stability](../workflow/stability.md) |
| Mission segments: climb, combat, hover, with a preset palette and profile sketch in the editor | {bdg-success}`available` |
| Vertical-lift sizing (`acd vtol`: helicopters, compound, tiltrotor, tiltwing, lift+cruise, multicopter) | {bdg-info}`partial` see [Vertical lift](../theory/vertical-lift.md) |
| Survivability first look (`[survivability]` RCS and IR) and weapons stores (`[[stores]]`) | {bdg-info}`partial` public sources, report only |
| Outer mold line: 3-view SVG, OpenVSP script, BWB, joined and box wing layouts (`acd oml`) | {bdg-info}`partial` see the [CLI reference](../reference/cli.md) |
| Flight and structures first look (V-n, wing box) | {bdg-info}`partial` see the [CLI reference](../reference/cli.md) |
| Noise and emissions first look | {bdg-info}`partial` see the [CLI reference](../reference/cli.md) |
| Technology factors (what-if scaling of weights, drag and SFC) | {bdg-success}`available` see [Technology factors](../workflow/technology-factors.md) |
| Control-surface sizing | {bdg-info}`partial` see [Stability](../workflow/stability.md) |
| Performance charts (payload-range and more) | {bdg-success}`available` see [Performance charts](../workflow/performance-charts.md) |
| Native Rust parametric and Pareto studies | {bdg-success}`available` |
| iPad app | {bdg-info}`partial` see [iPad](../ipad.md) |
| Engine catalog with rubber-engine scaling | {bdg-success}`available` see [Engine catalog](../workflow/engine-catalog.md) |
| Historical aircraft database and fleet comparison (`acd fleet`) | {bdg-info}`partial` see [Aircraft database](../workflow/aircraft-database.md) |
| Subsystems first look (thermal management and others) | {bdg-info}`partial` see the [CLI reference](../reference/cli.md) |
| Full engineering design report (HTML, PDF, LaTeX, Excel) | {bdg-success}`available` PDF layout polished (cover, tables, charts), OML drawings and distributions added; standard PDF fonts (Helvetica, Symbol for Greek), not embedded; HTML and LaTeX tables right-align numeric columns; LaTeX compiles in CI (report-tex workflow); see [Reports](../workflow/reports.md) |
| Optimizer tab engine selector (OpenMDAO or native Rust) | {bdg-success}`available` |
| Compliance matrix (`acd compliance`, Reports tab) | {bdg-success}`available` |
| Rotorcraft requirement sets (`acd vtol --requirements`) | {bdg-info}`partial` see [Vertical lift](../theory/vertical-lift.md) |
| Propeller design module with acoustics | {bdg-info}`partial` see [Propeller design](../propeller.md) |
| OpenMDAO analysis tools (OpenAeroStruct, pyCycle, Dymos, OpenConcept) | {bdg-info}`partial` see [Analysis tools](../analysis-tools.md) |
| PDR and CDR review packages (`acd review`) | {bdg-success}`available` |
| Requirements traceability sheet in PDF, HTML and Excel reports | {bdg-success}`available` |
| Model import from AVL, OpenVSP and XFLR5 (`acd import`, app Import button) | {bdg-info}`partial` AVL verified; OpenVSP and XFLR5 experimental; reads twist, airfoils, bodies and VSPAERO reference data, see [Import](../workflow/import.md) |
| Python scripting API and plugin SDK (`acd_mdo.api`, `acd_mdo.plugins`) | {bdg-success}`available` Python engine only; see [Scripting](../reference/scripting.md) |
| High-lift buildup (`[high_lift]`, flap and slat CLmax, flap drag) | {bdg-success}`available` see [High lift](../workflow/high-lift.md) |
| Materials trade (`[materials]`, metal and composite wing box and shell) | {bdg-info}`partial` report only; costs and allowables are placeholders; see [Materials](../workflow/materials.md) |
| QFD requirements derivation (`[qfd]`) | {bdg-success}`available` report only; see [QFD](../workflow/qfd.md) |
| Decision log (`[[decision]]`, `acd decisions`) and design-space summary (`acd run --pareto`) | {bdg-success}`available` report only; see [Decision log](../workflow/decisions.md) |
| Concept generation and down-select (`acd concepts`: morphological, Pugh, AHP) | {bdg-success}`available` report only; see [Concepts](../workflow/concepts.md) |
| Multi-mission sizing envelope (`[[alt_mission]]`) | {bdg-success}`available` report only; see [Multi-mission](../workflow/multi-mission.md) |
| Supersonic first look (`[supersonic]`: wave drag, area rule) | {bdg-info}`partial` report only, with area-rule optimization of the body; see [Supersonic](../workflow/supersonic.md) |
| Solar and HALE energy balance (`[solar]`) | {bdg-info}`partial` report only; see [Solar](../workflow/solar.md) |
| Vertical-lift tab in the app and blade-element rotor check (`acd vtol --bemt`) | {bdg-info}`partial` see [Vertical lift](../theory/vertical-lift.md) |
| Learn tab (`acd learn`: textbook examples with live checks, guided tutorial) | {bdg-success}`available` |
| Novel-configuration tutorials (blended wing body, box wing, tilt-prop air taxi: Learn tab steps, guide pages, slide deck) | {bdg-success}`available` see [Tutorials](../tutorials/index.md) |
| Native vortex-lattice solver (`acd vlm`: lift slope, induced drag, neutral point, static margin; stability cross-check) | {bdg-info}`partial` screening level, checked against elliptic-wing closed forms; see [Vortex lattice](../vlm.md) |
| Design studies, Performance, Energy, Vehicle studies and Propulsion tabs (desktop and web) | {bdg-success}`available` see the [desktop app reference](../reference/ui.md) |
| Aeroelastics first look on the Loads tab (divergence and flutter margin) | {bdg-info}`partial` first look only |
| Cloud sync (`acd sync`, self-hostable `acd-sync-server`) | {bdg-info}`partial` CLI, a desktop Sync settings page with one-time-code device pairing, and the browser version; optional client-side encryption (`--encrypt`); no email sign-in yet; see [Cloud sync](../workflow/cloud-sync.md) |
| Airfoil generation, screening analysis and constrained CST design (`acd airfoil`) | {bdg-info}`partial` CLI and an Airfoil design window (Project menu), with an XFOIL comparison and inverse design from a target Cp; screening-level accuracy; see [Airfoil](../airfoil.md) |
| Surrogate models from run tables (`acd surrogate fit` and `predict`: RBF and Kriging, cross-validation, sampling) | {bdg-info}`partial` CLI only; see [Surrogates](../surrogate.md) |
| Design checks as optimizer constraints (`[mdo.check_constraints]`: carrier, stability, solar) | {bdg-info}`partial` off by default; see [Design checks](../workflow/design-checks.md) |
| Design space and Decisions views in the Trade study tab | {bdg-success}`available` see [Decisions](../workflow/decisions.md) |
| Real-aircraft empty-weight validation (Roskam Part I tables) | {bdg-info}`partial` five aircraft; see [Validation](../about/validation.md) |
| End-to-end aircraft benchmarks (`acd benchmark`: Cessna 172S, 737-800, F-16A from requirements) | {bdg-info}`partial` three aircraft, figures mostly unverified; see [Benchmarks](../about/benchmarks.md) |
| Design-check summary (`acd run --strict`, Design checks section in the report) | {bdg-success}`available` see [Design checks](../workflow/design-checks.md) |
| Decision log (`[[decision]]`, `acd decisions`) and design-space summary | {bdg-success}`available` see [Decisions](../workflow/decisions.md) |
| Carrier and austere-field checks (`[carrier]`: catapult, arrestment, soft field, CBR) | {bdg-info}`partial` report only; see [Carrier](../workflow/carrier.md) |
| Infrared signature first look (`[ir_signature]`) | {bdg-info}`partial` report only; see [IR signature](../workflow/ir-signature.md) |
| CPACS 3.4 export and import for the OML (`acd oml --formats cpacs`, `acd import`) | {bdg-info}`partial` see [Layout and OML](../workflow/layout-and-oml.md) |
| Full landing-gear check against the OML geometry (`gear_checks`) | {bdg-success}`available` see [Landing gear](../workflow/landing-gear.md) |
| Aircraft families (`[family]`: stretch, payload and thrust variants, shared wing, commonality) | {bdg-success}`available` report only; see [Aircraft family](../workflow/aircraft-family.md) |
| Electric and hybrid powertrain sizing (`[powertrain]`) | {bdg-info}`partial` report only; see [Powertrain](../workflow/powertrain.md) |
| Uncertainty sheet in the Excel workbook (`acd run --uncertainty`) | {bdg-success}`available` |
| Compact interface: colour schemes, command palette, accessibility palettes | {bdg-info}`partial` first redesign step merged; see [Desktop app reference](../reference/ui.md) |
| Sensitivity tab (tornado, carpet plot, growth factors) | {bdg-success}`available` |

## Interfaces and output

| Feature | Status |
|---|---|
| `acd` CLI (run, pareto, check, example, classes, new, tools, mdo, engine) | {bdg-success}`available` |
| `acd-mdo` CLI | {bdg-success}`available` |
| Desktop app: Overview, Editor, Diagram, 3D surface, Buildup, Trade study, OpenMDAO, Requirements, Tools, Reports | {bdg-success}`available` |
| In-app guide, Quick tour, themes, preset library with undo | {bdg-success}`available` |
| HTML, JSON, CSV, PDF and Excel reports | {bdg-success}`available` |
| LaTeX source of the full design report (`design_report.tex`) | {bdg-success}`available` see [Reports](../workflow/reports.md) |
| Markdown reports of a project | {bdg-warning}`planned` |
| External tools: CalculiX, MYSTRAN | {bdg-info}`partial` partly verified formats |
| External tools: ASWING, DUST, MBDyn | {bdg-info}`partial` ASWING deck partly verified (no eigenvalue parser); DUST and MBDyn template decks only |
| External tools: AVL and XFOIL (bundled in the Windows installer), OpenVSP | {bdg-info}`partial` OpenVSP script not yet run against the program |
| External tool: SU2 with Gmsh (CFD polar and surrogate) | {bdg-info}`partial` mesh half verified |
| External tool: OpenFOAM `simpleFoam` k-omega SST RANS polar (`acd tools run openfoam`) | {bdg-info}`partial` ran once on a coarse mesh; screening only, no boundary layer mesh (y+ far too high); see [External tools](../external-tools/index.md) |
| External tool: NASA Aviary cross-check (`acd tools run aviary`) | {bdg-info}`partial` optional pip install; jets, and propeller projects on Aviary's shipped turboprop freighter (needs pyOptSparse with IPOPT; converges only near its own mission); see [External tools](../external-tools/index.md) |
| External tool: pyNastran deck check (`acd tools run pynastran`) | {bdg-info}`partial` optional pip install; reads and re-writes the MYSTRAN deck, solves nothing; see [External tools](../external-tools/index.md) |
| External tool: Code_Aster beam template (`acd tools run code_aster --deck-only`) | {bdg-warning}`template only` skeleton command file, never run; GPL, separate program |
| External tool: CCBlade propeller cross-check (`acd tools run ccblade`) | {bdg-info}`partial` optional `pip install wisdem`; one propeller and the parametric polar run; static point differs by 26 percent in thrust; see [External tools](../external-tools/index.md) |
| External tool: TiGL and TiXI exact STEP and IGES (`acd tools run tigl`) | {bdg-info}`partial` optional conda install (`-c dlr-sc`); one airframe run; see [External tools](../external-tools/index.md) |
| External tool: CadQuery B-rep solids and STEP (`acd tools run cadquery`) | {bdg-info}`partial` optional `pip install cadquery`; three airframes run; see [External tools](../external-tools/index.md) |
| External tool: FLOWUnsteady rotor-on-wing script (`acd tools run flowunsteady --deck-only`) | {bdg-warning}`template only` Julia script skeleton; runs to completion in the weekly CI smoke (Linux), results not read back or validated yet; see [External tools](../external-tools/index.md) |
| External tool: RCAIDE conceptual-design mission cross-check (`acd tools run rcaide`) | {bdg-info}`partial` optional `pip install RCAIDE_LEADS` (AGPL-3.0, separate program); one jet run; see [External tools](../external-tools/index.md) |
| External tool: QBlade (GPL) | {bdg-warning}`detect only` separate program, never run |
| Start screen (new, open, recent, examples grouped as real aircraft, layout concepts and typical-value demos, tutorials) and New project wizard | {bdg-success}`available` see [UI reference](../reference/ui.md) |
| Modules per aircraft (only the tools that apply are shown; saved as `[modules]`) | {bdg-success}`available` |
| Stage rail (six-stage design pipeline) and Next-step bar | {bdg-success}`available` Settings can bring back the flat tab bar |
| Settings and Preferences window (Ctrl+,) | {bdg-success}`available` desktop and web |
| Edit history (who, when, what, why, restore) and versions stored inside the project file | {bdg-success}`available` see [Versions](../workflow/versions.md) |
| Configuration builder tab (parametric components, 3D view, live analysis) | {bdg-success}`available` see [Configuration builder](../workflow/configuration-builder.md) |
| Three-surface layout, cruciform tail, shoulder and parasol wings feeding sizing and stability | {bdg-success}`available` |
| Narrated video tutorials on the guide site and in the Learn tab | {bdg-success}`available` see [Videos](../tutorials/videos.md) |
| Real-aircraft starters (C172, F-16, Bixler, V-22) | {bdg-success}`available` |
| Major and minor grid lines on 2D plots and the 3D surface | {bdg-success}`available` |
| Ask Claude assistant (bring your own key) | {bdg-success}`available` see [Assistant](../workflow/assistant.md) |
| Reports tab: one-click full design report | {bdg-success}`available` |
| Overview warning when results rest on placeholder values | {bdg-success}`available` |
| Configuration builder: variable-sweep (swing) wings, hinged control surfaces with control power, real airfoils, CPACS and model import, builder geometry feeding fuel volume, gear checks and CG | {bdg-success}`available` see [Configuration builder](../workflow/configuration-builder.md) |
| Project files carry `schema_version` and save byte-stably | {bdg-success}`available` see [Project file](../reference/project-file.md) |
| Pinned side pane (diagram, overview, buildup or surface beside any tab) | {bdg-success}`available` see [UI reference](../reference/ui.md) |
| Plot export (PNG and CSV under the diagram and Pareto plots) | {bdg-success}`available` |
| Saved and unsaved indicator, unsaved-changes guard, recovery copy after a crash | {bdg-success}`available` |
| Navigation history, stage shortcuts and palette content search | {bdg-success}`available` |
| F1 contextual help and guide links on common errors; screen-reader support (AccessKit) on desktop | {bdg-success}`available` |
| Site policy file: read-only mode and handling-marking banner | {bdg-success}`available` |
| Run manifest on every full solve (version, input hash, method, units) | {bdg-success}`available` |
| Builder exports: AVL deck, SU2 and OpenFOAM lofted wing, airfoil library, editable body stations | {bdg-success}`available` |
| Launch on a blank project; start screen lists real cited aircraft first, demos collapsed and labelled; every example file labelled (benchmark, illustrative layout or typical-value demo) | {bdg-success}`available` see [UI reference](../reference/ui.md) |
| Builder additions: planform driver, canopy, engine inlets with checks, linear and circular patterns, tilt pivot rows, drag build-up inputs, structure masses from geometry (Raymer Table 15.2), smooth 3D shading and move gizmo | {bdg-success}`available` see [Configuration builder](../workflow/configuration-builder.md) |
| Performance model fixes: ground effect in takeoff and landing rolls, wave term `cd_at_mach`, trim drag from the moment balance, minimum-power electric loiter, pack-level battery default 143 Wh/kg with end-of-life fraction | {bdg-success}`available` |
| A project file cannot choose which external program runs | {bdg-success}`available` security hardening |
| Four narrated explainer videos on the guide site | {bdg-success}`available` see [Videos](../tutorials/videos.md) |
| Validation dossier and `acd validate` (published values, per-class error statistics) | {bdg-success}`available` see [Validation](../about/validation.md) |
| Method registry and range warnings on solves outside a correlation's range | {bdg-success}`available` |
| Six steps from requirements to report, the Mission screen, and the Advanced switch for specialist screens | {bdg-success}`available` see [App interface](../reference/ui.md) |
| Compare tab and `acd config`: size every configuration choice on your requirements, with cited pros and cons | {bdg-success}`available` see [Compare configurations](../workflow/configuration-compare.md) |
| Locked baselines, history against `[targets]` and difference report | {bdg-success}`available` see [Command line](../reference/cli.md) |
| Run manifests, `acd replay`, and a run ID and project marking on every export | {bdg-success}`available` see [Outputs](../reference/outputs.md) |
| Fitted empty-weight and Torenbeek jet-transport weight models, with a weight confidence note | {bdg-success}`available` see [Weights](../theory/weights.md) |
| Settings > Network page, Work offline switch and the network inventory | {bdg-success}`available` see [Security](../about/security.md) |
| Release parts list (SBOM), vendored sources and dependency gate; updater can require signed checksums | {bdg-success}`available` see [Downloads](../downloads.md) (no signing key is added yet) |
| Tool run records and propeller measured-range warnings | {bdg-success}`available` see [External tools](../external-tools.md) |
| Help works offline: the Windows and Mac downloads include this guide | {bdg-success}`available` see [App interface](../reference/ui.md) |
| Vertical lift inputs saved in the project, requirement sets marked unverified, range warnings | {bdg-success}`available` see [Vertical lift](../theory/vertical-lift.md) |
| Aircraft database licence per record, fit quality and out-of-range warning | {bdg-success}`available` see [Aircraft database](../workflow/aircraft-database.md) |
| Stable component IDs in the configuration builder | {bdg-success}`available` see [Configuration builder](../workflow/configuration-builder.md) |
| Export metadata and closed-solid check on Layout / OML exports | {bdg-success}`available` see [Layout and OML](../workflow/layout-and-oml.md) |
| Programme, organisation and marking details at New project, with class value sources | {bdg-success}`available` see [Quickstart](../getting-started/quickstart.md) |
| Browser version (WebAssembly app with the native optimizer, reports, DOE, sync and version snapshots) | {bdg-info}`partial` OpenMDAO and external tools need the desktop app; see [Use it in a browser](../getting-started/browser.md) |
| Auto-update from GitHub Releases (`acd update`, UI check at startup, update dialog with size, time estimate and what's new) | {bdg-success}`available` |
| Windows release (exe, bundled Python) | {bdg-success}`available` |
| Offline user guide in the Windows and Mac downloads (from 1.4.0) | {bdg-success}`available` |
| Structural sizing tab: wing box, fuselage and detail checks (from 1.5.0) | {bdg-success}`available` |
| Structural sizing tab: Optimize view (truss study, sizing feedback) | {bdg-success}`available` |
| Structural sizing tab: Weights view | {bdg-warning}`planned` |
| macOS | {bdg-info}`partial` native build and updater in progress; see [Downloads](../downloads.md) |

## Known issues

* The Rust engine's one-dimensional search handles only the three weight objectives; wing area and installed thrust are
  objectives of the trade study and of `acd-mdo`.
* Torenbeek's and Loftin's formulations apply to jets; for propeller aircraft they fall back to the master equation.

## How this guide stays honest

* Every number in the examples is produced by running the programs (`docs/tools/run_examples.py`) and
  every figure by `docs/tools/make_figures.py`; screenshots are captured from the real app
  (`docs/tools/capture_screenshots.sh`).
* When a feature lands, change its badge here and on its pages, and re-run the tools.
