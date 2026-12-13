# Changelog

All notable changes to this project are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/). Versions map to the GitHub milestones listed in
[RELEASING.md](RELEASING.md).

Every pull request that changes behaviour a user can see adds a fragment file in `changelog.d/` (see its README); the release collects them under **Unreleased**.

## [Unreleased]

### Added
- JSON Schemas for `solution.json` (`avides-solution/1`) and `mdo.json` (`avides-mdo/1`) in `schemas/`, with `tools/contracts/check_schemas.py` to validate outputs.

## [0.6.3] - Installer published on time: Windows assets no longer wait for macOS builds

v0.6.3 is the first release since 0.2.4 that ships a Windows installer and zip. Versions 0.6.0, 0.6.1 and 0.6.2 were tagged but their builds failed, so their notes below still describe what you get here. New since 0.6.2: a design assistant, native geometry optimization, OpenAeroStruct wing box and pyCycle turbofan hooks, blade and blended-wing OML outputs, requirements trades, and deeper structures and loads reports. The Windows installer and zip are now published as soon as the Windows build passes, instead of waiting for macOS builds.

### Changed
- Releases publish the Windows installer, zip and SHA256SUMS as soon as the Windows build passes; the combined checksum file is refreshed when the macOS builds finish.
- `python -m acd_mdo --version` now reports `capabilities` (the optimizers usable right now). IPOPT, SNOPT, PSQP, NSGA2 and ALPSO need a self-installed pyOptSparse (not available on Windows); without it the engine gives a precise error, and the docs no longer imply they work out of the box.
- Structures module: new optional terms, all off by default so existing projects keep their numbers. `buckling = true` limits the compression cover (Torenbeek Eq. 11.71), the spar webs (plate shear buckling) and the fuselage shell (Raymer Eq. 14.33); `n_negative` adds a negative-limit bending case; `torsion = true` adds wing torque about the elastic axis (lift offset, sweep and `cm0`) with Bredt-Batho box and spar web sizing taking the critical case; `vtail_*` keys add a fuselage vertical-tail side and torque case. Rust and OpenMDAO engines agree. The golden fixtures with a `[structures]` table were regenerated only to carry the new default keys; their numbers are unchanged. New `acd structures` lines for torque, web material and vertical tail load.

### Added
- Design assistant (no external AI): `acd explain project.toml` and an "Explain this design" panel on the Diagram tab. Ranked cards say which requirements are active and why, the cost of each (change in the objective per 1 percent tighter, by finite differences on the solver), what pins wing loading, and which relaxations or assumption changes would save the most weight; click a card to highlight its curve. New `acd_core::explain` module and help topic.
- The native optimizer handles wing-geometry design variables (aspect ratio, sweep, thickness) with the same drag, lift and wing-weight scaling and wave drag as the OpenMDAO engine (method mattingly, no drag buildup or CFD polar); it matches OpenMDAO to 1e-6 on the geometry fighter example.
- OpenAeroStruct tool: `[tools.oas] structure = "wingbox"` uses a thin-walled wing box with spar and skin thickness variables (and `min_thickness`) instead of the tube beam, and reports the thickness distributions; the tube stays the default.
- `[oml] propeller = "prop.toml"` (relative to the project file) makes `acd oml` mesh propeller and tilt-rotor disks as real lofted blades from the `acd-prop` design (twist, chord, thickness ratio), in STL, STEP and IGES. The blades are scaled to the airframe rotor radius when it differs (noted in the report); without it the flat disk stays. Library: `acd_oml::blades::BladeSet` and `Design::set_propeller`.
- Versions tab: a timeline of snapshots with branches, a save box with note (Ctrl+Shift+S saves a quick snapshot from any tab, and the app keeps an automatic one before applying a CFD polar or restoring), side-by-side comparison of any two versions or a version against the working copy with a results table (bars, percentages), constraint margins, driver changes, overlaid constraint diagrams, a colour-coded field diff grouped by section, and an attribution waterfall. Restore asks for confirmation and keeps unsaved work. Help topics under "Design versions".
Docs: "Versions and comparison" workflow page (snapshots, the Versions tab, attribution maths, CLI), tour and CLI reference entries, a tour step, and help topics linked to the page.
- Uncertainty tab: distribution editor with presets and a density preview per input, correlations, a background run with progress and cancel, probability-of-feasibility map over (W/S, T/W) (click to test a point), histograms, tornado and variance shares, constraint-driver and violation probabilities, convergence bands, and a robust-point search that is validated on an independent sample set. Ten help topics.
Diagram tab: "Uncertainty band" toggle draws the 5 to 95 % band and median of the constraint envelope from the last uncertainty study and the feasibility probability of the tested design.
- Aircraft database tab: filter about 450 historical aircraft by class, propulsion, first-flight years and name; sort the table by any loading; plot any two quantities (log axes optional) with a least-squares fit per class or pooled, R2, residual sigma and a 95 percent prediction band; hover a point for its numbers and source, click to pin the details; your design is the star, with its percentile among peers. New help topics, a tour step and the docs page `workflow/aircraft-database`.
Historical aircraft on the Diagram tab (toggle and class picker: translucent points in W/S against T/W or P/W, hover for the aircraft and its source) and a "Design vs historical aircraft" card with percentiles on the Buildup tab. Docs: Historical aircraft database page, `acd fleet` reference, help topic for the overlay.
- Speed-dependent propeller efficiency: optional `propulsion.eta_curve = [[speed m/s, eta], ...]` (Rust and Python engine, with parity fixture `turboprop_trainer_etacurve`) sizes each constraint with the efficiency at its own speed; the Propeller tab has a "Use eta curve" button that fills it from the analysed operating points. `examples/turboprop_trainer_etacurve.toml` shows it.
- The pyCycle analysis tool gains a two-spool high-bypass turbofan architecture (`[tools.pycycle] architecture = "turbofan"`, automatic for `high_bypass` projects) with `bpr` and `fan_pr` options, reporting the same lapse and TSFC table against the project's lapse model and mission sfc.
- Reports now include flight loads (with a V-n diagram plot), structures, subsystems, propulsion installation, environment and aeroelastics sections in the HTML, JSON (`depth`), PDF, Excel and full design report, for each table the project has; the full report's "loads depth" placeholders are filled. A bad `ACD_UI_PROJECT` file is now reported in the status bar and on stderr instead of silently falling back to the bundled example.
- Requirements trades: `acd trade project.toml --vary range=300:900:5` re-solves the project with one requirement changed at a time (range, Mach, speed, payload, takeoff or landing distance, or any named constraint) and reports the cost in takeoff weight, fuel, wing area, thrust and cost, with infeasible points flagged, CSV output and a ranking of which requirement drives weight most.
- Structures as a weight model: `[structures] use_in_sizing = true` replaces the statistical wing and fuselage structural mass in the sizing weight closure with the wing box and fuselage shell of the structures module, iterating on takeoff weight (the limit load factor comes from `n_limit` or the `[loads]` V-n diagram at the current weight). Rust and OpenMDAO engines agree and the OpenMDAO derivatives stay exact. New `fuselage_statistical_fraction` key, new `[component_weights] method = "structures"` buildup entry, example `examples/structures_sizing_light.toml`. First pass: no buckling, torsion or shear-web sizing yet.

### Fixed
- Fix the acd-core unit-test build (a test constructed the aero model without the new wave-drag field).
- The blended wing body layout now fits its required cabin and bay volume (the transport example held only 75 % of it): the centre body is 18 % thick at the centreline, tapers more strongly to the body edge (chord ratio 0.30), the body width is searched for the largest pod volume and the aspect ratio is lowered only as far as the fit needs. The wing placement bisection now runs with the area-rule waist already applied to the fuselage, so the static margin of the supersonic layouts lands on its target instead of drifting by up to 0.8 points (lightweight fighter 5.8 % to 5.0 % MAC).

## [0.6.2] - First installable build since 0.2.4: loads and structures UI, OML tools, landing gear, native optimizer upgrades

v0.6.2 replaces v0.6.0 and v0.6.1, which were tagged but never shipped an installer because their Windows build failed. Everything from those versions is included, so the 0.6.0 and 0.6.1 notes below still apply. New in this build: a Loads and structures view, aeroelastics, landing gear sizing, outer mold line export and views, native optimizer sensitivities and unit bounds, a new logo, and a browser version with offline support. macOS builds and the iPad app are in progress and do not affect Windows.

