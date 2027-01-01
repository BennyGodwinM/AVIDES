<p align="center">
  <img src="assets/icons/banner.png" alt="AVIDES: Air Vehicle Integrated DEsign Synthesis" width="640">
</p>

<p align="center">
  <a href="https://github.com/BennyGodwinM/AVIDES/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/BennyGodwinM/AVIDES?include_prereleases&label=release"></a>
  <a href="https://github.com/BennyGodwinM/AVIDES/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/BennyGodwinM/AVIDES/ci.yml?branch=main&label=CI"></a>
  <a href="https://bennygodwinm.github.io/AVIDES/"><img alt="User guide" src="https://img.shields.io/badge/user%20guide-online-2b6cb0"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-green"></a>
  <img alt="Rust" src="https://img.shields.io/badge/built%20with-Rust-b7410e">
  <img alt="Platforms" src="https://img.shields.io/badge/platforms-Windows%20%C2%B7%20Web%20(macOS%20and%20iPad%20to%20follow)-555">
</p>

# AVIDES: Air Vehicle Integrated DEsign Synthesis

**Air Vehicle Integrated DEsign Synthesis**

> Free, open-source aircraft sizing and multidisciplinary optimization, from the constraint diagram to a closed, traceable design, with a Rust core, an OpenMDAO engine and a desktop app.

