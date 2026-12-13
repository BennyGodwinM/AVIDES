# Scope and fidelity

AVIDES is a **conceptual and preliminary design** tool. It answers questions such as: what wing loading and
thrust loading satisfy this requirement sheet, what takeoff weight does the mission close at, and how does the
answer move when a requirement or an assumption changes.

## What it is

- Textbook methods (Mattingly, Raymer, Nicolai, Roskam, Torenbeek, Sadraey and others), each cited to its
  source, run on a project file you can read and diff.
- A fast, repeatable sizing loop: constraint diagram, mission, weight closure, optimization.
- A place to compare methods side by side and see which assumption drives a result.

## What it is not

- It is **not detailed analysis**. Closed-form drag, lapse and weight models carry the accuracy of the
  statistical data behind them, typically 5 to 15 percent on weights and worse for unusual configurations.
- It is **not a certification tool**. FAR/CS and military requirement presets are design targets with sources,
  not a compliance finding.
- It is **not a flight-dynamics simulator**. Static stability is reported at design level only.

## Fidelity tiers

| Tier | Models | Typical use |
|---|---|---|
| 1 | Closed-form constraint, mission and parametric weights | Requirements trades, first sizing |
| 2 | Component buildups, drag polar from components, report-only loads and structures | Refining a sized concept |
| 3 | External programs (SU2, AVL, XFOIL, OpenVSP, MYSTRAN, CalculiX, ASWING) | Checking a tier 1 or 2 assumption |

Each feature carries a status badge on the [status page](../development/status.md) (`available`, `partial`,
`planned`). Anything marked `partial` has placeholder coefficients or an unverified hook, and its page says so.
How the numbers were checked is on the [validation page](validation.md). Which programs ship in the installer
is on the [tools status page](tools-status.md).
