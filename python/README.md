# acd_mdo: the OpenMDAO engine

Gradient-based optimization and post-optimal constraint analysis for `acd` project files.
The Rust engine stays the fast default (constraint diagram, 3D surface, 1-D minimum search).
This engine is what the `acd-mdo` crate runs when you want more than that.

## What it does

| Capability | Details |
|---|---|
| Same physics as the Rust core | `physics.py` mirrors `acd-core` line for line: ISA, lapse models, master equation, integrated takeoff roll, landing/stall limits, Breguet mission; the **Torenbeek** and **Loftin/Scholz** method overlays; every **layout** (canard, tandem, flying wing, BWB, twin boom) and **lift system** (STOL, lift+cruise, tiltrotor, vectored thrust, with hover floors); and the **simple, Raymer and Roskam weight models** (custom constants too). Golden fixtures from the Rust engine for all examples, plus the examples under each method, hold it to 1e-12 (statistical weight closure 1e-8). |
| Loud about what it does not model | Any project field the engine does not know is an error that names the field (`unsupported field(s) 'x'`), so a Rust feature that Python lacks can never give a silently different answer. |
| OpenMDAO model | `design` (W/S, T/W or P/W) → `constraints` → `mission` → `weights` → `objective`. Every numeric project input (CD0, CLmax, payload, each constraint's speed/altitude/distance, each mission segment's range/SFC, ...) is an OpenMDAO input. |
| Exact derivatives | Complex-step partials for the physics (with automatic sparsity colouring), analytic partials for the weight closure. Every run checks the totals against central finite differences. |
| Optimizers | SciPy SLSQP (default), COBYLA, trust-constr. pyOptSparse optimizers (IPOPT, SNOPT, PSQP, NSGA2, ALPSO) only if you install pyOptSparse yourself; not available on Windows and not shipped. `--version` lists the optimizers usable now. |
| Objectives | `takeoff_weight`, `empty_weight`, `fuel_weight`, `wing_area`, `installed` (SL static thrust or power), or a weighted blend `{ takeoff_weight = 1, fuel_weight = 0.5 }` (each term normalised). |
| Extra design variables | Free any project input between bounds, e.g. `{ param = "aero.cl_max_takeoff", lower = 1.6, upper = 2.4 }`. |
| Constraint analysis | Active set, Lagrange multipliers (non-negative least squares on the KKT stationarity condition), active bounds, KKT residuals, margins for every constraint, plus smooth "reachability" constraints (CL ≤ CLmax, field long enough to rotate, positive thrust lapse) that the Rust engine reports as "impossible". |
| Post-optimal sensitivities | d(optimum objective)/d(every input) and elasticities, from the envelope theorem: df*/dp = ∂f/∂p + Σ λᵢ ∂gᵢ/∂p. Tests confirm them against re-optimization. |
| Multistart | Latin-hypercube starts; reports how many converged and how many distinct optima were found. |
| Parallel studies | Multistart, Pareto and parametric runs are independent optimizations and run in a process pool (`workers`, default auto: all cores once a batch has 48+ runs; below that, one process is faster than paying ~1 s per worker start-up). |
| Pareto fronts | Epsilon-constraint method between any two objectives. |
| Parametric studies | Re-optimize for a list or range of values of any input (unit strings accepted), recording the optimum and the active set at each value. |
| Outputs | `mdo.json` (everything), `mdo_report.html` (self-contained, with the constraint diagram), CSV tables for constraints, sensitivities, Pareto points and parametric studies. |
| Rust cross-check | `acd-mdo` passes the Rust optimum along; the result states whether the two engines agree. |

## Use

Through the Rust bridge (normal use; `acd-mdo` ships next to `acd.exe`):

    acd-mdo engine                                        # which Python/OpenMDAO will be used
    acd-mdo run examples/turboprop_trainer.toml --out out
    acd-mdo run examples/fighter.toml --set multistart=64 --set optimizer=COBYLA
    acd-mdo run examples/fighter.toml --json              # full result as JSON

`acd_mdo::cli::{MdoArgs, run_mdo}` let the main `acd` CLI offer the same thing as `acd mdo`.

Directly from Python (development):

    pip install -r python/requirements.txt
    cd python && python -m acd_mdo ../examples/fighter.toml --out ../out

## The `[mdo]` table

`acd run` ignores this table; `acd-mdo run` reads it. All keys are optional.

```toml
[mdo]
optimizer = "SLSQP"            # SLSQP | COBYLA | trust-constr | IPOPT | SNOPT | ...
objective = "takeoff_weight"   # or { takeoff_weight = 1.0, fuel_weight = 0.5 }
tol = 1e-10
maxiter = 300
multistart = 8
seed = 0
workers = 0                    # processes for multistart/Pareto/parametric; 0 = auto
check_totals = true
sensitivities = true
ws_bounds = ["40 psf", "120 psf"]     # default: the [sweep] range
loading_bounds = [0.1, 2.0]           # default: from the constraint envelope
design_variables = [ { param = "aero.cl_max_takeoff", lower = 1.6, upper = 2.4 } ]
pareto = { objectives = ["takeoff_weight", "installed"], points = 11 }
# Wing geometry (see examples/mdo_geometry_fighter.toml): list geometry.aspect_ratio,
# geometry.sweep (deg) and geometry.thickness in design_variables to optimise them.
geometry = { aspect_ratio = 3.5, sweep = 35.0, thickness = 0.06 }
parametric = [
  { param = "constraints.0.distance", values = ["1200 ft", "1500 ft", "2000 ft"] },
  { param = "aero.cd0", lower = 0.018, upper = 0.026, points = 5 },
]
```

