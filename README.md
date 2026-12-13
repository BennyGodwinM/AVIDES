# Constraint-Optimization

Open-source aircraft constraint analysis and sizing for Windows, written in Rust. Fast and
multi-threaded; a CLI and a desktop UI share one engine.

**Status: early (see CHANGELOG.md for the current version).** It sizes a fixed-wing aircraft from a constraint diagram and finds the
minimum-weight design point. See `docs/research-brief.md` for what is implemented, what is
still to be verified against the textbooks, and the roadmap.

## What works now

* Constraint library: cruise, sustained turn, climb, specific excess power, ceiling, takeoff
  ground roll, landing roll, stall (Mattingly/Nicolai master equation).
* Jet and propeller propulsion lapse models (jet models checked against Mattingly, *Aircraft Engine Design* 2e).
* Takeoff constraint uses Mattingly's integrated ground roll plus rotation distance.
* Mission fuel fractions (Breguet) coupled to wing loading through L/D.
* Weight closure over `(W/S, T/W)`: an interactive 3D surface, the constraint envelope on it,
  and the minimum of the chosen objective (takeoff, empty or fuel weight).
* Units: inputs may be written `"5000 ft"`, `"250 kt"`, `"100 psf"`; display in SI or imperial.
* Reports: self-contained HTML (diagram, weight buildup, mission, margins), JSON, CSV, PDF and Excel.

* OpenMDAO optimizer (`acd-mdo`): gradient-based optimization with the same physics, active
  constraints and Lagrange multipliers, KKT and derivative checks, post-optimal sensitivities
  of the optimum to every input, multistart, Pareto fronts, parametric studies, extra design
  variables, parallel studies, and the same textbook methods, layouts and weight models as the Rust engine (unsupported fields are rejected by name). See `python/README.md`.

Also shipped: PDF, Excel, HTML, JSON and CSV reports; ASWING, DUST, MBDyn, MYSTRAN and CalculiX
adapters (`acd tools`); Mattingly, Torenbeek, Loftin, Raymer, Nicolai and Roskam constraint methods;
class templates with a military requirement library; and conventional plus unconventional layouts.

Also in the repository: FAR 23 and 25 requirement presets with balanced field and one-engine-inoperative climb,
component weight buildups (Raymer, Roskam Part V, Torenbeek, Nicolai), a drag buildup and an SU2 CFD polar
(`[aero_buildup]`, `[aero_cfd]`), DAPCA IV program cost as an objective, a Requirements tab, AVL and XFOIL tool hooks,
auto-update from GitHub Releases (`acd update`), and the user guide (`docs/`, built with Sphinx).

New and still partly built: the `acd-oml` crate lays out the sized aircraft (wing and tail planform, fuselage with
compartments, engines and inlets, rotors, landing gear, fuel volume, mass and balance with the static margin, area rule)
and writes STL; the `acd oml` command, STEP, IGES, SVG and OpenVSP exports are in open pull requests (see the user
guide page *Layout and OML* and `CHANGELOG.md`).

Not done yet: more layouts and requirement sets (see the open issues and milestones), the
commercial FAR/CS cases beyond the climb and field-length rules, and macOS builds. Flight dynamics is
out of scope; this is a design tool.

## Use

    cargo run --release -p acd -- run examples/fighter.toml --out out
    cargo run --release -p acd -- run examples/fighter.toml --units si
    cargo run --release -p acd-ui            # desktop app with live sliders
    cargo run --release -p acd-mdo -- run examples/turboprop_trainer.toml --out out   # OpenMDAO

`acd example` prints the example project. Windows builds (portable zip, MSI installer and checksums) are attached to each
[GitHub release](https://github.com/BennyGodwinM/Constraint-Optimization/releases); a version bump
merged to `main` publishes one automatically (see `RELEASING.md`).

## Layout

    crates/acd-core   engine: units, atmosphere, constraints, mission, sizing, sweeps, reports
    crates/acd-cli    `acd` command line
    crates/acd-ui     `acd-ui` desktop app (egui)
    crates/acd-mdo    bridge to the OpenMDAO optimizer (`acd-mdo` binary and library)
    crates/acd-oml    layout and outer mold line from the sizing result (wing, tails, fuselage, gear, balance, STL)
    crates/acd-tools  external tool adapters (ASWING, DUST, MBDyn, MYSTRAN, CalculiX, SU2, AVL, XFOIL)
    crates/acd-update auto-update from GitHub Releases
    python/           `acd_mdo` Python/OpenMDAO engine run by acd-mdo
    examples/         sample project files

MIT licensed.