### Added
- New `[aeroelastics]` project table and `acd aeroelastics` command: report-only wing divergence speed (typical section) and flutter speed margin (AGARD 445.6 flutter speed index) against 1.15 x VD, with an example.
- Browser version: the whole app now builds to WebAssembly (`tools/build-web.sh`) and is published with the guide at `/app/` on GitHub Pages, so it runs in Safari on an iPad with nothing to install. Uses the built-in Rust optimizer (no Python), solves on the UI thread, opens and saves `.acdx`/`.toml` projects through the browser's file picker and downloads, and downloads reports (PDF, Excel, HTML, JSON, CSV). External tools (SU2, AVL, XFOIL and others) are desktop-only and shown as unavailable. Responsive: sharp at any devicePixelRatio and browser zoom, live resize and rotation, a drawer sidebar and shorter top bar below 900 px, larger touch targets once a touch is seen, and dialogs that fit small screens.
- Added a `[landing_gear]` section with report-only landing gear checks: static load split on the nose and main gear over the CG range, tip-back and lateral overturn angles, tail and wingtip clearance, statistical tire sizing (Raymer Table 11.1) and a tire pressure flotation first look, with `landing_gear.csv`, a help topic and an example.
- macOS packaging: release builds now attach acd-<version>-macos-arm64.dmg (Apple silicon) and acd-<version>-macos-x64.dmg (Intel), each with "AVIDES.app" (bundled Python and OpenMDAO runtime, examples, docs) and an Applications shortcut. Unsigned builds are ad-hoc signed; signing and notarization turn on when the Apple secrets are configured. The release has a single combined SHA256SUMS.txt for all platforms.
- Native macOS menu bar (App, File, Edit, View, Window, Help) with Cmd shortcuts, and the theme follows the system light or dark appearance until you choose one. `acd-ui project.toml` opens a project on every platform, and dropping a `.toml` file on the window opens it.
- The native optimizer now reports the constraint table with Lagrange multipliers, KKT residuals, post-optimal sensitivities and a derivative check, matching OpenMDAO on the examples. W/S limits from constraints that have no solution above some loading (such as the turn) are now smooth caps, so the native result matches OpenMDAO there too.
- Design-variable bounds in the native optimizer can be written with units (for example `lower = "4000 ft"`), as in OpenMDAO runs.
- User guide pages for the layout and outer mold line (`acd oml`): theory, workflow, the `[oml]` table reference and a worked example for the fighter and the airlifter, with the honest limits of the STL, STEP, IGES, SVG and OpenVSP-script exports.
- Layout / OML tab: automatic or guided airframe layout with a live three-view, and STEP, IGES, STL, SVG and OpenVSP export; your layout choices are saved in the project's [oml] table.
- Requirements traceability in the reports (PDF buildup, HTML and Excel "Requirements" sheet): each constraint with the requirement it traces to, the source document, paragraph and PDF page, and whether the value is spec, derived, program-defined or a regulation named in the constraint.
Design-level static stability (`[stability]` project table, `examples/stability_light.toml`): tail areas from volume coefficients (Raymer Table 6.4), neutral point (Raymer Eq. 16.9 with a Munk fuselage term), static margin, aft CG limit, Cm-alpha, Cn-beta and Cl-beta, checked against Raymer, Nicolai and MIL-HDBK-1797 ranges. Shown in the CLI, the Diagram tab, HTML, PDF, XLSX and `stability.csv`; report only. Cross-checked against AVL (neutral point 0.568 vs 0.571 MAC). New guide page and help topic.
Docs: audit against v0.2.4 (status page, project-file reference for climb gradient, balanced field, `thrust_factor`, `engines_total`, `[aero_buildup]`, `[aero_cfd]`, `[component_weights]`, `[mdo.cost]`, FAR/CS section in the constraints theory, Requirements tab in the tour).
AVL vortex-lattice and XFOIL airfoil tools (`acd tools run avl|xfoil`, Tools tab): AVL gives the neutral point, static margin, CL-alpha, Cm-alpha, Cn-beta, Cl-beta and damping derivatives of the sized wing with tails sized from volume coefficients; XFOIL gives CL-max, lift slope, zero-lift angle, minimum drag and moment of the wing section at the cruise Reynolds number. New `[tools.inputs]` keys (tail volumes, tail arm, cg_frac_mac, dihedral, airfoil_naca) and `[tools.airfoil]`. Verified against AVL 3.40 and XFOIL 6.99 runs; neither is bundled yet.
- Loads and structures tab in the desktop app: the V-n diagram plotted (maneuver polygon, gust lines, VA/VB/VC/VD, limit and ultimate load factors, hover values), the wing box and fuselage shell result, and a compact subsystems summary (fuel CG travel, electrical and hydraulic peak, heat load), with a one-click starter `[loads]` table when the project has none. Adds in-app help topics `loads.vn`, `loads.structures`, `loads.subsystems` and the `ACD_UI_PROJECT` start-up variable.
- Browser version: works offline after the first visit (service worker), remembers the current project and the light or dark choice between visits, and uses the `.avides` extension for Save as (Open also accepts `.acdx` and `.toml`).

### Changed
- CI: macOS tests run on main and on demand instead of every PR push, and the iPad simulator build only for ios/ and acd-ios changes, so scarce macOS runners no longer queue up. Internal change.
- The macOS app and its project documents use the new AVIDES icon.
- New AVIDES logo and icon set (Windows, macOS, iOS, docs favicon, README banner) with the app window icon.
- `acd oml` now writes STEP, IGES, a 3-view SVG and an OpenVSP script as well as STL, and the report shows the nose-gear load in percent.
- Browser version: AVIDES favicon, home-screen icon (iPad "Add to Home Screen" opens it full screen as an app) and the logo on the loading screen.

### Fixed
- iPad: fix the app exiting at launch (the Metal graphics backend was not enabled) and use the AVIDES app icon.

## [0.6.1] - Installer fix for 0.6.0, native optimizer Pareto fronts, iPad and macOS groundwork, technology factors

v0.6.1 replaces v0.6.0, whose Windows installer could not be built. Everything in 0.6.0 is included. The installer now puts SU2 and Gmsh in their own folders, the app is named AVIDES throughout, the native Rust optimizer handles Pareto fronts, and weight growth margins can be set per project. iPad and macOS support are in progress and do not change the Windows app.

