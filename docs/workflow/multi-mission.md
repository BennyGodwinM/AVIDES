# Multi-mission design

One aircraft often has to fly several missions: a training sortie, a ferry flight with a single pilot and a long leg, a light strike with stores. Add `[[alt_mission]]` tables next to the usual `[[mission]]` list and the solve sizes every mission and takes the heaviest.

## What is computed

1. The primary `[[mission]]` is solved as always: that gives the constraint-diagram design point (W/S and thrust or power loading).
2. Every `[[alt_mission]]` is closed at that same design point with its own payload (default `masses.payload`), reserve factor and segments, using the same weight model, layout and technology factors.
3. The aircraft takeoff weight is the maximum over the missions. That mission drives the design; the others have slack, shown in kg and as a percentage of the envelope weight. The wing area and installed thrust or power of the envelope follow that weight: area = W0 g / (W/S), installed = loading x W0 g.

Output: a table in `acd run`, the HTML report, `solution.json` (`multimission`) and `multimission.csv` (with `--out`). Example: `examples/multimission_trainer.toml`.

## Inputs

```toml
[[alt_mission]]
name = "Ferry"              # unique
payload = "250 kg"          # optional, default masses.payload
fuel_reserve_factor = 1.08  # optional, default masses.fuel_reserve_factor

[[alt_mission.segments]]    # same segment tables as [[mission]]
type = "cruise"
name = "Ferry leg"
range = "900 nmi"
altitude = "20000 ft"
speed = "240 kt"
sfc = "0.5 1/h"
```

## Limits

Report only: the constraint diagram, the design point and `solution.design` are those of the primary mission, so an alternate mission that is much heavier does not move the optimum W/S (re-run with it as the primary mission to see the shifted optimum). Constraint weight fractions (beta) are not varied by mission. The heaviest-mission rule is a bookkeeping rule, not a book equation; each closure is the fuel-fraction sizing of Raymer Ch. 6 and Roskam Part I Ch. 2. Not in the Python OpenMDAO engine (the key is accepted and ignored there).
