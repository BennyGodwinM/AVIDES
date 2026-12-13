# Design checks

Every report-only section already judges its own result: static margin and tail volumes in [stability](stability.md), CG range in [balance](balance.md), nose load and tip-back in [landing gear](landing-gear.md), and so on. The design checks gather those verdicts into one list so one glance tells you how many pass, warn or fail. By default this is reporting only: no check changes the sizing, the constraint diagram or the optimizer. Three carrier checks can be switched on as optimizer constraints (see [Checks as optimizer constraints](#checks-as-optimizer-constraints)).

## What is collected

Each check has a section, a name, a value, an expected range and a status.

| Section key | Source of the checks |
| --- | --- |
| `stability`, `balance`, `landing_gear`, `supersonic`, `solar`, `carrier`, `ir_signature`, `powertrain` | The `checks` list the section already computes, copied as is. |
| `multimission` | One check per mission: the weight closure converges. |
| `family` | Per variant: the weight closure converges, the wing loading is within the stall and landing ceiling, and the installed thrust or power covers the constraint-diagram requirement. |
| `aeroelastics` | Divergence and flutter speed (and the external solver values when given) against `margin_factor * VD` (14 CFR 25.629(b)(1)). |

A section appears only when the project has its table and a feasible design point exists. A section whose checks can only warn still lists every check, so a clean report shows the count, not silence.

Statuses:

- **pass**: inside the expected range.
- **warn**: outside the usual range for the aircraft class, but not a hard limit.
- **fail**: a hard limit is missed (or a variant or mission does not close).

## Where it shows up

- `acd run project.toml` prints a "Design checks" block with the pass, warn and fail counts and every failing check.
- `acd run project.toml --strict` does the same and then exits with status 1 when any check fails. All requested reports are written first, as with an infeasible project. Warnings do not fail the run.
- The HTML report has a "Design checks" section near the top, failures first.
- `solution.json` has a `design_checks` key with a `checks` array (`section`, `name`, `value`, `lo`, `hi`, `status`, `note`).
- `--out` and `--format csv` write `design_checks.csv` with the same columns.
- The Overview tab in the desktop app shows the counts and the failing checks in a card beside the margins.

Example: `examples/landing_gear_light.toml` (stability, balance and landing gear checks together).

## Checks as optimizer constraints

Both optimizers (the native Rust SLSQP engine and the OpenMDAO engine) design over wing loading `W/S`, thrust or power loading, and optionally wing aspect ratio, sweep and thickness (`[mdo.geometry]`) or any numeric project field. A design check can become a constraint only when its value is a closed-form function of those variables. The audit below went through every check; only the carrier wing-loading checks qualify, the rest stay report-only.

| Section | Check | Depends on | Constrainable | Why |
| --- | --- | --- | --- | --- |
| `carrier` | Wing loading over Eq. 5.10 limit (also Catapult launch airspeed over stall, the same limit) | `W/S`, `CLmax` takeoff (moves with the wing geometry) | yes | Closed form `W/S <= 0.5 rho Va^2 CLmax_to / margin^2`. Needs `catapult_end_speed` |
| `carrier` | Approach sink rate | `W/S`, `CLmax` landing | yes | Closed form: the sink rate `margin Vs_land sin(gamma)` rises with `sqrt(W/S)` |
| `carrier` | Engaging speed over arresting gear limit | `W/S`, `CLmax` landing | yes | Closed form in `W/S`. Needs both arresting limits |
| `carrier` | Landing mass over arresting gear limit | takeoff mass `W0` | no | Depends on the sized mass from the weight closure, not on a design variable directly; the arresting-gear limit is a chart value |
| `carrier` | Deck run and austere ground roll over length | `W/S`, `T/W`, `W0`, thrust at 70 % liftoff speed | no | Numeric integral with a switch when the aircraft cannot accelerate; no smooth closed form |
| `carrier` | Gear stroke, overturn angle, tire pressure over CBR | landing gear geometry, `W0` | no | Geometry inputs, not optimizer variables |
| `family` | Wing loading within limit, thrust covers constraints | `W/S`, `T/W` per variant | no | The base-design limits are already the stall and landing constraints of the diagram; the variant sizing is a derived report |
| `stability` | Static margin, tail volume coefficients, Cm_alpha, Cn_beta, Cl_beta, control surface ratios | tail area and arm, CG, `AR`, sweep, wing area | no | Needs the tail, CG and mass layout of `[stability]` and `[balance]`; the wing area only enters through `W0/(W/S)`. Not wired in this release, the largest candidate for a later one |
| `balance` | CG range, load-state margins | item masses and stations | no | Mass layout, not a design variable |
| `landing_gear` | Nose load, tip-back, tail strike, overturn, tire checks | CG range, gear geometry | no | Geometry inputs |
| `supersonic` | Wave-drag efficiency, area distribution | area ruling inputs | no | Area-distribution inputs, not optimizer variables |
| `solar` | Energy margin, night endurance, cell coverage, cruise CL over 0.9 CLmax | `W0`, cruise `W/S`, day and night model | no | Energy balance over a day; the cruise CL check is a W/S ceiling and is the next candidate |
| `ir_signature` | Detection range | engine and surface temperatures | no | Signature model, not an optimizer variable |
| `powertrain` | Takeoff mass over baseline, battery fraction, hybrid engine load, swap range | architecture inputs | no | Architecture comparison after sizing |
| `multimission` | Weight closure per mission | mission list | no | Closure is already enforced by the optimizer for the primary mission |
| `aeroelastics` | Divergence and flutter speed over `VD` | structure and aspect ratio, sweep | no | Needs the structures box and a solver result; not smooth enough to differentiate here |

Switch the constrainable ones on in the `[mdo]` table of the project:

```toml
[mdo.check_constraints]
enabled = true                 # default false: no change to any result
sections = ["carrier"]         # default; the only section that can be constrained so far
checks = ["Approach sink rate"]  # optional: default every carrier check that has its inputs
```

Each selected check becomes the inequality `W/S / ws_max - 1 <= 0`, the same form and scale as the stall and landing wing-loading constraints, where `ws_max` is the check's own wing-loading ceiling at the current lift coefficients. When the optimizer moves the wing geometry, `CLmax` moves with it, so the ceiling follows aspect ratio and sweep. The checks keep their report names and ranges; the constraint holds exactly where the report check passes. The constraint table in the result lists them as `carrier: <check name>` with kind `check`, a multiplier and the ceiling in `ws_max`.

The checks are not part of the start-point scan, as for any constraint that is not a pure sizing envelope: the optimizer starts on the constraint envelope and is pulled to the ceiling. Selecting a check whose inputs are missing (for example Eq. 5.10 without `catapult_end_speed`) is an error. `examples/carrier_trainer_checks.toml` uses all three.

## Limits

The ranges and thresholds are each section's own; this page adds none. The compliance matrix of the requirements (met or not at the design point) is a separate list and is not repeated here.