### Added
- Touch mode for iPad (`cfg(target_os = "ios")`, `ACD_UI_TOUCH=1`, or the first touch event): 44 pt hit targets, larger spacing, text, slider rails and always-visible scroll bars, a wider sidebar, and a drawer with a scrim instead of the fixed sidebar when the window is narrower than 820 px (split view, Slide Over down to about 320 pt). The tab bar scrolls and the top bar shortens on narrow windows. Desktop layout is unchanged.
- Touch plots: pinch to zoom, two-finger pan and double-tap reset on the diagram, trade-study and optimizer plots (inline plots leave one-finger drags to page scrolling); tap a diagram curve or the design point to read its values in a readout instead of a hover tooltip; tap to pick a trade-study point or a surface vertex (the surface also pinches, pans and resets by double-tap). Pick radii are tighter for a mouse or Apple Pencil than for a finger. Desktop is unchanged.
- iPad files: projects live in the app Documents folder (shown in the Files app via `UIFileSharingEnabled`) and are managed in an in-app Projects browser (open, new from example, save as, duplicate, rename, delete; project TOML identical to the desktop). Reports are written to `Documents/Reports`. The optimizer, external-tool tabs, \"Optimize\" button, update check and \"Open folder\" are hidden on touch devices, with a \"Runs on a Mac/PC companion\" note on the Reports tab. `ACD_UI_DOCS` overrides the folder on Linux.
- iPad build scaffold: `acd-ios` static library, Xcode project spec in `ios/`, and a macOS CI job that builds for the iPad simulator and uploads a launch screenshot. The desktop app is now a library plus a thin binary.
- macOS foundations: Open/Save/Browse file dialogs on macOS, per-user settings in ~/Library/Application Support/acd, Cmd shortcuts (O open, S save, B sidebar, 1-0 tabs; Ctrl on Windows and Linux), and a macOS CI job that drives the real UI through every tab and saves a screenshot of each (ACD_UI_SHOT_DIR).
- macOS auto-update: the startup check now runs on macOS, picks the arm64 or x64 disk image for this Mac, verifies it against SHA256SUMS.txt, then closes, replaces the app (next to the running copy if writable, else in /Applications), clears quarantine and relaunches. If no folder is writable the disk image is opened for a manual install.
- Native optimizer: Pareto fronts (epsilon-constraint, same output as OpenMDAO) and internal variable scaling, so constrained steps are well conditioned.
- `[technology]` section: structure, propulsion and systems mass factors (composite wing 0.85 to 0.90, Raymer Table 15.4) and a weight-growth margin (Raymer sec. 15.3, 3 to 15 percent) applied inside sizing in Rust and Python, shown in the weight buildup, with an Editor card, help topic, docs page and `examples/technology_trainer.toml`.
- Control surface sizing in the `[stability]` report (design level, no simulation): aileron, elevator and rudder chord ratios and areas from Raymer Table 6.5 and Roskam Part II (overridable), aileron span check against Raymer Fig. 6.3, strip-integral aileron roll power and helix angle against the NACA 0.07 (0.09 fighter) criterion, and the rudder deflection for the 11.5 degree crosswind sideslip. Shown in the CLI, HTML report and `stability.csv`; new example keys in `examples/stability_light.toml`, extended guide page and help topic.
- Native optimizer runs parametric studies (re-optimise per value of a numeric project parameter) with the same output as OpenMDAO.
- `acd oml <project> --out DIR [--class] [--formats] [--guided]` designs an airframe from the solved project and writes STL plus `oml-report.json` and `oml-report.md`; new optional `[oml]` project table holds layout overrides (ignored by the solver and the Python engine).
- `acd-oml`: blended wing body, joined wing and box wing layouts replace the flying-wing and tandem fallbacks. The blended wing body gets a thick lofted centre body (17 % at the centreline, 15 % at the body edge, Torenbeek Sec. 5.5.3) sized from the payload and fuel volume, an outer swept wing and tip fins; the joined wing has a low front wing, a high forward-swept rear wing on a fin and joined tips; the box wing adds vertical tip connectors, gap/span 0.17 and stagger (Raymer ch. 12 and 23, Torenbeek Sec. 6.6).
- `acd-oml` exports: a professional A3 three-view drawing as SVG (top, side, front, optional shaded isometric; outlines, hidden gear, rotor disks with dashed hover ghost, CG and neutral point, MAC, compartments, dimension lines, grid, title block; light and dark themes; `png_ready` for the UI rasterizer) and an OpenVSP `.vspscript` that rebuilds wings, bodies and rotors and writes the `.vsp3` (script only, not run against OpenVSP in CI).
- OpenConcept analysis tool (`openconcept`): electric and series-hybrid-electric propulsion sizing of the sized design. Flies the project's mission with OpenConcept's climb/cruise/descent analysis and reports the battery mass and energy, motor power, mission feasibility, the takeoff-mass delta against the fuel-burning sizing and, for a hybrid at a chosen degree of hybridization, the fuel burn. A screening estimate, see docs/analysis-tools.md for the approximations. Options under `[tools.openconcept]`.
- Performance charts: payload-range diagram (Breguet, from the sized weights) and a specific excess power (Ps) map over altitude and Mach, in the CLI summary, the HTML report (SVG) and as `payload_range.csv` and `ps_map.csv`. See docs/workflow/performance-charts.md.

### Changed
- The app is now named **AVIDES** (Air Vehicle Integrated DEsign Synthesis): window title, header, installer and Start menu entry, report headers, CLI help and user guide. The command-line program stays `acd` and the crates keep their `acd-*` names. The installer folder is now `Program Files\AVIDES`. The GitHub repository moved to `AVIDES`; old links redirect.
- Added a fragment-based changelog: PRs add one file in `changelog.d/` instead of editing `CHANGELOG.md`, and `tools/changelog/collect.py` folds them in at release time. Internal tooling change; no effect on the app.

### Fixed
- The installer now puts SU2 and Gmsh in their own folders (`tools\su2`, `tools\gmsh`) instead of mixing them into `tools`, and the release build no longer depends on GitHub's API rate limit to fetch SU2.

## [0.6.0] - Stability, loads, rotorcraft, requirements compliance and release hardening

This update adds design-level static stability, V-n and gust loads, rotorcraft (vertical-lift) sizing, requirements compliance checks, an analysis-tools framework and many fixes to testing and release packaging. It is numbered 0.6.0 to match the roadmap milestone; installed copies offer it automatically.
### Fixed
- OML landing gear: a wide centre-of-gravity range (cargo aircraft) now lengthens the wheelbase so the nose gear carries between 8 % (aft CG) and 19 % (forward CG) of the weight.

### Added
- First-pass structures: `[structures]` project table and `acd structures project.toml [--json f]` size the wing box bending material (Schrenk lift, inertia relief from wing structure and fuel, shear and bending moment, spar cap area to the larger of yield and ultimate; Nicolai Ch. 19 Example 19.2, checked against its HAARP lift table and 9.2 in2 cap) and a fuselage shell (pressure hoop and bending thickness), at the ultimate factor and limit load factor from `[loads]`. Report-only: first pass, no buckling, torsion or webs; the MYSTRAN and CalculiX hooks remain the higher tier. Example `examples/structures_light.toml`.
- Dymos analysis tool (`dymos`): fuel-optimal point-mass mission (dynamic climb, cruise, loiter, descent with collocation) on the sized design, using the project's polar, installed thrust lapse and segment sfc. Reports fuel per phase, total fuel against the sizing engine's fixed-fraction fuel, time, the optimal altitude/Mach profile and the implied fuel fraction. Performance only. See docs/analysis-tools.md.
- `CONTRACTS.md` and `contracts.yaml` at the repo root: interface contracts for the other tools ALDER and ORION (what AVIDES provides and expects, stability guarantees, requirements with the reason each was added or removed, change log), regenerated nightly by `tools/contracts/gen.py`.
- Propeller design-space sweep (`[sweep]` table, `acd prop --sweep`, Sweep button in the Propeller tab): designs a propeller for every diameter, rpm and blade-count combination and plots efficiency against flyover noise with a Pareto front and a tip Mach limit.
- Optimizer tab: **Engine** selector (OpenMDAO or Native Rust, no Python). The result says when the native optimizer solved it or why the run fell back to OpenMDAO.

### Changed
- Release notes now tell users that the MSI and zip are attached and that installed copies offer the update automatically; RELEASING.md asks for a plain-language summary at the top of each version.

