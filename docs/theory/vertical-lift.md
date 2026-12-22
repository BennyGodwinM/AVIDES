---
title: Vertical lift
---

# Vertical lift: helicopters, tiltrotors and eVTOL

The vertical-lift engine (`acd vtol`, the **Vertical lift** tab) sizes aircraft that hover. It uses one
airframe model for every type: groups of rotors with a role, plus an optional wing.

| Rotor role | Meaning | Examples |
|---|---|---|
| `lift` | lifts in hover and edgewise cruise | helicopter main rotor, multicopter rotors |
| `tilt` | lifts in hover, tilts forward to act as a propeller | tiltrotor, tiltwing, tilt-prop eVTOL |
| `cruise` | used only in cruise | pusher on a lift+cruise or compound aircraft |

`kind` is one of `helicopter`, `compound`, `tiltrotor`, `tiltwing`, `lift_cruise`, `multicopter`. The
wing (`[wing]`) carries the fraction `cruise_lift_fraction` of the weight in cruise.

The bundled examples in `examples-vtol/` are a light helicopter, a compound helicopter, a medium tiltrotor, a lift+cruise
eVTOL and a battery quadcopter. They are placeholder-grade: edit the rotor, mass and requirement values for your aircraft.

## Equations

- **Hover** (actuator-disk momentum theory, Johnson, *Helicopter Theory*, ch. 2; Leishman ch. 2):
  $P = T\sqrt{T/(2\rho A)}/\mathrm{FM}$.
- **Vertical climb**: $P = T V_c + T v_i/\mathrm{FM}$ with $v_i = -V_c/2 + \sqrt{(V_c/2)^2 + v_h^2}$.
- **Edgewise forward flight**: induced velocity from $v_i = \kappa v_h^2/\sqrt{V^2+v_i^2}$ ($\kappa = 1.15$),
  profile power $\frac{\sigma c_{d0}}{8}\rho A(\Omega R)^3(1+4.65\mu^2)$ and parasite power $\frac12\rho V^3 f$.
- **Wing-borne cruise**: parabolic polar, power $= D V/\eta$.
- **Weight closure**: structure fraction, powerplant weight from installed power divided by its specific
  power, and fuel or battery energy from hover and cruise power, iterated to convergence.

Constants (the 4.65, default FM, solidity) are textbook values and are editable inputs. The induced-power factor kappa is the rotor-group key `induced_power_factor` (default 1.15; Austin, *Unmanned Aircraft Systems*, Eq. 3.7, gives 1.05 to 1.2 with 1.1 usual for moderate disk loading; values outside 1 to 2 are rejected). The 4.65 and the default solidity and figure of merit are still placeholders until checked against Leishman or Johnson, which are not in the project library.
Several defaults are placeholders until checked against the cited chapters.

## The constraint diagram for vertical lift

Disk loading $T/A$ replaces wing loading as the abscissa and power per unit weight replaces thrust-to-weight.
Hover power per weight rises as $\sqrt{DL}$, so a lighter disk loading is efficient in hover but gives a larger,
heavier rotor and, for edgewise types, a worse cruise. The sweep (`acd vtol file --sweep 100,1200`) re-sizes
the aircraft at each loading, so the gross-mass curve shows the weight-optimal loading.

## Tilt conversion and mission

`acd vtol file --corridor` solves force balance across speed and nacelle tilt (wing lift plus rotor vertical
thrust equal to weight, rotor forward thrust equal to drag) and reports the feasible tilt range and stall-limited
minimum speed. A `[[mission]]` list adds hover, climb, cruise, loiter, descent, reserve and landing segments.

## Checking the figure of merit with a blade design

`acd vtol file --bemt` designs a minimum-induced-loss blade (Adkins and Liebeck, from the propeller module) at the
sized rotor radius, tip speed and solidity, trims the collective so static thrust equals the thrust the sizing asks of
one rotor, and prints the figure of merit the blade-element analysis gives against the one you assumed. Treat it as an
upper bound: the analysis has no root cutout drag, installation loss or wing download, so real rotors land lower (0.7 to
0.8).
## Link to the OML rotors

The `[oml.rotorcraft]` table of an OML project file is a vertical-lift project, not a second set of rotor
fields: the OML takes counts, roles (a `tilt` group gets the tilt pivots), `radius_m`, `blades`, `mount` and
`stowed_in_cruise` from it, and `rotorcraft::size` uses a given `radius_m` as it is while the groups without
one share the rest of the disk area. `acd vtol --oml project.toml` sizes that table, prints each group's
radius and blade count, and warns when the project's `[layout] disk_loading` differs from the table's, or
when a group's `radius_m` is more than 5 % from the equal-radius lifting rotor. The OML table has no
propeller diameter for a cruise group without `radius_m` (the OML sizes it from shaft power, Raymer Eq. 10.23)
and `[[mission]]` is not read from an OML file.

## The Vertical lift tab

