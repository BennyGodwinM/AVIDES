# Requirements trades

A requirements trade answers "what does this requirement cost me?": how much takeoff weight, fuel,
wing area, thrust and money one more 100 nmi of range, 0.1 Mach, 100 kg of payload or 100 ft of
runway adds to the sized design. `acd trade` changes one requirement at a time, re-solves the whole
project with the same solver as `acd run`, and reads the design point back.

## Requirements you can change

| `--vary` name | What is changed |
|---|---|
| `range` | Total mission cruise range; every cruise segment is scaled in proportion |
| `mach` | Mach number of every mission cruise segment |
| `speed` | True airspeed of every mission cruise segment (replaces Mach) |
| `payload` | Payload mass |
| `takeoff` | Distance of every `takeoff_roll` constraint |
| `landing` | Distance of every `landing_roll` constraint |
| `constraint:<name>` | The main value of the named constraint: distance (takeoff, landing, balanced field), stall or climb speed, climb gradient, or Mach (cruise, turn, specific excess power) |

## Sweeping a requirement

```console
$ acd trade examples/fighter.toml --vary range=300:900:5 --vary "constraint:Stall 110 kt=90:130:3" --out trade
```

`--vary <what>=<lo>:<hi>[:n]` sweeps `n` equally spaced values (default 7). Bounds are in the
project's display units (nautical miles or kilometres for range, feet or metres, knots or metres per
second, pounds or kilograms) or carry a unit: `range=500km:1500km`. Repeat `--vary` for several
requirements.

Each row shows takeoff weight, fuel, wing area, installed thrust or power and cost per aircraft, plus the
marginal change in takeoff weight per natural step (100 nmi, 0.1 Mach, 10 kt, 100 lb or kg, 100 ft or m)
from the previous row. A value for which no design closes is printed as `INFEASIBLE` and written to
the CSV with `feasible = false` and the reason; the sweep carries on.

## Which requirement drives weight

After the sweeps (or alone, when `--vary` is omitted and every requirement in the project is
ranked), `acd trade` probes each baseline value by plus and minus `--step` percent (default 10) and
prints a ranking by *elasticity*, the percent change in takeoff weight per percent change in the
requirement. A dimensionless number is the only fair way to compare feet, knots and kilograms. The
same row gives the change in fuel, wing area, thrust and cost per natural step.

Reading it: a payload elasticity of 1.0 means takeoff weight grows in proportion to payload; 0.22 for range
means 10 percent more range costs 2.2 percent more takeoff weight. A negative elasticity means that
relaxing (increasing) the requirement makes the aircraft smaller, as with takeoff distance. A
requirement with elasticity 0 is not active at the design point: it can be moved without cost until it
becomes the driving constraint (sweep it to find where).

## Files

`--out <dir>` writes `trade_<what>.csv` per sweep, `trade_ranking.csv` and `trade.json` (sweeps and ranking, SI).

## Limits

* One requirement at a time; interactions between requirements are not captured.
* The sizing and cost models are the project's own, so the absolute numbers are only as good as the
  weight model (see [Calibration](calibration.md)). Cost is Raymer's DAPCA IV ({cite:t}`raymer2018`, Ch. 18),
  as in [Program cost](program-cost.md).
* The ranking is a local, finite-difference slope about the baseline.
