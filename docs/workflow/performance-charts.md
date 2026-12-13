# Performance charts

Every feasible project gets two design-level charts computed from the sized design. They are
reported only and never feed the sizing. They reuse the sizing physics: the mission's Breguet
cruise code, the constraint-diagram drag polar and the propulsion lapse.

## Payload-range

The diagram flies the first `cruise` segment of the mission (its altitude, speed or Mach and sfc)
with Breguet's equation (Raymer Eq. 17.23), with the lift coefficient following the weight. Fuel
beyond the fixed and climb segments (start, taxi, takeoff, climb, descent, landing) is flown on that
cruise, divided by the reserve factor.

| Point | Payload | Fuel | Takeoff weight |
|---|---|---|---|
| A: max payload | sized payload | sized fuel | sized |
| B: max fuel | payload reduced by the extra fuel | tank limit | same as A |
| C: ferry | zero | tank limit | empty weight plus tank fuel |

**Placeholder:** the project has no tank model, so the tank limit is 1.3 times the sized fuel
(`TANK_CAPACITY_FACTOR` in `crates/acd-core/src/performance.rs`). Points B and C move with it; A does not.
Loiter, combat and hover segments are not flown separately: their fuel is part of the fuel load.

## Specific excess power map

`Ps = V (T - D) / W` (Raymer Eqs. 17.87 to 17.89) over altitude and Mach at the sized takeoff
weight and 1 g, with the sea-level static installed thrust (or power times propeller efficiency)
scaled by the project's lapse model and the drag from the same polar as the constraints. Cells above
the clean-lift limit are blank. Jets are mapped to 15 km, propeller aircraft to 9 km; the Mach range
follows the engine type.

## Outputs

* `acd run` prints the corner points and the peak Ps and the highest altitude with Ps >= 0.
* `report.html` draws both charts as SVG.
* `--out` writes `payload_range.csv` (`point,range_km,payload_kg,fuel_kg,takeoff_kg`) and
  `ps_map.csv` (`altitude_m,mach,ps_m_s`); `--format csv` writes the same files.
* `solution.json` carries a `performance` object.

## Not yet included

Ps maps at other weights and load factors, energy-maneuverability (Ps against turn rate) charts, and
sustained and instantaneous turn-rate envelopes are follow-ups of the same issue.