The **Vertical lift** tab holds its own project, separate from the fixed-wing one. Pick a preset (helicopter,
tiltrotor or lift+cruise eVTOL) or load a `.toml`, then move the sliders: the aircraft re-sizes on every edit.
The constraint diagram shows hover, climb, one-engine-inoperative and cruise power per weight against disk loading
with the installed-power envelope; drag the orange dot to change the disk loading. The gross-mass plot below it
marks the lightest design. Tables give the mass buildup, the power cases and the rotor and wing geometry. Points above
twice the design value are clipped so the useful region stays visible. A Units switch next to the presets shows the sliders, tables and plots in SI or imperial (lb, psf, kt, ft, hp); the project itself stays SI.

## Sourced examples

`examples-vtol/` also holds four real aircraft. Every input carries a source comment; values that are not published
(figure of merit, wing drag, powerplant specific power) are marked `DERIVED`, `ASSUMED` or `SOLVED` in the file.

The sizing closes the gross weight at a fixed disk loading, so the published MTOW is only a fair check if the
mission closes there. Two inputs are therefore **solved** (calibrated) so that the model reproduces the published MTOW and
empty weight: `payload` (the payload that closes the stated range at MTOW) and `empty_fraction` (published empty weight
minus the model's own powerplant mass, over MTOW). The mass match in the table is by construction. The independent checks
are the **rotor radius** (it follows from the disk loading and weight) and the **installed power**, which comes from the
power cases below and is not fitted:

* hover OGE at the hot-and-high sizing point (4,000 ft / ISA+26 K; 3,000 ft / ISA+24 K for the V-22),
* maximum speed (`max_speed`) and one-engine-inoperative forward flight (`oei_flight_speed`), when set,
* engine power lapse `(rho/rho0)^n` (`engine_lapse_exponent`, 0.8 for the turboshafts) and drivetrain losses
  (`transmission_efficiency`, 0.95).

| Aircraft | Model gross mass | Published MTOW | Model installed power | Published installed power | Error | Model radius | Published radius |
|---|---|---|---|---|---|---|---|
| V-22 Osprey (`v22_osprey.toml`) | 23,859 kg | 23,859 kg | 9,454 kW | 9,180 kW | +3% | 5.79 m | 5.805 m |
| AW609 (`aw609.toml`) | 7,620 kg | 7,620 kg | 2,663 kW | 2,894 kW | -8% | 3.95 m | 3.95 m |
| S-76C++ (`s76.toml`) | 5,306 kg | 5,306 kg | 1,314 kW | 1,375 kW | -4% | 6.71 m | 6.705 m |
| Joby S4 (`joby_s4.toml`) | 2,176 kg | 2,177 kg | 489 kW | not published | n/a | 1.45 m | assumed |

Before these power cases the same examples came out at -36% to +35% in mass, because power was sized for hover at sea
level only and the engines (sized for hot-and-high and one-engine-inoperative cases) came out too small.

What remains: the figure of merit, solidity (S-76) and wing drag are assumed; the fleet data in `data/aircraft` has no
eVTOL and no sizing power for tiltrotors, so the Joby S4 is mostly assumed (its 935 kg battery is a model output, 43% of
MTOW, to be checked against Joby data).

## Predicting the empty weight (NDARC)

The calibrated examples above fit `empty_fraction`. `masses.weight_model = "ndarc"` predicts the empty weight instead,
from the AFDD parametric weight equations of NDARC (Johnson, NASA/TP-2015-218751, chapter 27; regressions on existing
turbine helicopters and tiltrotors, with the NDARC-reported errors of 4.6 to 25% per group, 5.3% for the sum). It applies
to helicopter, compound, tiltrotor and tiltwing projects with fuel engines (`specific_fuel_consumption`), and the weight
lines appear in `acd vtol --json` as `weight_lines`. Groups: rotor blades and hub (AFDD82), gear box and rotor shaft
(AFDD00), interconnect shaft, rotor brake, fuselage (AFDD82), wing (AFDD93, a tiltrotor wing sized by stiffness is
heavier), tails and tail rotor, engines with accessories, support, air induction and cowling, fuel system, rotary-wing
flight controls and landing gear. Powerplant (`powerplant_specific`) is not used: the engine weight is the installed power
over `engine_specific_power` (500 W/N, about 5 kW/kg bare).

NDARC does not predict the cockpit, avionics, electrical, furnishing, environmental and similar groups. They are one
`fixed_equipment` weight, by default 16.7% of gross weight: the median of (published empty weight minus the parametric
groups) over MTOW for the 46 turboshaft helicopters of `data/aircraft` (`python python/tools/ndarc_fleet_check.py`; standard
deviation 0.116, quartiles 0.12 to 0.23; NDARC's own Table 27-20 midpoints, scaled by weight, overpredicted this group by about
60% for the S-76). Geometry the project does not carry comes from ratios (fuselage length 1.95 R helicopter, 3.2 R tiltrotor, wetted
area 0.45 l^2, tail areas 2.0 and 2.5% of disk area, nacelle area from engine weight); override them in an `[ndarc]` table
(`ultimate_load_factor` 3.5, `flap_frequency` 1.10, `fuselage_length`, `fuselage_wetted_area`, `fixed_equipment`,
`engine_specific_power`, `engine_output_rpm` 6000, `drive_limit_fraction` 0.9, `retractable_gear`).

The `_ndarc` examples use the same published inputs as the calibrated ones, with nothing fitted to the aircraft:

| Aircraft | Model gross mass | Published MTOW | Empty / gross, model | Empty / gross, published | Installed power, model | Published | Rotor radius, model | Published |
|---|---|---|---|---|---|---|---|---|
| S-76C++ (`s76_ndarc.toml`) | 5,915 kg | 5,306 kg (+11%) | 0.599 | 0.599 | 1,464 kW | 1,375 kW (+6%) | 7.08 m | 6.705 m |
| V-22 (`v22_osprey_ndarc.toml`) | 25,460 kg | 23,859 kg (+7%) | 0.611 | 0.605 | 10,089 kW | 9,180 kW (+10%) | 5.98 m | 5.805 m |
| AW609 (`aw609_ndarc.toml`) | 8,231 kg | 7,620 kg (+8%) | 0.634 | 0.625 | 2,883 kW | 2,894 kW (0%) | 4.10 m | 3.95 m |

The empty-to-gross ratio, the thing the weight equations predict, is within 1.4% of published for all three. The gross-mass
error is larger because it multiplies through the closure at a fixed disk loading (a heavier aircraft has a larger disk,
more power and more fuel) and through the payload fraction. The V-22 and AW609 are not in the fleet fit (it covers
helicopters only), and the fuselage length of the tiltrotors came from their published lengths. The AW609 uses the published
payload and an assumed 300 km range (the published range and payload are not both at that MTOW). The residual spread of the
fleet fit (standard deviation 0.116 of MTOW) means an individual new design can be 10 to 15% off in empty weight.

NDARC also gives the drag-area trend that sets the default `parasite_coefficient` by kind: D/q = k (W/1000)^(2/3) ft2
(W in lb) with k = 2.5 for current low-drag helicopters (9 for old ones), 1.6 for current tiltrotors and 1.4 for turboprop
aircraft. In m2 per kN^(2/3) that is 0.086, 0.055 and 0.048 (and 0.011 is kept for multicopters, where there is no trend). The
earlier default of 0.011 was about 8 times too small for a helicopter. The trend is the whole aircraft's drag area, so a wing
`cd0` should then be near zero; the calibrated and generic examples that carry a wing cd0 keep an explicit 0.011.

## Requirements

`acd vtol file --requirements SET[:CLASS]` applies a rotorcraft requirement set (FAR 27, FAR 29 Category A,
military and powered-lift placeholders). Each class reports whether its values were verified from the primary
text or are placeholders. The 14 CFR 27.49 hover ceiling and the 29.67 Category A one-engine-out climb are verified. The ADS-33E and
SC-VTOL classes stay placeholders: ADS-33E-PRF gives handling-quality criteria rather than sizing values, and SC-VTOL-01
gives no numeric one-engine-out power margin.

## Python engine and optimization

`python/acd_mdo/rotorcraft.py` mirrors the Rust sizing, and golden fixtures keep the two within 1e-8.
`python -m acd_mdo --vtol project.toml` sizes a project; add `--sweep MIN,MAX` for the disk-loading table or
`--optimize` to minimise gross mass over disk loading, wing loading, figure of merit and tip speed with OpenMDAO
(SLSQP, finite-difference partials). The default variable bounds drive the result, for example the tiltrotor example
moves to the lower disk-loading and upper figure-of-merit bound. Tip speed only matters when a rotor flies edgewise.

## References

Johnson, *Helicopter Theory* (ISBN 978-0-486-68230-3); Johnson, *Rotorcraft Aeromechanics* (ISBN 978-1-107-02807-4);
Leishman, *Principles of Helicopter Aerodynamics* (978-0-521-85860-1); Johnson, *NDARC: NASA Design and Analysis of
Rotorcraft*, NASA/TP-2015-218751, April 2015 (ch. 7 drag, ch. 27 AFDD weight models; free at ntrs.nasa.gov).

:::{figure} /_static/screenshots/ui-vtol-tiltrotor.png
:alt: Vertical lift tab on the tiltrotor example
:class: screenshot

The Vertical lift tab on the medium tiltrotor example.
:::

## Saving, requirement sets and how far to trust a result

Once you edit the Vertical lift tab, its inputs are saved in the project as a `[vtol]` table and come back when you open
it; `acd vtol` reads that table from a saved project. (Versions of AVIDES before this one cannot open a project that has
it.) A requirement set applied on the tab or with `--requirements` is remembered. Sets whose values were not read from
their source are labelled unverified and are not a compliance check.

The results warn when the design is outside what the sizing has been compared with: helicopters and tiltrotors, disk
loading 368 to 1110 N/m2, tip speed 205 to 241 m/s and solidity 0.075 to 0.105, taken from the V-22, AW609 and S-76C++
examples (the S-76C++ tip speed and solidity are assumed values). `acd vtol --json` carries `requirements_basis`,
`warnings` and `record` (AVIDES version and a SHA-256 of the inputs).