Parameter paths are `aero.<field>`, `propulsion.<field>`, `masses.<field>`,
`constraints.<index>.<field>` and `mission.<index>.<field>`, with indices counted from 0 in file
order. `mdo.json` lists every available path under `sensitivities`.

## How the Rust side finds Python

`acd-mdo` runs `python -m acd_mdo --stdin` and exchanges JSON over stdio. Python is found from
`--python`, then `ACD_PYTHON`, then a runtime bundled next to the executable
(`runtime/python.exe`), then `python3` / `python` on `PATH`. The engine package is found from
`--engine`, `ACD_MDO_ENGINE`, `engine/` next to the executable, then (debug builds only) the
source tree's `python/`.

Windows releases bundle both: `python/bundle_windows.ps1` unpacks the official embeddable
CPython, installs `requirements.txt` into it and copies `acd_mdo`, so users need nothing else.

## Tests

    python -m pytest python -q                      # physics, parity, optimizer, analysis, CLI
    cargo test -p acd-mdo                           # Rust -> Python bridge, end to end

`tests/data/golden/*.json` are the project (exactly as the Rust bridge serialises it) plus the
Rust solution for every example, and for seven examples under each of the Torenbeek and Loftin
methods. After changing Rust physics run `python python/tools/update_golden.py` and bring
`physics.py` back into agreement. CI regenerates the fixtures from the Rust code in the checkout
(`update_golden.py --out DIR`, tests read `ACD_GOLDEN_DIR`) so drift cannot hide behind stale files.

## Known limits

* The model is the Rust model: parabolic polar with layout deltas, and the weight models above.
  When a new feature lands in Rust, mirror it in `physics.py` and `project.py`. Until you do,
  the strict loader rejects projects that use it, and the CI job "Python physics vs the CURRENT
  Rust engine" fails if existing physics drifted.
* Torenbeek's second-segment engine-out requirement (Eq. 9.7) is not reachable from a Rust
  constraint kind, so it is not modelled here either.
* OpenMDAO's own `trust-constr` wrapper drops all but the last entry of each vector constraint
  (OpenMDAO 3.4x), so `trust-constr` is driven directly through SciPy with the model's
  analytic totals.
* pyOptSparse optimizers (IPOPT, SNOPT, PSQP, NSGA2, ALPSO) are untested here: pyOptSparse has no PyPI wheel
  and no Windows build, and cyipopt has no win_amd64 wheel either. Without pyOptSparse the engine stops with an
  error naming what to install; `python -m acd_mdo --version` lists the usable optimizers under `capabilities`.

## Wing geometry design variables

`[mdo.geometry]` gives the reference planform that the project's polar belongs to (the polar must
exclude wave drag). Add `geometry.aspect_ratio`, `geometry.sweep` (degrees) and `geometry.thickness`
(t/c) to `design_variables` to optimise them. Scaling relative to the reference planform, with sources
checked against the project library (book, equation, page):

| Effect | Model | Source |
| --- | --- | --- |
| Induced drag | `K1 = 1/(pi A e)` with empirical Oswald `e(A, sweep)` | Raymer 6th ed. Eqs. 12.47-12.49, p. 444 |
| Wing CD0 | wing share (`wing_cd0_share`, 0.30) scales with the wing form factor; `xcm` 0.3 | Raymer Eq. 12.30, pp. 422-423 |
| CLmax | scales with `cos(sweep)` | Raymer Eq. 12.15, p. 405 |
| Wing mass | `A^x (t/c)^-0.4 / cos(sweep)`; `ar_exponent` 0.785 fighter, 0.5 transport | Raymer Eq. 15.1 p. 572, Eq. 15.25 p. 574 |
| Drag divergence | Korn with simple sweep theory, `kappa` 0.87 | Torenbeek (2013) Eqs. 10.46-10.48, pp. 301-302 (kappa 0.95 supercritical) |
| Wave drag ramp | `20 (M - Mcrit)^4`, `Mcrit = Mdd - (0.1/80)^(1/3)`, `wave_drag = false` disables | Malone and Mason 1995, **not in the library: still VERIFY** |

The conventional-section kappa 0.87 is Mason's value, also not in the library. Raymer gives drag divergence
only as charts (Figs. 12.29-12.30), and Torenbeek (p. 87) says no analytic wave-drag expression is reliable, so
treat wave drag as indicative. The Torenbeek and Loftin overlays use the same scaled polar but no wave drag. The
Rust engine ignores the table, so geometry runs have no Rust parity counterpart.
