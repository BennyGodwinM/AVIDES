# Desktop app reference

The [tour](../getting-started/tour.md) explains the window; this page is the compact reference.

## Start screen

On launch (desktop and browser) AVIDES opens a start screen over the app. **New project** opens a short wizard (aircraft class, lift system, propulsion, speed regime; the class pre-fills the answers) and **New from an aircraft class** starts straight from a preset, **Open…** shows the file dialog (in the browser, an upload), **Recent projects** lists the last eight projects you opened or saved (right-click to remove one; in the browser they are copies kept in that browser), **Examples** lists the bundled example projects in three groups with a filter box: **Real aircraft, from public requirements** (Cessna 172S, Boeing 737-800 and 777-200, F-16A, MQ-9A, PC-12 and T-46A classes, each redesigned from published requirements only, with sources in the Benchmarks page) is open and listed first; **Layout concepts (illustrative numbers)** and **Class and feature demos (typical values)** are collapsed, and every row in them is tagged, and every example file starts with a header line (BENCHMARK, ILLUSTRATIVE LAYOUT EXAMPLE or TYPICAL-VALUE DEMO) saying what its numbers are, so it is clear they are not designs of real aircraft, and **Guided tutorials** starts one, the four-seat light aircraft first. **Quick tour** walks round the window, and **Continue to the app** (or Esc) keeps whatever was open. Behind the start screen sits a blank project of the default aircraft class set in Settings, not a sized aircraft: **Continue to the app** lands on the checklist of required inputs. Reopen it from **Project > Start screen** or the command palette; the switch at the bottom turns it off at launch. Starting with a file name, a tab name or `ACD_UI_PROJECT` skips it; `ACD_UI_START=1` forces it.

:::{figure} /_static/screenshots/ui-start-screen.png
:alt: The start screen with New project, Open, recent projects, guided tutorials and examples
:class: screenshot

The start screen on launch: new project and class presets, recent projects, guided tutorials and the bundled examples.
:::

## Window

