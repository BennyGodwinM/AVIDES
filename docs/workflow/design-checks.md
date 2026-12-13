# Design checks

Every report-only section already judges its own result: static margin and tail volumes in [stability](stability.md), CG range in [balance](balance.md), nose load and tip-back in [landing gear](landing-gear.md), and so on. The design checks gather those verdicts into one list so one glance tells you how many pass, warn or fail. This is reporting only. No check changes the sizing, the constraint diagram or the optimizer.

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

## Limits

The ranges and thresholds are each section's own; this page adds none. The compliance matrix of the requirements (met or not at the design point) is a separate list and is not repeated here.