[**User guide**](https://bennygodwinm.github.io/AVIDES/) · [Roadmap](https://bennygodwinm.github.io/AVIDES/roadmap/) · [Releases](https://github.com/BennyGodwinM/AVIDES/releases) · [Changelog](CHANGELOG.md)

AVIDES is a free, open-source tool for the conceptual and preliminary design of aircraft. It starts where
the textbooks start, with a **constraint diagram** (thrust-to-weight against wing loading), closes the weight
of the aircraft over a mission, and then grows into full **multidisciplinary design optimization** (MDO) with
OpenMDAO and a native Rust optimizer. Every number it prints is traceable to an equation and a page in the
standard references (Raymer, Roskam, Torenbeek, Nicolai, Mattingly) or to a public specification
(MIL-STD-3013, JSSG-2001B, FAR/CS 23 and 25).

It is written in Rust for speed and multi-threading, ships as a command line tool and a desktop app that share
one engine, and bundles a Python/OpenMDAO engine for gradient-based optimization with exact derivatives.

![Constraint diagram with the minimum-weight design point](docs/images/diagram.png)

> **Status:** v1.5.1 is released (1 January 2027): the Windows app and the browser version, with fixes found in Windows testing, mainly US units and the list of active constraints (v1.5.0 added the first views of a Structural sizing tab on 1 January; v1.4.0 added offline help and clearer records of where results come from on 1 January; v1.3.0 added the six-step workflow and configuration compare on 22 December; v1.2.0 corrected rotor, loiter and induced-drag physics on 21 December; v1.1.0 added the Configuration builder on 19 December; v1.0.0 shipped on 18 December). The Mac and iPad apps follow after hands-on testing in January. See [`CHANGELOG.md`](CHANGELOG.md) for what each release
> contains and the [roadmap](#roadmap-and-releases) for what is next. Features marked *partly verified* in the
> user guide are built from the published method but not yet checked against an independent reference.
>
> **Naming note:** the product is AVIDES. The command line programs and crates still carry their
> original `acd` names (`acd`, `acd-ui`, `acd-mdo`) while the rename completes.

## Contents

- [Project status and schedule](#project-status-and-schedule)
- [Features](#features)
- [Screenshots](#screenshots)
- [Install](#install)
- [Quick start](#quick-start)
- [An example project](#an-example-project)
- [Documentation](#documentation)
- [Architecture](#architecture)
- [Build from source](#build-from-source)
- [Contributing](#contributing)
- [Troubleshooting and support](#troubleshooting-and-support)
- [Roadmap and releases](#roadmap-and-releases)
- [License](#license)
- [Citing AVIDES](#citing-avides)
- [References](#references)

## Project status and schedule

**v1.5.1 was released on 1 January 2027** (Windows app and browser version; v1.5.0 shipped on 1 January, v1.4.0 shipped on 1 January, v1.3.0 shipped on 22 December, v1.2.0 shipped on 21 December, v1.1.0 on 19 December and v1.0.0 on 18 December; Mac and iPad follow after hands-on testing in January). The remaining milestones below are the queued work waves and the v1.0.0 release and docs issues. The block below is refreshed every 12 hours from the
GitHub milestones and releases, using the same progress numbers as the Gantt page (v0.6.0 is the average of the build tracks;
v0.7.0 to v0.9.0 are the queued work waves); the full Gantt chart is on the
[roadmap page](https://bennygodwinm.github.io/AVIDES/roadmap/).

Next after the queued waves is the **Industry readiness** milestone (due 30 April 2027): a validation dossier, run provenance on every result, enterprise deployment (signing, silent and offline install, an LTS line), then SysML v2, ReqIF and STEP AP242 export, headless batch and cloud runs, and plug-ins, company presets and sign-off workflows. Mac and iPad follow in v1.1.

<!-- status:start -->

**Latest release:** [v1.3.0](https://github.com/BennyGodwinM/AVIDES/releases/tag/v1.3.0) (2026-12-22) · **Updated:** 2026-12-23 (UTC, refreshed every 12 hours)

| Milestone | Due | Progress | Items |
|---|---|---|---|
| [v0.6.0 External tools, CFD and rotorcraft](https://github.com/BennyGodwinM/AVIDES/milestone/8) | 2026-12-27 | `████████████` 100% | 8/8 issues closed |
| [v0.7.0](https://github.com/BennyGodwinM/AVIDES/milestone/10) | 2027-01-03 | `████████████` 100% | 10/10 issues closed |
| [v0.8.0](https://github.com/BennyGodwinM/AVIDES/milestone/11) | 2027-01-17 | `████████████` 100% | 16/16 issues closed |
| [v0.9.0](https://github.com/BennyGodwinM/AVIDES/milestone/12) | 2027-01-29 | `█████████░░░` 78% | 7/9 issues closed |
| [v1.0.0 Release and docs](https://github.com/BennyGodwinM/AVIDES/milestone/6) | 2027-01-31 | `████████████` 100% | 6/6 issues closed |
| [v1.1.0 Mac and iPad](https://github.com/BennyGodwinM/AVIDES/milestone/13) | 2027-03-30 | `░░░░░░░░░░░░` 0% | 0/2 issues closed |
| [Industry readiness](https://github.com/BennyGodwinM/AVIDES/milestone/14) | 2027-04-29 | `░░░░░░░░░░░░` 0% | 0/6 issues closed |

| Area | Status | Notes |
|---|---|---|
| Constraint analysis and methods (Mattingly, Torenbeek, Raymer, Nicolai, Roskam) | ✅ done | FAR/CS climb gradients and balanced field included |
| Sizing, mission and weight models | ✅ done | component buildups, mission segments, cost, high lift, multi-mission, materials, QFD, concepts, supersonic and solar first looks |
| Requirements library and presets | ✅ done | MIL-STD-3013, JSSG-2001B, FAR/CS 23 and 25; rotorcraft sets partly verified |
| OpenMDAO optimizer and trade studies | ✅ done | exact derivatives, multistart, Pareto |
| Native Rust optimizer | ✅ done | selectable next to OpenMDAO in the app and the only optimizer in the browser; DOE, parametric, geometry and cost runs |
| External tools: SU2, AVL, XFOIL, OpenVSP | 🚧 in progress | optional tools are detected and run (SU2, OpenFOAM, TiGL, CadQuery, CCBlade, RCAIDE, Aviary and others); per-tool maturity is on the tools status page |
| Stability and loads | 🚧 in progress | static stability, control surfaces, V-n diagram, structures and thermal first looks merged |
| Reports and review packages | ✅ done | PDF, Excel, HTML, JSON, CSV, PDR/CDR packages, traceability |
| Rotorcraft and tilt-rotor | 🚧 in progress | sizing core, Vertical lift tab and blade-element check merged; more examples and requirements in progress |
| Design through to the outer mold line | 🚧 in progress | 3-view, STEP/IGES, CPACS, .vsp3 and STL export and the landing-gear check merged; guided mode next |
| Aircraft database and uncertainty analysis | 🚧 in progress | about 1,900 aircraft and fleet comparison; uncertainty sheet in the Excel report |
| Compliance matrix, in-app learning | 🚧 in progress | compliance panel and Learn tab merged |
| Propeller design and acoustics | 🚧 in progress | module merged, validation in progress |
| Windows app, installer and auto-update | ✅ done | MSI and zip |
| macOS app | 🗓️ planned | moved to v1.1; the native build exists, signing and hands-on testing come after v1.0 |
| Browser version | ✅ done | live at https://bennygodwinm.github.io/AVIDES/app/ with the native optimizer, reports, sync and version snapshots; OpenMDAO and external tools need the desktop app |
| iPad app | 🗓️ planned | moved to v1.1 (TestFlight and hands-on testing after v1.0) |
| User guide, README and roadmap | 🚧 in progress | refreshed in a docs pass every 12 hours; Docs gate on every PR |
| Aeroelastics, ML surrogates, cloud sync | 🚧 in progress | cloud sync (CLI, desktop, browser, optional encryption) and `acd surrogate` merged; aeroelastics is a first look only |

<!-- status:end -->

## Features

### Constraint analysis and sizing

- **Constraint library:** cruise, sustained turn, climb, specific excess power, ceiling, takeoff ground roll
  (Mattingly's integrated roll plus rotation, with optional obstacle clearance and hot-day evaluation), landing
  roll, stall, FAR/CS climb gradients (second segment, en-route, approach, landing climb, FAR 23.67) and the
  FAR/CS 25 **balanced field length**. Part-throttle (`thrust_factor`) and one-engine-inoperative
  (`engines_total`) cases on any constraint.
- **Propulsion:** jet lapse models (high-bypass, low-bypass, turbojet) and propeller power lapse, checked
  against Mattingly, *Aircraft Engine Design*.
- **Mission and weight closure:** Breguet fuel fractions with fixed, cruise, loiter, climb, combat and hover
  segments and a reserve factor, coupled to wing loading through L/D. A 3D weight surface over
  `(W/S, T/W)` with the constraint envelope and the minimum of the chosen objective (takeoff, empty or fuel
  weight).
- **Weight models:** simple parametric, statistical (Raymer, Roskam) with class tables and custom variants, and
  component buildups: Raymer general aviation, transport and fighter, Roskam Part V, Torenbeek, Nicolai.
- **Layouts:** conventional, canard, tandem wing, flying wing, blended wing body, twin boom, joined wing, box wing,
  STOL and powered-lift variants.
- **Units:** inputs such as `"5000 ft"`, `"250 kt"`, `"100 psf"`; display in SI or imperial at any time.

### Methods and perspectives

The constraint diagram can be drawn from several textbook perspectives and **overlaid on one chart**:
Mattingly/Nicolai master equation, Torenbeek (span-loading takeoff, Eqs. 9.19 to 9.26), Loftin and Scholz,
Raymer (takeoff parameter, Eq. 5.11 landing), Nicolai (Eqs. 6.3, 6.5) and Roskam Part I (TOP23, FAR 25 field
length). Overlays show where the methods agree and where the design choice is really being made.

### Requirements

A sourced **requirements library** (MIL-STD-3013, JSSG-2001B, FAR/CS 23 and 25, plus 100+ textbook typical
values) with the paragraph, page and quoted text behind every value. The **Requirements tab** shows how each
requirement maps onto a constraint of the open project, and `acd new --requirements mil3013|far23|far25`
applies a set. Aircraft-class presets cover fighter, trainer, transport, bomber, patrol, tactical, MALE and
HALE UAS and light aircraft.

### Optimization (MDO)

- **OpenMDAO optimizer** with exact derivatives: active constraints and Lagrange multipliers, KKT and
  derivative checks, post-optimal sensitivities of the optimum to every input, multistart, Pareto fronts,
  parametric studies, extra design variables (wing aspect ratio, sweep, thickness with Korn wave drag) and
  parallel studies. SLSQP, COBYLA and trust-constr.
- **Native Rust optimizer** (`acd-opt`): an SLSQP-class solver with no Python dependency, for fast runs and
  environments where Python is unavailable.
- **Multi-objective trade study** in Rust: weight, wing area, thrust and program cost (Raymer's DAPCA IV).
- **Live optimizer** in the app: stage, objective trace and best point so far, with cancel.

### Fidelity tiers and external tools

Tiers mean fidelity. Tier 1 is the textbook constraint analysis; higher tiers swap in better models and
external programs, each one run as a separate executable you can inspect:

| Tier | What | Tools |
|---|---|---|
| Component drag buildup | Skin friction, form factors, Oswald efficiency, Korn/Lock wave drag (`[aero_buildup]`) | built in |
| Vortex lattice and airfoil | Neutral point, static margin, derivatives, section CL-max and drag | **AVL**, **XFOIL** (bundled in the Windows installer) |
| Geometry | Wing, tails and fuselage as an OpenVSP model; STEP, STL and `.vsp3` export | **OpenVSP** |
| CFD | Euler polar and a quadratic response surface of CD0 and k1 over wing geometry, fed to the optimizer | **SU2** with **Gmsh** |
| Structures and loads | Wing box and fuselage models | CalculiX, MYSTRAN, ASWING, DUST, MBDyn (template decks, partly verified) |

Run them from the **Tools** tab or `acd tools run <tool>`. Each card shows whether the program is installed and
its verification status.

### Stability

Design-level static stability from the sized aircraft: tail areas from volume coefficients, neutral point,
static margin, aft CG limit, and Cm-alpha, Cn-beta and Cl-beta, checked against Raymer, Nicolai and
MIL-HDBK-1797 ranges. Derivatives can come from AVL. This is a design tool: flight simulation and trim are out of
scope.

### Rotorcraft and tilt-rotor

One airframe model with any mix of lifting, tilting and cruise-only rotor groups plus an optional wing:
helicopters, compounds, tiltrotors, tiltwings, lift-plus-cruise eVTOL and multicopters. Momentum theory with
figure of merit, edgewise flight, and `acd vtol` for sweeps.

### Loads, military extras and reviews

- **Flight loads:** V-n diagram at the sized design point (`acd loads`).
- **Military extras (report only, public sources):** first-look radar cross section and IR, weapons bay and
  external stores sizing.
- **Review packages:** `acd review --pdr|--cdr` builds a PDR or CDR document set (Markdown, HTML, PDF, SVG,
  requirements-trace CSV) structured after the public NASA PDR template and AFSC technical-review outcomes.

### Compliance and propellers

- **Compliance matrix** (`acd compliance`, Reports tab): each requirement of the open project reported against the
  sized design, with its source.
- **Propeller design module** with acoustics (see the user guide for its verification status).

### Reports

A detailed buildup report in **PDF, Excel, HTML, JSON and CSV**: constraint diagram, weight buildup, mission,
margins, requirements traceability (each constraint with its source document, paragraph and page), stability
and trade studies.

### Mission editor, scripting and import

- **Mission editor** with a preset palette, drag-to-reorder segments and a profile sketch.
- **Python scripting API** (`acd_mdo.api`) and a **plugin SDK** for custom aero models, weight models,
  constraint kinds and mission segments.
- **Model import** from AVL, OpenVSP and XFLR5 files as starter projects (`acd import`).

### In development

Design through to the outer mold line (three-view and STEP, IGES, `.vsp3`, STL export, automatic or guided), aircraft database and uncertainty analysis, a propeller design module with acoustics, in-app learning
material, a Mac-native build and an iPad app are being built now (the browser version is already live). They appear in the
user guide's [status page](https://bennygodwinm.github.io/AVIDES/development/status.html) as they land.

## Screenshots

| | |
|---|---|
| ![Overview](docs/images/overview.png) | ![3D weight surface](docs/images/surface.png) |
| **Overview:** key numbers, a small diagram, the weight buildup and constraint margins | **3D surface:** takeoff weight over wing and thrust loading, with the feasible envelope |
| ![Trade study](docs/images/pareto.png) | ![OpenMDAO optimizer](docs/images/mdo.png) |
| **Trade study:** Pareto front across objectives | **Optimizer:** active constraints, multipliers and sensitivities |
| ![Requirements](docs/images/requirements.png) | ![Weight buildup](docs/images/buildup.png) |
| **Requirements:** sourced rules mapped to constraints | **Buildup:** mass breakdown and margins |
| ![Tools](docs/images/tools.png) | ![Reports](docs/images/report.png) |
| **Tools:** SU2, AVL, XFOIL, OpenVSP and structures hooks | **Reports:** PDF, Excel, HTML, JSON, CSV |
| ![Tiltrotor](docs/images/vtol-tiltrotor.png) | ![Mission editor](docs/images/mission-editor.png) |
| **Rotorcraft:** tiltrotor sizing | **Mission editor:** segments, presets and profile sketch |

## Install

### Windows

Download the **MSI installer** or the **portable zip** from the
[latest release](https://github.com/BennyGodwinM/AVIDES/releases), together with `SHA256SUMS.txt`.

- The MSI installs per machine, upgrades in place and can add the command line programs to your `PATH`. Optional
  features: the bundled Python/OpenMDAO engine, Start menu shortcuts, and AVL and XFOIL. Silent install:
  `msiexec /i <installer>.msi /qn`.
- The zip has the same contents and needs no installation.
- The app **updates itself** from GitHub Releases: it checks at startup (you can turn that off), shows the
  release notes, and installs only if you accept; downloads are verified against `SHA256SUMS.txt`.
  From the command line: `acd update`.

### macOS

Disk images for Apple silicon (`acd-<version>-macos-arm64.dmg`) and Intel (`acd-<version>-macos-x64.dmg`) are attached to
each release; see [Downloads](https://bennygodwinm.github.io/AVIDES/downloads.html) for the install steps. The Mac
build has had no hands-on testing on a Mac yet (that starts in January, with signing), so treat it as a first
build, and build from source (see below) if you prefer. Tool discovery finds SU2 and Gmsh bundled in the app and in
Homebrew locations.

### In the browser and on iPad

The whole app runs in a browser, with nothing to install, at <https://bennygodwinm.github.io/AVIDES/app/> (Safari on an
iPad works too). It runs the built-in Rust optimizer, builds the reports on your device and can sync projects, with
optional client-side encryption. The OpenMDAO engine and the external tools need the desktop app; see
[Use it in a browser](https://bennygodwinm.github.io/AVIDES/getting-started/browser.html). A native iPad app follows in v1.1.

## Quick start

```sh
# Size the bundled lightweight fighter and write reports
acd run examples/fighter.toml --out out

# The same, with SI display
acd run examples/fighter.toml --units si

# Start a project from an aircraft class, with FAR 25 climb cases for a twin
acd new --class transport --requirements far25 --engines 2 --out my_transport.toml

# A trade study: takeoff weight against program cost
acd pareto examples/fighter.toml --objectives w0,cost

# Gradient-based optimization with OpenMDAO
acd-mdo run examples/turboprop_trainer.toml --out out

# Desktop app with live sliders
acd-ui
```

`acd example` prints the example project, `acd check project.toml` validates one, and `acd --help` lists every
command. The full reference is in the [CLI guide](https://bennygodwinm.github.io/AVIDES/reference/cli.html).

## An example project

A project is one TOML file. This is the smallest one that sizes a jet:

```toml
name = "Minimal jet"

[aero]
cd0 = 0.02
k1 = 0.1
cl_max_clean = 1.4
cl_max_takeoff = 1.8
cl_max_landing = 2.2

[propulsion]
kind = "high_bypass"

[masses]
payload = "1000 kg"

[[constraints]]
name = "Cruise"
type = "cruise"
altitude = "10000 m"
mach = 0.8

[sweep]
ws_min = 2000
ws_max = 6000
```

Add `[[mission]]` segments and more `[[constraints]]` (takeoff, landing, turn, climb, FAR cases) as needed; every
key is in the
[project file reference](https://bennygodwinm.github.io/AVIDES/reference/project-file.html), and more than
forty working projects (classes, layouts, weight models, FAR cases, CFD, stability) are in [`examples/`](examples).

## Documentation

- **[User guide](https://bennygodwinm.github.io/AVIDES/)** (website, PDF and LaTeX): getting started, workflow,
  theory with equations and book page references, ten short recipes and four worked projects, and the reference
  for every option. It is built from [`docs/`](docs) and redeployed on every merge to `main`.
- In the app, press **? Guide** for searchable help on every input, with a Quick tour.
- [`python/README.md`](python/README.md) covers the OpenMDAO engine and the scripting API.
- [`CHANGELOG.md`](CHANGELOG.md) lists every change by release.

## Architecture

```
crates/acd-core          engine: units, atmosphere, constraints, mission, sizing, weights, aero buildup,
                         rotorcraft, stability, loads, sweeps
crates/acd-cli           `acd` command line
crates/acd-ui            `acd-ui` desktop app (egui): all tabs, live solve on worker threads
crates/acd-mdo           bridge to the OpenMDAO engine and the native optimizer (`acd-mdo`)
crates/acd-opt           pure-Rust SLSQP-class optimizer, no Python
crates/acd-requirements  sourced requirements library (MIL-STD-3013, JSSG-2001B, textbook values)
crates/acd-report        PDF, Excel, HTML, JSON and CSV reports
crates/acd-tools         adapters for SU2, Gmsh, AVL, XFOIL, OpenVSP, CalculiX, MYSTRAN, ASWING, DUST, MBDyn
crates/acd-update        self-update from GitHub Releases
crates/acd-validation    textbook worked examples as tests
crates/acd-bench         performance benchmarks
python/acd_mdo           Python/OpenMDAO engine, scripting API and plugin SDK
data/requirements        requirements library data (TOML)
examples/                sample projects
docs/                    user guide (Sphinx, MyST, Furo)
packaging/               Windows MSI and zip, macOS bundling
```

Design rules: the Rust engine solves the constraint diagram and weight closure in milliseconds so the UI is
live; every change re-solves on a worker thread and stale results are discarded. The Python engine implements
the same physics (parity is tested against golden fixtures) and adds exact derivatives and optimizers. External
tools run as separate programs so their licenses stay separate.

## Build from source

You need a recent stable Rust toolchain (MSRV 1.89). Python 3.10 or newer with the packages in
`python/requirements.txt` is needed for the OpenMDAO engine.

```sh
git clone https://github.com/BennyGodwinM/AVIDES.git
cd AVIDES
cargo build --release --workspace
cargo test --workspace

# Python engine
pip install -r python/requirements.txt
python -m pytest python

# Run
cargo run --release -p acd -- run examples/fighter.toml --out out
cargo run --release -p acd-ui
```

On Linux the desktop app needs `libxkbcommon-x11-0` and a GL driver. Build the user guide with
`pip install -r docs/requirements.txt && bash docs/build.sh site` (add `pdf` for the PDF; it needs XeLaTeX).
Windows packaging is described in [`packaging/README.md`](packaging/README.md).

## Troubleshooting and support

- **The OpenMDAO tab says the engine is not found.** The MSI installs the bundled Python engine as an optional
  feature; with the zip, set the engine location on the OpenMDAO tab or `ACD_MDO_ENGINE`. The Rust engine, the
  trade study and the native optimizer work without Python.
- **`acd-ui` does not start on Linux.** Install `libxkbcommon-x11-0` and a GL driver, or run with
  `LIBGL_ALWAYS_SOFTWARE=1`.
- **A project is rejected.** Unknown keys and physically invalid values are rejected by name; the message says
  which field. `acd check project.toml` validates without solving.
- **An external tool shows "not installed".** Tools run as separate programs; the Tools tab shows the path it
  searched. AVL, XFOIL, SU2 and Gmsh ship with the Windows installer as optional features.
- More in the [troubleshooting page](https://bennygodwinm.github.io/AVIDES/reference/troubleshooting.html).
  Bugs and questions go to [GitHub issues](https://github.com/BennyGodwinM/AVIDES/issues); please include the
  project file and the output of `acd --version`.

## Contributing

Issues and pull requests are welcome. Please read [`docs/development/contributing.md`](docs/development/contributing.md)
first. In short:

- Keep pull requests small and linked to an issue and a milestone.
- Add one changelog fragment, `changelog.d/<slug>.<added|changed|fixed|removed>.md`, with the plain user-facing line
  (see [`changelog.d/README.md`](changelog.d/README.md)); do not edit `CHANGELOG.md` itself. Docs-only or internal
  PRs take the `skip-changelog` label instead.
- Update the user guide in `docs/` for any user-facing change; the **Docs gate** check fails code changes
  without a `docs/` change unless the PR carries the `docs-none` label.
- `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test --workspace` and `python -m pytest python` must pass.
- Cite the source (book and page, or specification paragraph) for every new equation or number.

## Roadmap and releases

Versions follow [Semantic Versioning](https://semver.org/) and map to GitHub milestones: constraint diagram
(v0.1), methods and mil-spec library (v0.2), optimization (v0.3), reports and external tools (v0.4),
unconventional layouts (v0.5), external tools, CFD and rotorcraft (v0.6), and release and docs (v1.0), with
commercial certification after 1.0. See the [milestones](https://github.com/BennyGodwinM/AVIDES/milestones) and
[`RELEASING.md`](RELEASING.md).

Releases are automatic: bumping the workspace version in `Cargo.toml` and merging to `main` tags the release,
builds the Windows MSI and zip, and publishes them with the notes from `CHANGELOG.md`.

## License

The aircraft database (`data/aircraft/`) is not under the MIT licence: most of it comes from Wikipedia under CC BY-SA 4.0
(see [its terms](data/aircraft/README.md)).

AVIDES is released under the [MIT License](LICENSE) and is free to use, modify and distribute. External tools
that it can drive (SU2, Gmsh, AVL, XFOIL, OpenVSP and others) are separate programs under their own licenses;
the Windows installer's bundled copies are listed in `packaging/windows/THIRD-PARTY-AVL-XFOIL.txt`. Airfoil coordinates bundled in the source tree come from the UIUC Airfoil
Coordinates Database and are credited in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Citing AVIDES

If AVIDES contributes to published work, please cite the repository and the version you used, for example:
*AVIDES: Air Vehicle Integrated DEsign Synthesis, version 0.x.y, https://github.com/BennyGodwinM/AVIDES*.
Results are only as good as the inputs: the user guide marks which models are verified against textbook worked
examples and which are partly verified.

## References

The methods and numbers come from these sources, cited by equation and page in the user guide:

- D. P. Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed., AIAA.
- J. Roskam, *Airplane Design*, Parts I to VIII, DARcorporation.
- E. Torenbeek, *Synthesis of Subsonic Airplane Design* (1982) and *Advanced Aircraft Design* (2013).
- L. M. Nicolai and G. E. Carichner, *Fundamentals of Aircraft and Airship Design*, Vol. 1, AIAA.
- J. D. Mattingly, W. H. Heiser and D. T. Pratt, *Aircraft Engine Design*, 2nd ed., AIAA.
- A. K. Kundu, *Aircraft Design*, Cambridge University Press.
- MIL-STD-3013, JSSG-2001B, MIL-HDBK-1797, and FAR/CS Parts 23 and 25.
- OpenMDAO (NASA), SU2, Gmsh, AVL (M. Drela, H. Youngren), XFOIL (M. Drela) and OpenVSP (NASA).
