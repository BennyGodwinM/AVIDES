# Propeller design and noise

The **Propeller** tab and `acd prop` design a propeller for a thrust or power target, analyse it at
any number of operating points, map its efficiency, and predict its noise. It is a fidelity tier
under the sizing: the constraint diagram uses a constant propeller efficiency `eta`, and this module
gives the number to use.

## What it does

- **Design** (Adkins and Liebeck, 1994): a minimum-induced-loss blade for a number of blades,
  diameter, hub ratio, design speed, altitude and rpm, and a power or thrust target. You pick the
  section lift coefficient along the span, or let it use the best lift-to-drag value. The chord is
  capped (`max_chord_ratio`) near the root. The displacement velocity `zeta` is solved so that the
  analysis of the finished blade hits the target exactly.
- **Analysis** (blade element momentum): per element Prandtl tip and hub loss, a bracketed
  inflow-angle solve that also works at zero airspeed, Reynolds and Mach effects on the section
  polar (Viterna-Corrigan extension to +/-180 degrees after stall), and a Du-Selig rotational augmentation (stall delay and drag relief). Outputs are thrust, torque, power, `J`,
  `CT`, `CP`, efficiency, static figure of merit and tip Mach number.
- **Maps**: efficiency, `CT` and `CP` over advance ratio for fixed pitch offsets, and a
  constant-speed (variable pitch) trim that absorbs the design power at each point
  (`constant_speed = true`).
- **Sections**: a parametric polar, or your own table (`polar_file`: an XFOIL save file from the
  XFOIL tool, or `alpha,cl,cd` CSV with `re_ref`), or several XFOIL files at different Reynolds
  numbers (`polar_files = [...]`; the BEMT blends the two nearest in log Reynolds number, so each
  station sees drag at its own Re). `acd prop-polars --naca 4412 --re 6e4,1.5e5,3e5,6e5,1.2e6
  --out polars` runs XFOIL for you and prints the `[airfoil]` snippet; see
  `examples/propeller/light_single_xfoil.toml`. Low-Reynolds drag matters: NACA 4412 has CDmin 0.029
  at Re 6e4 but 0.006 at 6e5.
- **Noise**: harmonic loading and thickness noise (Lowson moving-source form, uniform axial flow,
  compact strips, checked against Gutin's static formula), broadband trailing-edge noise per strip
  (Brooks, Pope and Marcolini, NASA RP-1218), A-weighting, a ground flyover time history with
  atmospheric absorption (ISO 9613-1), and checks against 14 CFR 36 Appendix G and ICAO Annex 16
  Chapter 10 limits when `mtow_kg` is given.

## Project file

```toml
[design]
n_blades = 2
diameter = 1.93          # m
hub_ratio = 0.15
power = 120000.0         # W absorbed (or thrust = N)
cl_design = 0.6          # omit for best lift-to-drag
[design.point]
name = "design"
altitude_m = 2000.0
speed = 60.0             # m/s
rpm = 2400.0

[[points]]               # any number of extra operating points
name = "takeoff"
speed = 35.0
rpm = 2400.0

[noise]
distance_m = 30.0
point = "takeoff"
mtow_kg = 1100.0
flyover_height_m = 300.0
```

`examples/propeller/light_single.toml` is a complete file. Run it with `acd prop examples/propeller/light_single.toml`
(add `--json` for everything, `--out dir` for `blade.csv`, `blade.json` (3D sections, schema `acd-prop-blade/1`, for the OML) and `map.csv`).

## Design-space sweep

A `[sweep]` table (`diameters_m`, `rpms`, `blades`, `max_tip_mach`) designs one propeller per
combination at the design point and compares efficiency, helical tip Mach number and noise (the
flyover LAmax at `flyover_height_m`, or the tonal dB(A) on the arc when the design speed is
below 5 m/s). Combinations above the tip Mach limit are marked infeasible and the non-dominated
(more efficient and quieter) ones are marked Pareto. Run `acd prop FILE --sweep` (add `--out dir`
for `sweep.csv`) or press **Sweep diameter, rpm, blades** in the Propeller tab.

## In the app

Edit the file on the left, press **Design and analyse**, and read the design card, operating-point
table, noise and certification card, then the blade planform, twist and chord, efficiency map,
`CT`/`CP`, directivity and spectrum plots. **Use eta in the sizing** copies the design-point
efficiency into the open project when it is a propeller aircraft, and **Use eta curve** writes the
efficiency of every operating point with a speed into the project's `propulsion.eta_curve`, so
take-off and climb are sized with their own (lower) efficiency instead of the cruise value.
**Use Fixed-pitch curve** and **Use Constant-speed curve** write a dense curve (12 speeds from 30% to
140% of the design speed) instead: the first keeps the blade pitch fixed, the second varies pitch to
absorb the design power at every speed, which is what a constant-speed propeller does. Where no
pitch can absorb that power (low speed, blade stalled) the best pitch that absorbs at most the
design power is used. `acd prop FILE --out DIR` writes both as `eta_curve.toml`. Typical result for
the example: at half the design speed a fixed-pitch blade gives about 0.5 and a constant-speed one 0.75.

## Limits

- Thickness and loading noise assume compact chords and subsonic helical tip Mach number, and no
  quadrupole noise, ground effect or installation effects. Broadband uses BPM trailing-edge noise
  only (no laminar shedding, bluntness or tip noise), developed for low Mach numbers.
- The FAR 36 Appendix G test is a take-off test at a 2500 m point; the flyover level here is a
  level pass at `flyover_height_m`, so treat the check as a screening value. The ICAO Appendix 6
  adjustments were not available and the FAR forms are reused.
- BEMT accuracy against measurements is described in {doc}`propeller-validation`.

## References

Adkins and Liebeck (1994), *Design of optimum propellers*, J. Propulsion and Power 10(5);
Ning (2014), *A simple solution method for the blade element momentum equations*, Wind Energy;
Brooks, Pope and Marcolini (1989), *Airfoil self-noise and prediction*, NASA RP-1218;
Gutin (1936), *On the sound field of a rotating airscrew*; 14 CFR Part 36 Appendix G; ICAO Annex 16
Vol. I, Chapter 10.
