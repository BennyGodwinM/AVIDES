<p align="center"><img src="assets/icons/banner.png" alt="Constraint Optimization" width="100%"></p>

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
* Reports: self-contained HTML (diagram, weight buildup, mission, margins), JSON, CSV.

* OpenMDAO optimizer (`acd-mdo`): gradient-based optimization with the same physics, active
  constraints and Lagrange multipliers, KKT and derivative checks, post-optimal sensitivities
  of the optimum to every input, multistart, Pareto fronts, parametric studies, extra design
  variables, parallel studies, and the same textbook methods, layouts and weight models as the Rust engine (unsupported fields are rejected by name). See `python/README.md`.

Also shipped: PDF, Excel, HTML, JSON and CSV reports; ASWING, DUST, MBDyn, MYSTRAN and CalculiX
adapters (`acd tools`); Mattingly, Torenbeek, Loftin, Raymer, Nicolai and Roskam constraint methods;
class templates with a military requirement library; and conventional plus unconventional layouts.

Not done yet: more layouts and requirement sets (see the open issues and milestones), the
commercial FAR/CS Part 23 and 25 cases, and the user guide site (in review). Flight dynamics is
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
    python/           `acd_mdo` Python/OpenMDAO engine run by acd-mdo
    examples/         sample project files

MIT licensed.