| Element | Effect |
|---|---|
| Menu button (top left) | Show or hide the sidebar |
| **? Guide** (top right) | Open the in-app guide (search, topics, equations, **Quick tour**) |
| Moon / sun icon | Switch dark and light theme (remembered) |
| Stages and tabs | Six steps plus Analyze and Help (listed under [The design pipeline](#the-design-pipeline)) |
| Status bar | Messages and the solve time ("solved in 1.2 ms on 4 threads") |

## The design pipeline

The bar under the title is the path through a design: six numbered steps, then **Analyze** and **Help**.

| Step | Tabs | Done (ticked) when |
|---|---|---|
| **1 Requirements** | Mission, Requirement sets, Editor, Aircraft database | payload and range are set |
| **2 Size** | Diagram, Overview, 3D surface, Buildup, Vertical lift | a design meets every requirement |
| **3 Configuration** | Compare | you press **Use this** or **Keep this and continue** |
| **4 Optimize** | OpenMDAO, Trade study, Sensitivity, Uncertainty, Surrogates, Design studies | the optimizer result matches the project |
| **5 Shape** | Layout / OML, Configuration builder, Propeller | you press **Next: Report** |
| **6 Report** | Reports, Versions | a report has been saved |
| Analyze | Loads, Structural sizing, Performance, Energy, Vehicle studies, Propulsion, Tools | optional |
| Help | Learn, Validation | |

The bar above the status line says what to do on the current step and has one **Next** button, grey until the
step is done. The steps guide but never lock: you can click any step, and the command palette (Ctrl+K) finds
any tab. Ticks for Configuration, Shape and Report are kept for the current session. Ctrl+1 to Ctrl+8 jump
between the entries of the bar. Settings > General > Navigation brings back the single flat tab bar, and the
bottom bar can be turned off there too.

### The Advanced switch

**Advanced**, at the right of the step bar, is off for a new project. Off, each step shows what it needs to be
finished; on, every tool is listed. Nothing is removed: the command palette, a button that leads to a tool, or a
keyboard shortcut still opens it. The choice is remembered, and a project that already holds the inputs of an
advanced tool (uncertainty, loads, structures, performance, a fitted or statistical weight model and the like)
opens with it on.

| Step | Always | With Advanced on |
|---|---|---|
| Requirements | Mission, Requirement sets | Editor, Aircraft database |
| Size | Diagram, Overview, Buildup | 3D surface, method overlays and weight-model choice in the sidebar |
| Optimize | Run button, result and active constraints | Optimizer settings, Trade study, Sensitivity, Uncertainty, Surrogates, Design studies |
| Shape | Layout / OML | Configuration builder, Propeller |
| Report | Full design report | Other formats, Versions |
| Elsewhere | Help | Analyze, Ask Claude, Sync, the Modules menu |

The active constraints listed with a result (also in the report preview and reports) are the
requirements the design point sits on, including a stall or landing limit on wing loading.

**Mission**, the first screen of a new project, holds the payload, range, cruise, reserve and each performance
requirement with its speed or distance and altitude. Values marked *typical* are the class's starting values;
requirements still named for a class starting value end in "(typical, no source)";
payload and range are marked *needed* until you set them or press **Use as is**.

## Appearance and navigation

The interface is compact and uses the bundled Inter and JetBrains Mono fonts.

| Feature | Effect |
|---|---|
| Colour schemes | Four schemes; Graphite (OLED black) is the default |
| Inputs | Outlined by default, or underlined |
| Command bar and palette | Ctrl+K (Cmd+K on a Mac) opens a VS Code style palette to jump to tabs and actions |
| Number display | Coefficients use engineering notation |
| Inspector panel | On the live tabs, explains the slider under the pointer (symbol, value, unit, range, help and source); toggle it from the command palette |
| Panel layout | Drag the edge of the sidebar to resize it (double-click resets); the inspector is resizable too and can be docked left or right from the command palette. Sizes and the inspector's side and visibility are remembered between sessions |
| Accessibility panel | Colourblind-safe plot palettes and line patterns |

See the [design system](../design-system.md) for the colour tokens.

## Sidebar controls

| Control | Effect |
|---|---|
| Path box, **Load**, **Save**, **Import model…** | Load the project at the typed path; save the project as currently set; import an AVL, OpenVSP, XFLR5 or CPACS model (desktop and web) as a starter project |
| **Reset** | Reload the bundled fighter |
| **New from class** | Replace the project by an aircraft-class preset |
| **Units** | SI or Imperial display |
| **Minimize** | Objective: takeoff, empty or fuel weight |
| **Method**, **Overlay methods** | Constraint formulation (Mattingly, Torenbeek, Loftin / Scholz) and overlays on the diagram |
| **Layout**, **Lift system** | Airframe arrangement and powered-lift variant |
| **Weight model** | Simple, Raymer, Roskam and custom variants (with class picker) |
| Aerodynamics sliders | CD0, K1, CLmax clean, takeoff and landing ([glossary](parameters.md)) |
| Weights sliders | payload, fixed fraction, wing kg/m², engine T/W |

Sliders never clamp: a typed value outside the travel is kept.

## Plot interactions

| Gesture | Diagram | 3D surface | Trade study |
|---|---|---|---|
| Drag | Pan | Rotate | |
| Scroll | Zoom | Zoom | |
| Click | Legend entry hides or shows a line | Pick a design point | Select a point on the front |
| Double-click | Reset view | | |
| Hover | Coordinates | | |

## Keyboard (Editor tab)

| Keys | Effect |
|---|---|
| Ctrl+Z, Ctrl+Y | Undo, redo an edit |

## Application shortcuts

Cmd on macOS, Ctrl on Windows and Linux. On macOS every item is also in the native menu bar.

| Keys | Effect |
|---|---|
| Cmd+O | Open a project |
| Cmd+S, Cmd+Shift+S (macOS menu) | Save, Save As |
| Cmd+E (macOS menu) | Export report (opens the Reports tab) |
| Cmd+B | Show or hide the sidebar |
| Cmd+Shift+L (macOS menu) | Switch dark and light theme |
| Cmd+1 ... Cmd+8 | Jump to a step, Analyze or Help (the tab you last used there) |
| Cmd+Alt+1 ... Cmd+Alt+9 | Open the nth tab of the current step |
| Cmd+Tab, Cmd+Shift+Tab | Next, previous tab of the current step |
| Alt+Left, Alt+Right (mouse back, forward) | Go back, forward through the tabs you visited (last 50) |
| Cmd+Q, Cmd+W (macOS) | Quit, close the window |

Dropping a `.toml` project file on the window opens it. Without a saved choice the theme follows the system appearance.

Settings and presets live in `~/Library/Application Support/acd` on macOS. Set `ACD_UI_SHOT_DIR` together with `ACD_UI_SELFTEST=1` to save a PNG of every tab.

## Startup

The first argument is either a project file (`acd-ui path/to/project.toml`) or selects the opening tab: `acd-ui overview|editor|diagram|surface|buildup|loads|studies|pareto|sensitivity|mdo|requirements|tools|report`.

| Environment variable | Effect |
|---|---|
| `ACD_THEME` | `dark` or `light` for this run, overriding the saved choice |
| `ACD_UI_SIZE` | Window size, for example `1360x820` |
| `ACD_UI_PROJECT` | Start with this project file instead of the bundled fighter (screenshots, demos). The file must be a complete project (it needs `[aero]`, `[propulsion]`, `[masses]`, missions, constraints and `[sweep]`, not just the table you want to show). If it cannot be loaded, the bundled example stays and the status bar and stderr say why |
| `ACD_UI_GUIDE` | Open the guide on a topic key, or `tour` for the Quick tour |
| `ACD_NO_SIDEBAR` | Start with the sidebar hidden |
| `RAYON_NUM_THREADS` | Limit the number of solver threads |

(Used by the guide's screenshot script, `docs/tools/capture_screenshots.sh`.)

## Behaviour

* **Live solve.** Each change starts a re-solve on a worker thread. Results carry a generation number; any result
  older than the latest request is discarded, so fast slider drags never display stale data.
* **Threads.** The solver uses all cores (Rayon).
* **What each tab runs.** Diagram, 3D surface, Buildup and Overview use the Rust engine; Trade study and Sensitivity use the Rust solver in
  parallel (Sensitivity recomputes in the background and can be cancelled); OpenMDAO runs the Python engine on request; Tools runs external programs only when you press a button; Reports writes files only when you press **Write reports**.
* **Preferences** (theme, the "tour done" marker, your presets) live in `acd` under `%APPDATA%` on Windows.

## Performance tab

Report-only results that compare the sized design with itself under other conditions (the same numbers as the payload-range and Ps charts of `acd run --out`, `[[alt_mission]]` and `[family]` in the reports).

| Card | What it shows |
|---|---|
| Payload-range | The payload-range diagram with the zero-range, maximum-payload, maximum-fuel and ferry points, and a table of range, payload, fuel and takeoff mass. The max-fuel and ferry points use the tank capacity: set it in the Editor under **Payload-range tank** (`[performance] tank_capacity`); until then a placeholder of 1.3 x the sized fuel is used, and the card says so. |
| Specific excess power | A heat map of Ps over Mach and altitude at takeoff mass and 1 g: blue for surplus power, amber for deficit, blank above the lift limit. Hover a cell for its Ps; the footer gives the peak and the altitude where Ps stays positive. |
| Multiple missions | The takeoff mass, fuel, payload and empty mass of the primary mission and every `[[alt_mission]]`, and which one sets the design. |
| Aircraft family | Each `[family.variant]` against the base: takeoff mass, fuel, wing area, commonality, penalty against a dedicated design and whether the wing-loading and thrust checks pass. |

The multi-mission and family cards show **Load example values** buttons when the table is absent (the values of `examples/multimission_trainer.toml` and `examples/family_utility.toml`; most are PLACEHOLDERs) and **Remove section** when it is present. They change the open project only; save it to keep them. Help topics: `buildup.performance`, `buildup.multimission`, `buildup.family`.

## Energy tab

Report-only energy studies (the same numbers as the `[solar]` and `[powertrain]` sections of `acd run` reports). The inputs are edited in the Editor tab under **Solar energy balance** and **Electric and hybrid powertrain**; tick the box at the top of the card to include the study.

| Card | What it shows |
|---|---|
| Solar energy balance | A badge for whether the balance closes and the margin; bars for array output, 24 h load, energy used directly, surplus to the battery and battery discharge; sun, flight, array, power, night battery (needed, fitted, hours carried) and the array that just closes the balance; the margin through the year against the required margin; design checks. |
| Electric and hybrid powertrain | Stacked mass bars of the fuel baseline and each architecture (payload and structure, battery, machines, engine and generator, fuel); a table of takeoff mass against the baseline, battery, pack energy, peak shaft power and fuel; the drop-in battery swap at equal takeoff mass; power and energy by mission leg; design checks. |

Each card shows an **Load example values** button when its table is absent (the values of `examples/solar_hale_uav.toml` and `examples/powertrain_trainer.toml`; most are PLACEHOLDERs) and **Remove section** when present. They change the open project only; save it to keep them. Help topics: `buildup.solar`, `buildup.powertrain`.

## Vehicle studies tab

Report-only configuration studies of the sized design (the same numbers as the `[landing_gear]`, `[supersonic]` and `[materials]` sections of `acd run` reports).

| Card | What it shows |
|---|---|
| Landing gear layout | Layout, wheel base and track, CG range, static and design wheel loads, tire sizes, tip-back, tail-strike, overturn and wing-tip clearance angles, load share by CG case and the design checks. |
| Supersonic area rule | The cross-section area distribution against the ideal Sears-Haack body (and the optimized distribution when the table asks for it), body and area-rule figures, wave drag by Mach as a plot and table, and checks. |
| Structural materials | A bar chart of takeoff-mass change by material and a table of strength, wing box, fuselage and structure mass, change against the baseline, takeoff mass and cost index. |
| Drag buildup | The `[aero_buildup]` table (Raymer ch. 12): CD0 contribution of each component, miscellaneous and leakage as bars, a table of length, Reynolds number, Cf, form factor, CD0 and share, K1 with the implied Oswald efficiency, and the resulting CD(CL) polar against the entered cd0 and k1. The table replaces the entered values in the sizing; **Add starter [aero_buildup] table** (the fighter example, mostly PLACEHOLDERs) therefore changes the sizing. Edit the table in the project file. |
| Vortex-lattice screening | Always shown (no project table needed). Runs the native vortex-lattice solver (`acd vlm`) on the sized wing area with a wing, optional tail and fin: lift slope, induced drag, span efficiency, neutral point, static margin, sideslip derivatives a per-surface table, a planform plot coloured by pressure jump, the section lift coefficient along the span and an **Export VTK** button (`lattice.vtk` for ParaView or VisIt; a download in the browser). The collapsed **Geometry and conditions** form (aspect ratio, taper, sweep, dihedral, twist, tail, fin, CG, angle of attack) is prefilled from `[stability]` (planform, tail and fin size and arm) until you edit it. Flat panels, no fuselage or viscous drag. |

Each card shows an **Load example values** button when its table is absent (the values of `examples/landing_gear_light.toml`, `examples/supersonic_fighter.toml` and `examples/materials_light.toml`; most are PLACEHOLDERs) and **Remove section** when present. They change the open project only; save it to keep them. Edit the materials table in the Editor tab under **Structural materials** (baseline, baseline cost, growth factor and which materials to compare; custom materials stay in the project file); the landing gear is edited under **Landing gear** (layout, stations, wheels and tires, clearance angles, an optional selected tire) and the supersonic study under **Supersonic area rule** (sweep, E_WD, drag terms, the cross-section station table with Add station and Remove, and the optimization switch; only the Mach list of the drag table stays in the project file). Help topics: `vehicle.overview`, `buildup.landing_gear`, `buildup.supersonic`, `buildup.materials`.

## Propulsion tab

Report-only propulsion installation and environmental screening of the sized design (the same numbers as `acd install` and `acd environment`).

| Card | What it shows |
|---|---|
| Installed propulsion | For each flight condition: inlet pressure recovery, ram, bleed, power-extraction and nozzle losses, installed over uninstalled thrust, net force and SFC ratio; then the rubber-engine scaling and the inlet and nozzle sizing when the table gives the data. Jet engines only; needs an `[installation]` table, with **Add starter** (the transport example) when absent. Edit it in the Editor tab under **Propulsion installation** (bleed, power extraction, inlet, nozzle, a reference engine to scale, and the flight conditions). |
| Environmental screening | Mission fuel and CO2, CO2 per tonne-km, the landing and takeoff cycle NOx and an indicative jet noise level. It works with defaults (jet fuel, ICAO reference cycle); **Add [environment] with defaults** records them in the project. NOx and noise need `lto_fuel_flow_kg_s`, `nox_ei` and `jet_velocity_ms` in the table, which you edit in the Editor tab under **Emissions and noise** (fuel, engine class, observer, jet velocity and the ICAO databank rows). |

Changes affect the open project only; save it to keep them. Help topic: `propenv.overview`.

## Loads tab

Shows the report-only flight loads, aeroelastics and subsystems of the sized design point (the same numbers as `acd loads`, `acd structures` and `acd subsystems`).

| Part | What it shows |
|---|---|
| V-n diagram | Maneuver polygon (shaded), positive and negative gust lines (dashed), VA, VB, VC and VD markers, limit load factors (solid) and ultimate (red dashed). Hover for speed and load factor. The chips above the plot give limit and ultimate g, VA, VC, VD and wing loading. |
| Aeroelastics | Wing divergence speed and flutter-speed margin against the dive speed VD (a first look from the first torsion frequency; the same numbers as `acd aeroelastics`). Edit the inputs in the Editor tab under **Aeroelastics**; with no table the card offers **Add starter [aeroelastics] table**. Help topic: `loads.aeroelastics`. |
| Subsystems | Fuel CG travel and tank volume margin (with a small CG-versus-burn plot), electrical peak in kVA, hydraulic peak in L/min and thermal heat load in kW. Shown when the project has a `[subsystems]` table. |

With no `[loads]` table the tab shows an empty state with **Load example [loads] values**. The starter sets the category (`ga_normal` for propeller aircraft, `transport` otherwise) and a design cruise speed `vc_eas_ms` from the sized wing loading (FAR 23.335(a): 33 sqrt(W/S) kt, W/S in lb/ft2). It changes the open project only; save it to keep it. Everything is closed form and recomputed only when the tables or the design point change. Help topics: `loads.vn`, `loads.subsystems`.

## Structural sizing tab

Sizes the wing box station by station, with margins of safety by failure mode, from the limit load on the Loads tab. It needs **Advanced** on. See [Structural sizing](../workflow/structural-sizing.md). Help topic: `loads.structures`.

## Design studies tab

Shows the four report-only studies that have no effect on the sizing, with the same numbers as the `acd run` output and the HTML report.

| Card | What it shows |
|---|---|
| Carrier and austere-field operations | Launch, landing and ground-roll rows (catapult launch airspeed and margin, approach and engaging speed, sink rate, deck run, field roll, flotation) and the design checks. Needs `[carrier]` and a feasible design point. |
| Infrared signature | Plume, tailpipe and skin intensity per band, detection range with and without atmosphere, a stacked intensity bar chart and the checks. Needs `[ir_signature]`. |
| Concept down-select | The top ranked concepts with weighted score, the AHP criterion weights and the consistency ratio. Needs `[concepts]`. |
| Requirements derivation (QFD) | Characteristics ranked by relative importance (bars) and the roof conflicts. Needs `[qfd]`. |

Each card with no table shows what the study does and an **Load example values** button; the starter copies the values of `examples/carrier_trainer.toml`, `ir_signature_fighter.toml`, `concepts_light.toml` or `qfd_light.toml` (many are PLACEHOLDERs, which the report notes say). **Remove section** deletes the table again. Both change the open project only; save it to keep the change. The cards of a project that has the table also have a collapsed **Inputs** area. Carrier and infrared have one control per input (units follow the unit system, values are range-checked, optional inputs have an enable checkbox, and the infrared bands have **Add band**, **Duplicate** and **Remove**). Concepts edits functions and options (add, remove, rename, reorder, datum radio), the -2 to 2 scores per criterion, the criteria, the AHP judgements as a Saaty drop-down matrix whose lower triangle is the reciprocal, and the incompatible pairs. QFD edits needs and weights, characteristics (unit, direction, target, link text), the 0/1/3/9 matrix and the correlation roof by clicking cells. Removing an item also removes the scores, comparisons or matrix cells that name it, and validation errors show in red under the area. Every edit re-solves the report live, so no TOML editing is needed. The tab has its own **Undo** and **Redo** (buttons, Ctrl+Z and Ctrl+Y): rapid edits join into one step and only the four study tables are restored, so edits made on other tabs are never undone. The Editor tab's undo history still restarts after an edit made here, and the tab's own history is cleared when you open another project. On a narrow window each card scrolls sideways when a result table is wider than the window. Help topics: `studies.overview`, `studies.carrier`, `studies.carrier_inputs`, `studies.ir`, `studies.ir_inputs`, `studies.concepts`, `studies.concepts_inputs`, `studies.qfd`, `studies.qfd_inputs`.


The quick tour is a panel above the status bar, so it never covers the tab you are looking at. On a compact layout (iPad split view, narrow browser window) step 3 points to the menu button for the sliders instead of the side panel.


## Modules: only what applies to the aircraft

The tab bar, the Editor and the Tools tab show only the parts that apply to the open project. Four optional **modules** exist: *Vertical lift* (the Vertical lift tab, FLOWUnsteady), *Propeller* (the Propeller tab, CCBlade and QBlade), *Supersonic* (the area-rule card and its Editor section) and *Electric and solar energy* (the Energy tab and the solar and powertrain Editor sections). A module is on when the project implies it: a VTOL lift system, a propeller engine, a supersonic study or Mach 1.2 or faster constraint, a `[solar]` or `[powertrain]` table. A conventional fighter therefore has no Vertical lift tab. The Propeller tab opens on an example propeller (a 2-blade light single with typical values) and the Vertical lift tab on a generic helicopter preset; both say so on screen, and only the V-22 preset is published data.

Turn one on or off on purpose from **Modules** at the left of the tab bar (opening a module's tab from the command palette or a tutorial also turns it on). The choice is saved in the project file as `[modules]`; the new-project wizard writes the same table.

## New-project wizard

**New project** asks for the aircraft class (which pre-fills the rest), the lift system (wing only, VTOL or tilt-rotor, helicopter), propulsion (jet, propeller, electric), speed regime (subsonic, supersonic) and the airframe: the arrangement (conventional, canard, tandem wing, joined wing, box wing, flying wing, blended wing body, twin boom, three-surface), the wing position (high, shoulder, parasol, mid, low), the tail (conventional, T, V, cruciform, twin fins / H-tail, none) and the engine mount (buried, under-wing, aft-fuselage pods, nose tractor, wing tractor, pusher). Leave a choice on *Automatic* and the class tables decide.

The arrangement sets `[layout] kind`, which feeds the sizing. Wing position, tail and engine mount are written to the `[oml]` table and shape the 3-view and OML, the area rule and the gear checks. Edit all of them later in the Editor under **Layout and lift system**, with the Layout / OML tab showing the 3-view. A three-surface layout (canard plus aft tail) is a layout kind of its own; its sizing deltas are placeholders because the books give only qualitative guidance. Sizing and stability use these choices where the books give numbers: a high, shoulder or parasol wing multiplies the wing mass by 1.2 (Sadraey sec. 5.3.1, one flat claim; parasol is a lower bound), a T-tail scales the tail volume coefficients by 0.95 and takes tail efficiency 1.0 (Raymer sec. 6.4 p. 160; Sadraey eq. 6.28 p. 276), twin fins scale the vertical coefficient by 1.0 and the horizontal by 0.95. An explicit `wing_mass_factor` override wins. Engine mount only shapes the geometry.

:::{figure} /_static/screenshots/ui-new-project-wizard.png
:alt: The New project wizard with aircraft class, lift system, propulsion, speed regime and airframe choices
:class: screenshot

The New project wizard: pick the class and the rest pre-fills.
:::

## Configuration builder tab

Build or edit the airframe component by component; see [Configuration builder](../workflow/configuration-builder.md) for the file format and what the numbers mean. The tab has three columns.

* **Components** (left): the list of parts with a show/hide tick, **Add** (preset menu: wing, canard, horizontal, vertical and V-tail, fuselage, nacelle, pod, boom, lift rotor, propeller, tilt rotor, landing gear leg), **Duplicate**, **Delete**, **Up** and **Down**, and **More** (remove the configuration to go back to the automatic layout). A red `!` marks an input error and the part is left out of the build.
* **3D view and three-view** (centre): drag to orbit, scroll or pinch to zoom, right-drag or two-finger drag to pan, click a part to select it, double-click to reset. **Iso**, **Top**, **Side** and **Front** jump to standard views; **Grid** and **Edges** toggle the ground grid and the triangle edges. The selected part is orange. The layout switch shows both views, the 3D view alone or the three-view alone.
* **Properties** and **Analysis** (right). Properties edits the selected part in the app's unit system: position, roll and incidence, and the part's shape (wing root and segments, body length, section and nose and tail shaping, rotor radius, blades and axes, gear wheel and tire). Analysis shows length, span, height, wetted area, wing area, aspect ratio, MAC, tail volume coefficients, the vortex-lattice neutral point and static margin about a reference CG you set (percent of the MAC), parasite drag CD0 at a chosen Mach number and altitude, a per-component table and the input checks.

With no `[configuration]` table the tab offers three starting points: **Start from the automatic layout** (copies the layout designed from the sizing into editable parts), **Start from a small airplane** and **Start empty**. Every edit is stored in the project's `[configuration]` table and replaces the geometry of the automatic layout in the Layout / OML tab, its exports and the three-view. Help topics: `builder.components`, `builder.properties`, `builder.segments`, `builder.view`, `builder.stability`, `builder.drag`.

## A new project starts without your numbers

**New project** never fills in a finished aircraft. It uses the class you pick only to supply typical starting values for what you have not set. Until you set the required inputs (payload mass and design range) the app shows a checklist instead of results. Every other value is marked **default** in the Editor (hover for what it is assumed from); changing it, from the Editor, a sidebar slider or the optimizer, removes the mark. The design report lists the assumed values in its "Assumptions and limitations" section. Templates and examples (**New from an aircraft class**, **Examples** on the start screen) still open complete projects.

The state is saved in the project file as `[draft]` (`class`, `defaults`, `required`; JSON pointers into the project) and disappears from view once nothing is assumed.

## Placeholder warnings

When results depend on placeholder values, the Overview tab shows an orange warning under the project title: an unconventional layout whose factors are partly placeholders (the Layout tab lists the sources), or a payload-range study with a placeholder tank capacity. The same notes appear on the Buildup tab. Replace the placeholders with your own data before relying on the result.

## Unsaved changes

When the open project has edits that are not saved, closing the window, opening another project (the Open dialog, a dropped file, a recent project), starting a new one, loading an example or resetting the example asks first: **Save**, **Discard changes** or **Cancel** (Esc). A project you have not changed closes without asking. The browser build asks through the browser's own prompt when you close or reload the tab. Autosave (Settings > Files and autosave) counts as saving.

## Status line

Messages at the bottom of the window carry a severity that the app states, not one guessed from the wording: results are dim, warnings amber and failures red (hover for the full text).

## Saved state and recovery

The status bar shows **Saved**, **Unsaved edits** or **New project**, and the window (or browser tab) title gains a dot while there are unsaved edits. While edits are unsaved, AVIDES refreshes a recovery copy every 20 seconds: `<name>.avides.autosave` beside the project file (your file itself is never touched), or in the configuration folder for a project that has no file yet; in the browser the copy is kept in the browser's storage. The copy is removed when you save or exit normally. After a crash, the next time you open that project AVIDES offers **Recover unsaved work**, with the time of the copy and what differs from the saved file. The optional autosave in Settings still writes the project file itself.

## Frame diagnostics

The command palette entry **Frame diagnostics (timing)** opens a small window with the median, 95th percentile and worst CPU time per frame over the last 120 frames, and the live solve time. It reads the timing eframe already measures, so it does not cause extra repaints. For development, `ACD_UI_SELFTEST=1 ACD_UI_IDLE_SECS=10` makes the self-test stay idle after visiting every tab and print how many passes egui drew meanwhile (`ACD_UI_IDLE_MAX=N` fails the run above N); `ACD_UI_FPS=1` prints frames per second once a second without forcing repaints.

## Searching the project from the palette

Type two or more characters in the command palette (Ctrl+K) and, besides tabs and actions, it lists up to five of each: **Parameter** (every symbol, by key, name or unit; choosing one opens the Editor, opens its sections and outlines the matching row for a few seconds), **Help topic**, **Recent project** and **Requirement** (opens the Requirements tab). Each hit is labelled with its kind. **Back** and **Forward** are also palette entries. Navigation history holds tabs only.

## Exporting a plot

The Constraint diagram and the Pareto front have an **Export** row under the plot. **PNG** saves the plot as it looks on screen, axes included, and **CSV** saves the plotted numbers in the display units (the diagram: W/S, one column per requirement, and the envelope of the first method; the Pareto plot: the two objectives of every front point). On Windows and macOS and in the browser a save dialog or download opens; on other desktops the file is written to the folder the app was started from. The status line says where it went.

## Constraint diagram units and limit lines

On a propeller project the vertical axis is power loading P/W, shown in W/N in SI units and hp/lbf in US units (hover readouts and the CSV export use the same, as do the sidebar, the editor, the Optimize tables and the other loading plots). Wing mass per area is shown in kg/m² or lb/ft² the same way. Limits on wing loading, such as stall and landing, are dashed vertical lines, named in the legend with "(vertical)". A limit that lies beyond the plotted wing-loading range is not drawn.

The **Class** selector on the Requirements tab starts on the class of the open project. A class with no bundled requirement set (light aircraft) says so; pick another class to browse its requirements.

## Screen readers

The desktop app now exposes its interface to the operating system's accessibility API (UI Automation on Windows, the accessibility API on macOS, AT-SPI on Linux) through AccessKit, so a screen reader can read it. Standard buttons, fields and checkboxes are named by their text. The parts AVIDES draws itself have names too: the command bar, the tab strip (each tab says whether it is selected), the icon buttons (named by their tooltip), the start-screen rows (title and detail), the sidebar edge, and on/off switches (as checkboxes). Plots and the 3-D views are pictures and have no text equivalent yet; the data behind the diagram and Pareto plots can be exported as CSV (see Exporting a plot). The browser build is unchanged. Known gap: a switch is announced as "switch" with its state, not with the name of the setting beside it.

## Pinned side pane

Open the command palette (Ctrl+K) and choose **Pin the Constraint diagram beside this tab** (also the Overview, the Weight buildup and the 3D surface) to keep a second view at the right while you work in another tab, for example the diagram next to the Editor, so every edit shows live. Drag the pane's left edge to resize it, **Unpin** (or **Close the pinned side pane** in the palette) closes it. The pane shows only when the window is at least 1100 px wide and is not a touch layout; it hides while the pinned tab is the main one, and it is not saved with the project or the layout. `ACD_UI_PIN=diagram` starts with one pinned.

## Site policy: read-only mode and handling marking

An administrator can place a `policy.toml` on the machine to lock AVIDES down and label it:

```toml
read_only = true
[marking]
text = "CUI // PROPRIETARY"
color = "red"        # green, blue, amber, red or purple (default amber)
```

AVIDES looks for the file named by the `ACD_POLICY` environment variable, then `%ProgramData%\AVIDES\policy.toml` (Windows), `/Library/Application Support/AVIDES/policy.toml` (macOS) or `/etc/avides/policy.toml` (Linux). The browser build has none. With a `[marking]` a coloured banner with the text runs across the top and the bottom of the window; hover it to see which file set it. With `read_only = true` the Editor is greyed out, saving and autosave are refused, and any edit that gets through another tab or control is undone at once with the status line "Read-only by site policy: the edit was discarded." Viewing, solving, plots, exports and reports still work, and so does changing units. A policy file that exists but cannot be read, has an unknown key or a bad value fails closed: the app starts read-only with a red "POLICY FILE INVALID" banner (the tooltip gives the reason). The policy is a convenience lock for a shared machine, not a security boundary: a user who can write the file or run another copy of the app can bypass it.

## Help with no network

The Windows and macOS downloads include a copy of this guide. **Open the user guide** at the top of the Guide window,
**Guide page** at the end of a help topic and **How to install** on the Tools tab open that copy in your browser. A
build without one (for example a source checkout before `docs/build-offline.sh`) labels these links **(online)** and
they open the website. The videos are not in the copy. The `ACD_HELP_DIR` environment variable points the app at a
copy kept somewhere else.

## Help from an error, and F1

When the status line shows a failure that the guide explains, a **What does this mean?** link sits in front of it and opens the topic. The same link appears next to the optimizer engine check (OpenMDAO not available), a tool that is not installed, and "No feasible design point". The five topics are under **When something goes wrong** in the guide: could not load, could not save, the OpenMDAO engine is not available, an external tool is not installed, and no feasible design point. **F1** opens the guide at the topic for the error on the status line if there is one, otherwise at the reading guide of the tab you are on (the diagram, the surface, the buildup, the overview, the requirements browser, the layout, the VTOL view; any other tab opens How the app thinks).