### Added
- Weight and balance (`[balance]`, `examples/balance_light.toml`): component stations (fuselage station or fraction of MAC) for empty-weight groups, crew, payload and fuel tanks, loading sequence and CG envelope over every crew/payload/fuel-burn state (Roskam Part II Ch. 10, Raymer Ch. 15), forward limit from trim (Raymer Eq. 16.7, placeholder Cm_w and tail CL) and aft limit from the minimum static margin; CLI lines, HTML envelope plot, `balance.csv` and a help topic.
- Engine catalog with rubber-engine scaling: a bundled `data/engines/catalog.toml` of real engines (SLS thrust or power, SFC, mass, envelope, each with a source and its approximate fields), `acd engines [--json]`, and `[propulsion] engine = "<id>"` which adds the engine, its scale factor and scaled mass and size to `acd run` and the HTML report (Raymer Eqs. 10.1 to 10.3, Nicolai Eqs. 18.1 to 18.4; report only). Editor picker, help topic, Python mirror (`acd_mdo.engines`), examples `engine_catalog_transport.toml` and `engine_catalog_trainer.toml`.
- `INTERFACE-CONTRACT.md`: what this tool must implement for sibling tools, with reasons, source contract versions and priorities. Maintained by the interface-contracts project; documentation only.
- Propeller: Viterna-Corrigan post-stall extension for the section polar (parametric and XFOIL/CSV tables), which cuts the low-speed thrust error on the 14x13 validation propeller from 36 to 15 percent and the high-J thrust error to about 5 percent.
- Propeller: Du-Selig rotational augmentation (replaces the Snel stall delay) cuts the low-J thrust error on the validation propellers (14x13: 39 to 36 percent, 10x6: 13 to 12 percent), and `acd prop --out` writes `blade.json` (schema `acd-prop-blade/1`, 3D sections with leading/trailing edges) for the OML and rotor tools.
- Public roadmap (Gantt chart) page at `/roadmap/` on the docs site, regenerated every hour (with an hourly change log), PR timeline bars, phase, milestone and per-day charts, epics and PR tables from GitHub PRs, releases and the Queued milestone, with expandable PRs and steps per track, detail panels, dependency arrows, critical path, burn-up, recent activity and a queue table by theme by `tools/roadmap/gen.py` (track plan in `tools/roadmap/tracks.json`).
- Propeller design module (new `acd-prop` crate, `acd prop`, Propeller tab): Adkins-Liebeck minimum-induced-loss design for a thrust or power target, blade-element-momentum analysis with Prandtl tip/hub loss and stall delay (also at zero speed), efficiency maps, constant-speed pitch trim, XFOIL/CSV section polars, tonal (Gutin-checked) and BPM broadband noise, A-weighted flyover, FAR 36 Appendix G and ICAO Annex 16 Chapter 10 checks, and a button that puts the design efficiency into the sizing. Validated against UIUC APC Sport 10x6 and 14x13 data (`docs/propeller-validation.md`).
- Compliance panel (Requirements tab, first view) and `acd compliance project.toml [--format text|csv|json]`: the live compliance matrix with source, basis, required and provided loading (in the display units), a margin bar and pass / sizing / FAIL chips, an "N of M met" header, click a row to open the Editor. New help topic.
- Docs: new pages for the FAR/CS climb gradient and balanced field theory, requirement sets and the Requirements tab, and the program cost model; live optimizer, auto-update (`acd update`), `acd new --requirements` and the `cost` objective added to the workflow, install, CLI and `[mdo]` references; help map rows for the new controls; MSRV 1.89 and the lint gates in the contributing page.
- Docs: status page rows for stability, mission segments, vertical lift, survivability, review packages, traceability, import, scripting, AVL/XFOIL/OpenVSP; mission limits and Import button corrected.
- Vertical-lift sizing core (`acd_core::rotorcraft`) and `acd vtol project.toml [--sweep MIN,MAX] [--json]`: one airframe model with any mix of lifting, tilting and cruise-only rotor groups plus an optional wing, covering helicopters, compound, tiltrotors, tiltwings, lift+cruise eVTOL and multicopters. Hover and climb by momentum theory with figure of merit, edgewise forward flight (Glauert induced, profile, parasite), wing-borne cruise, OEI hover, gross-weight closure with fuel or battery energy, and a disk-loading sweep for the vertical-lift constraint diagram. Examples `examples-vtol/*.toml`.
- Python mirror of the vertical-lift sizing (`acd_mdo.rotorcraft`): strict loader, power cases, weight closure and disk-loading sweep checked against `acd vtol --json` golden fixtures (`tests/data/golden/vtol/`), plus an OpenMDAO problem minimising gross mass over disk loading, wing loading, figure of merit and tip speed: `python -m acd_mdo --vtol project.toml [--sweep MIN,MAX | --optimize]`.
- Rotorcraft requirement sets (`acd_core::rotor_requirements`, data in `data/rotorcraft/requirement_sets.toml`) and `acd vtol --requirements SET[:CLASS]` (`list` prints them): FAR 27.49 hover ceilings, FAR 29 Category A/B OEI climb (29.67) and hover (29.49) values verified against the eCFR text; ADS-33E / military hover-OEI and EASA SC-VTOL / powered-lift classes are marked placeholder.
- Tilt-conversion corridor, NDARC-style `[[mission]]` segments and rotor sanity checks (`acd_core::rotorcraft_ext`): feasible nacelle-tilt range per airspeed from wing-lift plus rotor-thrust force balance (optional `[wing] cl_max`), power vs speed, stall-limited minimum speed, mission fuel/energy closure, and `C_T/sigma` and tip-Mach warnings; `acd vtol project.toml --corridor` prints the corridor table.
- Native optimizer now handles the cost-per-aircraft objective (DAPCA IV) and `multistart`, matching OpenMDAO on every example.
- Native Rust optimizer (new `acd-opt` crate, no Python): an SLSQP-class SQP solver (damped BFGS, elastic active-set QP, L1 merit line search), written from scratch, plus `acd_mdo::native`, which solves the sizing problem (W/S and loading, any blend of takeoff/empty/fuel weight, wing area and installed thrust, all methods and layouts, weight closure) with fourth-order central-difference gradients. Select it with `engine = "native"` in `[mdo]` (or `--set engine=native`); runs it cannot do yet (extra design variables, geometry, Pareto, parametric, multistart, cost objective, other optimizers) fall back to Python and the result carries `native_fallback` with the reason. Reaches the same optimum as OpenMDAO on every example, and works without Python, which is what iOS needs.
- Native optimizer supports `design_variables` on any numeric project parameter (SI bounds), scaled to [0, 1] internally; wing-geometry variables and bounds written with units still use OpenMDAO. Matches OpenMDAO on the examples.
### Fixed
- Added the missing parity fixture for `examples/stability_light.toml`, which kept the engine CI job red.
### Changed
- Examples: every conventional-layout example project now carries a `[stability]` table (class, wing geometry, CG set for about 10 percent static margin; 15 percent for UAS), so its reports include the static stability section. Geometry is placeholder.
- CI: heavy jobs (tests, lint, engine, perf, packaging) skip draft pull requests and run when a PR is marked ready; engine and perf runs cancel when superseded. Drafts no longer send failure emails.

### Added
- First-look community noise and emissions, report only: `acd environment project.toml` with an optional `[environment]` table prints mission CO2 (3.16 kg/kg Jet A, EIA cross-check; grid intensity for electric), fuel and CO2 per tonne-km, ICAO reference-cycle LTO NOx (cycle times and power settings from 40 CFR 1031.140(e), turbofan and turboprop) and a subsonic jet noise estimate (Lighthill eighth-power law with K from NASA TM X-68059, St = 0.2 peak frequency, spherical spreading, ISO 9613-1 absorption checked against ISO 9613-2 Table 2, IEC 61672-1 A-weighting checked against Table 3). Every formula is cited in the code docs and reproduced in a unit test. Removed as unverifiable: propeller noise (tip-Mach scaling with its 70 dBA anchor and exponents; detailed propeller acoustics is in `acd-prop`), the EPNL = LAmax + 13 rule, the supersonic jet transition (no jet noise is reported above exit Mach 1), the typical class NOx emission indices and the SFC-based LTO fuel flows (you supply ICAO databank fuel flows and indices), the 3.10 kg/kg avgas factor (you supply it) and the default 3 dB directivity. Docs: `[environment]` in the project-file reference and `acd environment` in the CLI reference.
- Engineering notation: new central symbol table `acd_core::symbols` (key, TeX-style markup, name, unit, group) used by the full design report and available to the UI. Reports show real subscripts, superscripts and Greek letters (C_D0 as C with subscript D0, C_Lα, Λ_LE, η_p, m²): HTML sub/sup, PDF with the Symbol font, LaTeX math, and Unicode in Excel. A nomenclature table of about 140 symbols follows the executive summary.
- Full engineering design report (`acd run project.toml --full`, also `acd report`, `--format full`, and a checkbox on the UI Reports tab): a NASA/AIAA-style conceptual design report with 20 numbered sections and 3 appendices (requirements with compliance and traceability matrices, mission, configuration trade across every arrangement, constraint analysis with per-requirement derivations and all textbook methods overlaid, sizing closure history, aerodynamics, propulsion maps, weights and loading, stability, performance, loads, geometry, cost, MDO and Pareto, sensitivities and Monte Carlo uncertainty, risk register, validation, references, complete input listing). Writes `design_report.html` (contents sidebar, SVG figures), `design_report.pdf` (numbered tables and figures, contents with page numbers), `design_report.tex` (pgfplots figures, bibliography; needs a LaTeX install to build) and `design_report_data.xlsx` (every table and figure series as a sheet). About 2,500 tabulated values per example. Sections for modules still in progress (OML, loads, rotorcraft, compliance, review packages) show hooks that fill in when those land.
- Rust and UI access to the OpenMDAO analysis tools: `acd analyze --list` and `acd analyze NAME project.toml [--json] [--python PATH]`, `acd_mdo::list_tools` / `run_tool`, and an "OpenMDAO analysis tools" group on the Tools tab (availability, background Run, key numbers in the active unit system, tables, warnings, and a button that copies a tool's suggested values such as `aero.k1` into the project). The project now keeps its `[tools]` table through load and save. Tools registered in Python appear without further Rust changes; help topics added.
- pyCycle analysis tool (`python -m acd_mdo --tool pycycle`): a turbojet cycle deck matched to the sized thrust, run off-design over altitude and Mach for a thrust-lapse and TSFC table compared with the project's lapse model and mission sfc.
- New `acd-oml` crate: automatic layout from the sizing result to an outer mold line. Wing and tail planform (Korn sweep, Mach-angle sweep, Raymer tail volumes), NACA sections with thin-airfoil camber, fuselage with compartments (Raymer Table 6.3), engines, inlets and nacelles, rotors (tilt and lift), landing gear (Raymer ch. 11), fuel volume, mass and balance with the wing placed for the static margin, area rule, triangle meshes and STL export.
- Propulsion integration first look: `acd install project.toml [--json]` with a new `[installation]` project table (report only, jets). Installed thrust losses at chosen flight conditions from inlet ram recovery (MIL-E-5008B reference, duct recovery), bleed and power extraction, nozzle losses and nozzle drag (Raymer Ch. 13, Eqs. 13.5 to 13.8) with the resulting installed SFC; inlet capture and nozzle exit area from engine mass flow and Mach (Raymer Ch. 10, Eqs. 10.16 to 10.19); rubber-engine scaling of a reference engine's thrust, weight, length, diameter, SFC and mass flow (Eqs. 10.1 to 10.3). Spillage and trim drag are not modelled. Example: `crates/acd-core/tests/data/installation_fighter.toml`.
- OpenMDAO analysis tools framework (`python -m acd_mdo --tools`, `--tool NAME project.toml`, stdin requests with a `tool` key) and the first tool, OpenAeroStruct: coupled aero-structural wing analysis and twist/thickness optimization on the sized design, reporting k1, span efficiency, cruise L/D, deflection and a wing mass per area to compare with the sizing assumption. The Python loader now accepts the `[tools]` table. See docs/analysis-tools.md.
- Compliance matrix: every requirement traced to its source and checked against the solved design point, with required and provided loading, margin and pass / sizing / FAIL status. Replaces the traceability table in the PDF buildup and HTML reports and the Excel "Requirements" sheet (now "Compliance").
- Requirements traceability in the reports (PDF buildup, HTML and Excel "Requirements" sheet): each constraint with the requirement it traces to, the source document, paragraph and PDF page, and whether the value is spec, derived, program-defined or a regulation named in the constraint.
- Design-level static stability (`[stability]` project table, `examples/stability_light.toml`): tail areas from volume coefficients (Raymer Table 6.4), neutral point (Raymer Eq. 16.9 with a Munk fuselage term), static margin, aft CG limit, Cm-alpha, Cn-beta and Cl-beta, checked against Raymer, Nicolai and MIL-HDBK-1797 ranges. Shown in the CLI, the Diagram tab, HTML, PDF, XLSX and `stability.csv`; report only. Cross-checked against AVL (neutral point 0.568 vs 0.571 MAC). New guide page and help topic.
- Docs: audit against v0.2.4 (status page, project-file reference for climb gradient, balanced field, `thrust_factor`, `engines_total`, `[aero_buildup]`, `[aero_cfd]`, `[component_weights]`, `[mdo.cost]`, FAR/CS section in the constraints theory, Requirements tab in the tour).
- AVL vortex-lattice and XFOIL airfoil tools (`acd tools run avl|xfoil`, Tools tab): AVL gives the neutral point, static margin, CL-alpha, Cm-alpha, Cn-beta, Cl-beta and damping derivatives of the sized wing with tails sized from volume coefficients; XFOIL gives CL-max, lift slope, zero-lift angle, minimum drag and moment of the wing section at the cruise Reynolds number. New `[tools.inputs]` keys (tail volumes, tail arm, cg_frac_mac, dihedral, airfoil_naca) and `[tools.airfoil]`. Verified against AVL 3.40 and XFOIL 6.99 runs; neither is bundled yet.
- Flight loads, first piece: `[loads]` project table and `acd loads project.toml [--json f]` give the V-n diagram at the sized design point: maneuver envelope with limit and ultimate load factors by category (Raymer Table 14.2), discrete-gust lines with the gust alleviation factor Kg (Raymer Eqs. 14.4 to 14.8, Nicolai Eqs. 19.1 and 19.2; checked against Nicolai's Ch. 19 worked example), VA, VB, VC and VD, and which case drives. Example `examples/loads_light.toml`.
- CI: Docs gate check (code changes need a `docs/` change or the `docs-none` label); the guide site now redeploys on every merge to main.
- Review packages: `acd review --pdr|--cdr project.toml --out DIR [--class fighter]` builds a PDR or CDR document package (Markdown, HTML with the constraint diagram, PDF, SVG, requirements-trace CSV, plus the buildup PDF) structured after the public NASA PDR template and AFSC technical-review outcomes: requirements traceability to the library, sizing results, mass buildup, mission, generated risk and open-item list, entry and exit criteria checklist, and action-item placeholders. Report tab buttons "Write PDR package" and "Write CDR package".
- Python scripting API (`acd_mdo.api`: load, size, constraint analysis, optimize, parallel sweeps, CSV/JSON helpers, `run_cli`) and a plugin SDK (`acd_mdo.plugins`: custom aero models, weight models, constraint kinds and mission segments from `.py` files via `--plugin`, `ACD_PLUGIN_DIR` or `%APPDATA%/acd/plugins`, selected in `[mdo.plugin]`; Python engine only). See docs/reference/scripting.md and examples/scripting/.
- App: "Import model…" and an Import button next to the project path load an AVL, OpenVSP or XFLR5 model as a starter project (same importer as `acd import`).
- Military extras (report only, public sources): an optional `[survivability]` section gives a first-look radar cross section from simple shapes (plate, cylinder, sphere, dihedral, edges, inlet, external stores) with aspect-dependent dBsm, shaping and RAM credits, detection range scaling with RCS^(1/4) and an optional IR intensity; `[[stores]]` sizes the weapons bay (length, width, volume), the external drag area and delta CD0, and the total store mass from a built-in table of public AIM-9X, AIM-120C, Mk-82, GBU-12 and JDAM dimensions. Shown in the CLI, the HTML report and two editor sections with help topics; neither feeds the sizing or the optimizer. Example: `examples/military_extras_fighter.toml`.
- The Windows installer and zip now also ship AVL 3.40 and XFOIL 6.99 (GPL, separate executables under `tools\avl` and `tools\xfoil`, optional "AVL and XFOIL" MSI feature), built from the MIT source archives by `packaging/windows/build-avl-xfoil.sh` in CI with the same headless smoke test the app uses; licence text and source offer in `tools\THIRD-PARTY-AVL-XFOIL.txt`.
- Model import (`acd import model.avl|.vsp3|.xml --out project.toml`, new `acd_tools::import` module): reads an AVL, OpenVSP or XFLR5 plane model and writes a runnable starter project with `[tools.inputs]` and `[stability]` filled from the imported wing, tail areas, tail arm and CG. AVL is verified by round-tripping the program's own AVL generator; the OpenVSP and XFLR5 importers are experimental (written from the documented structure, not checked against real files). No UI button yet.
- Mission editor: new climb (Raymer Eqs. 6.9/6.10), combat and hover segments in Rust and Python, a one-click preset palette, drag-to-reorder rows and a mission profile sketch. New example `mission_segments.toml`.
- OpenVSP tool hook (`acd tools run openvsp`): writes an OpenVSP script for the wing, tails and a simple fuselage, runs it with `vspscript`, and reports wetted area per component, `wetted_area_ratio` (S_wet / S_ref, for `[aero_buildup]`) and STEP, STL and `.vsp3` exports. Partly verified: the script follows the OpenVSP API documentation but was not run against OpenVSP.
- macOS: tool discovery finds SU2 and Gmsh bundled in the app (`Contents/Resources/tools`) and in `/opt/homebrew/bin` and `/usr/local/bin`; `packaging/macos/bundle-tools.sh` downloads the official SU2 (x86_64, runs under Rosetta) and native Gmsh builds for the app bundle.
- Subsystems first look, fuel system (report only): `[subsystems]` project table and `acd subsystems project.toml [--json]`. Fuel tank volume from fuel mass and density (Raymer Table 10.5 grades, 15 degC), usable fractions by tank type (85/92/77/83 percent), expansion and trapped-fuel allowances, tank burn sequence with the fuel CG at each burn fraction and the CG travel, fuel pump capacity (1.5 times maximum fuel flow, Roskam Part IV Eq. 5.1) and fuel-system weight by Raymer Eqs. 15.34/15.53 and Roskam Part V Eqs. 6.15/6.23. Fuel and takeoff mass default to the sized design point. Example: `examples/subsystems_light_twin.toml`.
- Subsystems first look, electrical and hydraulic power budgets (report only): `[subsystems.electrical]` takes loads in VA by flight phase (Roskam Part IV Fig. 7.4 style) and reports peak and essential load, generators needed and installed (one spare), battery for the essential load and system weight by Raymer Eq. 15.39 and Roskam Part V Eq. 7.15; checked against the DC-10 load tables in Roskam Part IV (totals 69,800, 143,700 and 140,000 VA, two 90 kVA generators for the peak and three installed). `[subsystems.hydraulics]` sums flow demands by phase (peak in landing, Roskam Part IV section 6.2), sizes pumps with one failed, gives hydraulic and shaft power and the weight by Raymer Eq. 15.38 or 15.55.
- Subsystems first look, thermal management (report only): `[subsystems.thermal]` sums waste heat from sources (`Q = P (1/eta - 1)`, Raymer Ch. 20: about 2 percent lost in a motor controller) and a battery pack (heat-up over a hover leg and time to the temperature limit), then sizes a ram-air heat exchanger from the effectiveness relation at the ISA (plus offset) air temperature with ram rise: cooling air flow, UA, face and inlet capture areas, momentum cooling drag compared with Raymer's 6 percent of thrust, and the fan power needed with no ram. Example: `examples/subsystems_evtol.toml`.
- Requirements tab: browse the requirements library by aircraft class with each requirement's wording, values, basis (spec, book, derived, program-defined), source paragraph and page with the quoted text, the definitions it follows, and the constraint it maps to, marked when the open project already has one. Also lists definitions, textbook typical values and the source documents.

### Changed
- Examples: every conventional-layout example project now carries a `[stability]` table (class, wing geometry, CG set for about 10 percent static margin; 15 percent for UAS), so its reports include the static stability section. Geometry is placeholder.
- CI: heavy jobs (tests, lint, engine, perf, packaging) skip draft pull requests and run when a PR is marked ready; engine and perf runs cancel when superseded. Drafts no longer send failure emails.
- Release notes now tell users that the MSI and zip are attached and that installed copies offer the update automatically; RELEASING.md asks for a plain-language summary at the top of each version.
- `acd new --class fighter|uas-tactical --requirements mil3013` now lengthens the preset's takeoff distance to the first value that solves (fighter 1500 to 1800 ft, UAS tactical 492 to 700 ft) and says so, instead of writing a project that cannot be solved.

### Fixed
- Added the missing parity fixture for `examples/stability_light.toml`, which kept the engine CI job red.
- `acd run` now names the constraint(s) no swept wing loading can satisfy when a project is infeasible, instead of a generic message.
- Non-finite inputs (`inf`, `NaN`, `1e999` as a number or a quantity string such as `"inf kg"`) are rejected with a clear error instead of solving to `inf`.
- Editor "Requirements sets" menu: the FAR 25 engine-count buttons now sit under the FAR 25 label rather than under the FAR 23 row.
### Changed
- `acd new --class fighter|uas-tactical --requirements mil3013` now lengthens the preset's takeoff distance to the first value that solves (fighter 1500 to 1800 ft, UAS tactical 492 to 700 ft) and says so, instead of writing a project that cannot be solved.
- `acd-oml` STEP (AP214 `FACETED_BREP`, one closed solid per part, mm) and IGES (Entity 128 triangle patches, surface set) exports. Both are faceted, not smooth splines. Verified by loading in OpenCASCADE (solid count, volume and area equal the mesh). Fixes mesh winding: tip and body end caps and horizontal surfaces were inside-out and fins had an open root, so the OML meshes are now watertight with outward normals.
- Analysis tools write OpenMDAO output (coloring files, recordings) to a temporary folder instead of a `<script>_out` folder in the working directory.
- Historical aircraft database (new `acd-fleet` crate and `data/aircraft/aircraft.toml`, 450 aircraft from GA to tiltrotors, every entry with its source). `acd fleet list|stats|regress|check` lists and filters the fleet, prints per-class loading statistics, fits log-log or linear regressions with R2, residual sigma and 95 percent prediction bands (for example We/W0 against W0, as in Raymer and Roskam), and shows where a project's sized design sits (percentile, z-score, nearest peer). Values are approximate public data (Wikipedia, CC BY-SA 4.0): verify before relying on them. Build scripts and spot checks are in `tools/aircraft_db`.
- Design versioning (new `acd-versions` crate): snapshots in `<project>.acd-snapshots/` (project text, name, note, tags, parent for branching, and the solved result so comparing needs no re-solve), a structured diff of two projects (parsed values, so formatting, comments and units written in the file never show; constraints matched by name), a result diff (objective, masses, W/S, T/W, per-constraint margins, driver changes, component masses, with percentages) and a "what caused this" attribution that replays each changed input from A to B and from B to A and reports the interaction residual.
- CLI: `acd snapshot save|list|show|restore|delete|rename|tag|resolve` and `acd diff a.toml b.toml` / `acd diff project.toml@name project.toml@name2 [--json|--markdown|--why]`. Restoring keeps unsaved work as an automatic snapshot first.

## [0.2.4] - Auto-update, SU2 CFD polar and FAR 23.67 one-engine-inoperative climb

### Added
- The installer and zip now ship SU2 and Gmsh under `tools\su2` and `tools\gmsh` (an optional "CFD tools" feature in the MSI), fetched at release time by `packaging/windows/fetch-cfd-tools.ps1` (Gmsh pinned by SHA-256, SU2 resolved from its GitHub release, hashes recorded in `tools\THIRD-PARTY-NOTICES.txt`). They are separate programs run as external executables (SU2 LGPL-2.1, Gmsh GPL-2.0-or-later); a program on PATH or a configured path still wins. The CI install test checks that `acd tools detect` finds the bundled SU2.
- Help topic for the program cost model (DAPCA IV) behind the "Program cost" editor rows.
- CFD response surface for the optimizer: `acd tools su2-doe project.toml --points 20` runs SU2 over a Latin-hypercube of aspect ratio, leading-edge sweep and thickness, fits a quadratic surface of CD0 and K1 and prints an `[aero_cfd]` block with `[aero_cfd.surrogate]`. When the optimizer varies wing geometry, the surface replaces the analytic CD0/K1 scaling and the wave-drag term (Python engine; Rust validates the table). `acd tools run su2 --deck-only` and the Tools tab now honour `[tools.cfd]`.
- Editor section "CFD drag polar" for `[aero_cfd]`, and on the Tools tab SU2 gets "Apply the fitted polar to the project when a run finishes" (on by default) plus an "Apply to project now" button: one click runs SU2 and feeds the constraint diagram and optimizer. New help topic.
- `[aero_cfd]` project table (cd0, k1, optional cl_alpha_per_deg and source) takes the CFD polar from the SU2 tool as the sizing polar in the constraint diagram, Pareto sweep and OpenMDAO engine (Python parity and golden fixture included); `acd tools run su2` prints the block to paste.
- SU2 CFD tool hook (`acd tools run su2`, Tools tab): builds a half wing from the sizing result, meshes it with Gmsh, runs `SU2_CFD` (Euler) at the angles in `[tools.cfd] alphas_deg`, and fits the CFD polar (CD0, k1, CL-alpha, Oswald e). Both programs run as separate executables; SU2 is not bundled. Partly verified: the Gmsh half ran for real, the solver half is tested against SU2's documented option and history names.
- Auto-update from GitHub Releases (new `acd-update` crate): the UI checks at startup (opt-out), shows the release notes and the checks-passed status, and installs only if the user accepts; the download is verified against `SHA256SUMS.txt`, installed (MSI or zip) and the app restarts. CLI: `acd update [--install] [--startup-check on|off]`.
- FAR 23.67 one-engine-out climb: `climb_gradient` accepts `stall_rate_coefficient` (rate of climb = c Vso², 0.027 for the light twin), with `acd new --requirements far23 --twin` and a "twin piston" editor button adding the case (Roskam Part I Sec. 3.4.5).

## [0.2.3] - Balanced field length

### Added
- Balanced field length constraint (`type = "balanced_field"`, FAR 25.113 style) by Torenbeek's quasi-analytical continued-takeoff expression (Eqs. 9.9 to 9.11): takeoff run plus the air distance to 21 m at the one-engine-out gradient, solved for the thrust loading at V2. Editor form, help topic and Python parity included; the tactical airlifter example has a 9000 ft case.

## [0.2.2] - FAR 23/25 presets, program cost editor and lint gates

### Added
- FAR 23 and FAR 25 requirement presets in the CLI and editor (#39, #40).
- Editor section "Program cost" for the `[mdo.cost]` inputs (quantity, flight-test aircraft, wrap rates, engine and avionics cost, factors), so the cost objective no longer needs hand-edited TOML.

### Changed
- Code is formatted with rustfmt and clean under clippy `-D warnings`; the rustfmt, clippy and MSRV CI jobs are now gates (MSRV is 1.89, set by the dependencies).

## [0.2.1] - Live optimizer, cost model and FAR 25 groundwork

### Added
- The OpenMDAO tab and the top-bar Optimize button run the engine live: stage, job count, objective trace and the design point found so far appear while it works, and Cancel stops the engine instead of ignoring its answer.
- Climb-gradient constraint (`type = "climb_gradient"`) for the FAR 25 climb rules (second segment, approach climb, landing climb): gradient flown at a multiple of the configuration's stall speed, with `engines_total` for one-engine-out cases. Editor form, help topic and Python parity included; the tactical airlifter example carries the three FAR 25 cases (Roskam Part I Sec. 3.4.6).

### Changed
- CI pins ruff to 0.17.7 so new lint rules cannot break unrelated pull requests.

### Fixed
- OpenMDAO `cost` objective: the jet engine cost coefficient is 3112 as printed in Raymer Eq. 18.8 (p. 697), not 1548; Python now agrees with the Rust cost model (#20).
- Release package: ships the current README, CHANGELOG.md and the `docs/` folder, and no longer includes
  a stray empty `scipy` wheel or `__pycache__` folders (#75).
- The bundled engine no longer writes `__pycache__` into the install folder, so uninstalling the MSI removes it completely.
### Changed
- CI pins ruff to 0.17.7 so new lint rules cannot break unrelated pull requests.
### Added
- Roskam Part I method overlay (`method = "roskam"`): FAR 23 propeller takeoff (TOP23, Eqs. 3.2 to 3.6) and landing (Eq. 3.14), FAR 25 jet takeoff field length (Eq. 3.8) and landing (Eq. 3.16), verified against the book's worked examples; Python parity, help topic and docs (v0.3.0).
- Docs: methods page lists the Raymer and Nicolai overlays as implemented.
- The OpenMDAO tab and the top-bar Optimize button run the engine live: stage, job count, objective trace and the design point found so far appear while it works, and Cancel stops the engine instead of ignoring its answer.
- Climb-gradient constraint (`type = "climb_gradient"`) for the FAR 25 climb rules (second segment, approach climb, landing climb): gradient flown at a multiple of the configuration's stall speed, with `engines_total` for one-engine-out cases. Editor form, help topic and Python parity included; the tactical airlifter example carries the three FAR 25 cases (Roskam Part I Sec. 3.4.6).
- `acd new --class <c> --requirements far23 [--turbine]` and an editor menu entry add the legacy FAR 23 climb cases (23.65 climb 1:12, 23.77 balked landing 1:30, and for turbines the 5,000 ft / 81 F cases). Engine-out rules are not added.
- `acd new --class <c> --requirements far25 --engines <2-4>` and a matching editor menu add the FAR 25 climb cases (second segment, en-route, approach climb, landing climb) with the gradients for the engine count.

### Fixed (v0.2.0)
- Physically invalid inputs are rejected at load with the field name, in Rust and the Python engine: fixed mission fraction outside (0, 1], `fuel_reserve_factor` below 1, non-positive `wing_mass_per_area`, propeller `eta` outside (0, 1], CLmax above 10, non-positive sfc (#95).
- Statistical weight models (Raymer, Roskam, BWB) no longer report negative engine or tiny wing masses: the regression empty weight is split into plain wing and engine estimates (kept positive) plus "other" (#70).
- Unknown keys in project files are rejected by name (#71).
- Infeasible projects exit non-zero with a reason; payload, engine_specific, cl_max and cruise Mach are validated (#72).
- Sidebar sliders show their full labels above a full-width track; the Buildup tab now has a stacked mass bar, per-item share bars and margin bars (#73).
- `acd run` validates `--format` and `--pareto` before solving; the thread count honours RAYON_NUM_THREADS (#75).
- `acd pareto | head` exits quietly on a closed pipe (#74).

## [0.2.0] - Methods, requirements library and component weights

### Added
- Climb-gradient constraint (`type = "climb_gradient"`) for the FAR 25 climb rules (second segment, approach climb, landing climb): gradient flown at a multiple of the configuration's stall speed, with `engines_total` for one-engine-out cases. Editor form, help topic and Python parity included; the tactical airlifter example carries the three FAR 25 cases (Roskam Part I Sec. 3.4.6).
- Tier 2 drag polar buildup module (`acd_core::aero_buildup`, Python mirror `acd_mdo.aero_buildup`): component skin
  friction and form factors (Raymer Eqs. 12.26 to 12.33), rough-skin cutoff Reynolds number, wing wetted area, Oswald
  efficiency (Eqs. 12.47 to 12.49) and Korn/Lock wave drag. Optional `[aero_buildup]` project table replaces `aero.cd0` and `aero.k1` (areas as ratios to wing area; example `aero_buildup_fighter.toml`), mirrored in the OpenMDAO engine (#18).
- `acd new --class <c> --requirements mil3013` and an "Apply MIL-STD-3013 definitions" menu in the editor's Constraints card: takeoff (50 ft obstacle, 1.10 Vs liftoff), landing, ceilings (rate of climb), maximum speed and sustained turn are replaced by the specification's definitions, keeping your distances, altitudes and Mach numbers. If that leaves no feasible design, the message says which takeoff distance first works.
- Docs: theory page section on the `[aero_buildup]` drag polar and its coupling to the MDO geometry variables (#18).
- OpenMDAO engine: with both `[aero_buildup]` and `[mdo.geometry]`, the geometry variables drive the component buildup: wing thickness and sweep feed the wing components' form factor (`wing_components` option), aspect ratio and sweep feed `k1`, replacing the `geometry_scales` shortcut for cd0 and k1 (#18, #23). Python only.
- Optional `[component_weights]` project section (`method`, `from_sizing`, `[component_weights.inputs]`) wires the Tier 2 component buildups (Raymer GA, transport, fighter, Roskam Part V, Torenbeek, Nicolai) into the solve: grouped table in `acd run`, a "Component weight buildup" section in the html, pdf, xlsx, csv and json reports, a Buildup tab card and a help topic. Example: `examples/component_weights_gaa.toml`. The Python engine accepts and ignores the key.
- Cost objective for trade studies: Raymer's modified DAPCA IV (Ch. 18, Eqs. 18.1 to 18.9) as `acd pareto --objectives w0,cost` and a Cost choice on the Trade study tab, reading the same `[mdo.cost]` options as the Python engine. The cost is a ranking number in 2012 dollars.
- `acd new --class <c> --requirements mil3013` and an "Apply MIL-STD-3013 definitions" menu in the editor's Constraints card: takeoff (50 ft obstacle, 1.10 Vs liftoff), landing, ceilings (rate of climb), maximum speed and sustained turn are replaced by the specification's definitions, keeping your distances, altitudes and Mach numbers. If that leaves no feasible design, the message says which takeoff distance first works.
- Buildup tab: methods-compared table with objective bars and deltas against the primary method (#14, v0.2.0).
- Tier 2 drag polar buildup module (`acd_core::aero_buildup`, Python mirror `acd_mdo.aero_buildup`): component skin
  friction and form factors (Raymer Eqs. 12.26 to 12.33), rough-skin cutoff Reynolds number, wing wetted area, Oswald
  efficiency (Eqs. 12.47 to 12.49) and Korn/Lock wave drag. Optional `[aero_buildup]` project table replaces `aero.cd0` and `aero.k1` (areas as ratios to wing area; example `aero_buildup_fighter.toml`), mirrored in the OpenMDAO engine (#18).
- `Library::constraints_for(class, Program)` turns a class's MIL-STD-3013 requirement set into solver `[[constraints]]` TOML; all 40 Appendix B mission profiles are now in the library. (v0.2.0)
- Requirements library: 105 textbook-sourced typical values by class (Raymer, Roskam Part I, Mattingly, Nicolai), each with locator and verbatim quote. (v0.2.0)
- Per-constraint `thrust_factor` (part throttle, e.g. military vs maximum power) and `engines_total` (one engine inoperative: the surviving engines give (n-1)/n of the thrust), in Rust and the Python engine, with example `fighter_oei.toml` (v0.2.0).
- Military requirements library (`acd-requirements`, `data/requirements/`): 40+ sourced rules from MIL-STD-3013 and JSSG-2001B (takeoff, landing, climb, ceilings, maneuver, reserves, atmospheres, fuels, weights, carrier criteria), 37 Appendix B mission profiles and per-class requirement sets, with page-and-quote citations verified by tests. See `docs/military-requirements.md`. (v0.2.0)
- OpenMDAO `cost` objective: unit cost per aircraft (RDT&E plus flyaway over the production run) from Raymer's modified
  DAPCA IV (ch. 18, Eqs. 18.1 to 18.9), optionally blended with other objectives. Options in `[mdo.cost]`: quantity,
  flight test aircraft, max speed, wrap rates, material factor, engine and avionics cost. Python engine only for now (#20).
- Layouts: joined wing and box wing (`layout = "joined_wing"`, `"box_wing"`), with Torenbeek-sourced
  induced-drag and structure factors (placeholders marked), help topics, examples and Python parity. (v0.5.0)
- UI: top-bar **Optimize** button starts the OpenMDAO optimizer in the background from any tab and shows
  progress; cancel stays on the Optimizer tab. (v0.3.0)
- Tier 2 component weight buildups: new `component_weights` module with Raymer's
  general-aviation (Eqs. 15.46 to 15.59) fighter/attack (Eqs. 15.1 to 15.24) and cargo/transport (Eqs. 15.25 to 15.45)
  equations; Roskam Part V chapter 5 structure weights (Eqs. 5.2 to 5.43: wing, empennage, fuselage,
  nacelles, landing gear for twin propeller, jet transport and fighter classes); Nicolai and Carichner
  chapter 20 (section 20.2.1 Eqs. 20.1 to 20.68 for conventional metal aircraft and 20.2.2 Eqs. 20.69 to
  20.81 for light utility aircraft); Torenbeek, *Advanced Aircraft Design* (2013) chapter 8 jet transport
  empty weight (Eqs. 8.1 to 8.10, SI inputs, plus the section 8.5 thrust and fuel relations). (v0.2.0)
- Raymer method overlay (Aircraft Design: A Conceptual Approach, 6th ed., ch. 5): takeoff by the takeoff
  parameter (curves digitised from Fig. 5.4) and landing by Eq. 5.11. Select it as `method = "raymer"`.
  (v0.2.0)
- Nicolai method overlay (Fundamentals of Aircraft and Airship Design Vol. 1, ch. 6): takeoff Eq. 6.3 and
  landing Eq. 6.5. Select it as `method = "nicolai"`. (v0.2.0)
- Releases are published automatically when a version bump merges to `main` (`auto-release.yml`): it
  creates the tag and GitHub Release from the CHANGELOG section and runs the Release workflow.

### Changed
- CI pins ruff to 0.17.7 so new lint rules cannot break unrelated pull requests.

### Fixed
- Obstacle-clearance takeoff with a liftoff speed below 1.15 Vs was always reported impossible; the transition is now flown at no less than 1.15 Vs.
- Release package: ships the current README, CHANGELOG.md and the `docs/` folder, and no longer includes
  a stray empty `scipy` wheel or `__pycache__` folders (#75).
- The bundled engine no longer writes `__pycache__` into the install folder, so uninstalling the MSI removes it completely.
- Live optimizer: cancelling or finishing a run no longer leaves the Rust caller waiting on pipes held open by worker processes (workers are terminated, the process tree is killed, pipe reads time out); the bridge tests and the CI step have hard timeouts (#24).
- Statistical weight models (Raymer, Roskam, BWB) no longer report negative engine or tiny wing masses: the regression empty weight is split into plain wing and engine estimates (kept positive) plus "other" (#70).
- Unknown keys in project files are rejected by name (#71).
- Infeasible projects exit non-zero with a reason; payload, engine_specific, cl_max and cruise Mach are validated (#72).
- Sidebar sliders show their full labels above a full-width track; the Buildup tab now has a stacked mass bar, per-item share bars and margin bars (#73).
- `acd run` validates `--format` and `--pareto` before solving; the thread count honours RAYON_NUM_THREADS (#75).
- `acd pareto | head` exits quietly on a closed pipe (#74).

## [0.1.1] - Packaging fix

### Added
- OpenMDAO engine parity with the Rust solver for hot-day (ISA offset), obstacle-clearance takeoff,
  Mattingly landing and disabled constraints.
- Validation suite extended with Raymer and Nicolai textbook examples.

### Fixed
- Windows release: the bundled Python could not import the engine (the embeddable build ignores
  `PYTHONPATH`), which failed the packaging step. The engine folder is now listed in the `._pth` file.

## [0.1.0] - Constraint diagram MVP

First release: Windows only, free and open source (MIT).

### Added
- `acd-core`: constraint-diagram engine on the Mattingly master equation (ISA atmosphere, jet and
  propeller lapse models, cruise, turn, climb, specific excess power, takeoff roll, landing roll
  and stall constraints with clean, takeoff and landing configurations), parallel wing-loading
  sweep, weight surface and minimum-weight design point.
- Method overlays: Mattingly, Torenbeek and Loftin constraint formulations.
- Aircraft class templates (fighter, trainer, transport, bomber, patrol, tactical/MALE/HALE UAS,
  light) with a requirement library, and layout models (canard, tandem, flying wing, blended wing
  body, twin boom, STOL, VTOL variants).
- Statistical empty-weight models (Raymer, Roskam) beside the simple fractions model.
- `acd` command line: run a project, export results, Pareto studies and tool runs.
- `acd-ui` desktop app: live sliders, background solve, method overlay, 3D weight surface with
  point picking, trade study, report and optimizer tabs.
- `acd-report`: PDF and Excel buildup reports, plus HTML, JSON and CSV.
- `acd-mdo` and the Python/OpenMDAO engine: gradient-based optimization, multistart, Pareto
  fronts, parametric studies, post-optimal sensitivities and a parity check against the Rust solver.
- `acd-tools`: adapters for ASWING, DUST, MBDyn, MYSTRAN and CalculiX.
- Wing geometry (aspect ratio, sweep, thickness) as optimizer design variables with exact gradients,
  Korn wave drag and geometry-scaled weights (scalings flagged for verification against Raymer).
- Hot-day, landing-roll and obstacle-clearance takeoff physics in the Rust engine.
- In-app help: topic table, tooltips, searchable guide window, themes.
- Validation suite against Mattingly and Sadraey worked examples, and a performance budget
  (16 ms single-thread live solve) enforced in CI.
- Windows release pipeline that bundles a private Python/OpenMDAO runtime.
- Release management: changelog, versioning policy (`RELEASING.md`), pull request template.

[Unreleased]: https://github.com/BennyGodwinM/AVIDES/compare/v0.6.3...HEAD
[0.6.3]: https://github.com/BennyGodwinM/AVIDES/compare/v0.6.2...v0.6.3
[0.6.2]: https://github.com/BennyGodwinM/AVIDES/compare/v0.6.1...v0.6.2
[0.6.1]: https://github.com/BennyGodwinM/AVIDES/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/BennyGodwinM/AVIDES/compare/v0.2.4...v0.6.0
[0.2.4]: https://github.com/BennyGodwinM/Constraint-Optimization/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/BennyGodwinM/Constraint-Optimization/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/BennyGodwinM/Constraint-Optimization/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/BennyGodwinM/Constraint-Optimization/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/BennyGodwinM/Constraint-Optimization/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/BennyGodwinM/Constraint-Optimization/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/BennyGodwinM/Constraint-Optimization/releases/tag/v0.1.0
[0.2.4]: https://github.com/BennyGodwinM/AVIDES/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/BennyGodwinM/AVIDES/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/BennyGodwinM/AVIDES/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/BennyGodwinM/AVIDES/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/BennyGodwinM/AVIDES/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/BennyGodwinM/AVIDES/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/BennyGodwinM/AVIDES/releases/tag/v0.1.0
