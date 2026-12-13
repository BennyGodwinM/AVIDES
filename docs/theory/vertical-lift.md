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

Constants (the 4.65, kappa, default FM, solidity) are textbook values and are all editable inputs.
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
(figure of merit, wing drag, powerplant specific power, structure fraction) are marked `DERIVED` or `ASSUMED` in the
file. Model results are for the published payload and range, sized at hover OGE, sea level, ISA.

| Aircraft | Sources | Model gross mass | Published MTOW | Model installed power | Published installed power |
|---|---|---|---|---|---|
| V-22 Osprey (`v22_osprey.toml`) | Wikipedia V-22 specs; NASA 20080047463 (TRAM) | 24,091 kg | 23,859 kg | 7,268 kW | 9,180 kW |
| AW609 (`aw609.toml`) | Wikipedia AW609 specs; NASA 20180008646 | 10,274 kg | 7,620 kg | 2,605 kW | 2,894 kW |
| S-76C++ (`s76.toml`) | Wikipedia S-76 specs | 3,413 kg | 5,306 kg | 613 kW | 1,375 kW |
| Joby S4 (`joby_s4.toml`) | evtol.news; NASA Schatzman AIAA 2025 | 2,721 kg | 2,177 kg | 611 kW | not published |

The model misses by up to 35 percent in mass: it sizes power for hover only, so the engines of a real aircraft (sized
for one-engine-inoperative and hot/high cases) come out larger than the model's. The Joby S4 propeller diameter, rpm, motor
power and battery size are not public, so that file is mostly assumed.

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

Johnson, *Helicopter Theory* (ISBN 978-0-486-68230-3); Leishman, *Principles of Helicopter Aerodynamics*
(978-0-521-85860-1); NASA NDARC, TP-2015-218751.

:::{figure} /_static/screenshots/ui-vtol-tiltrotor.png
:alt: Vertical lift tab on the tiltrotor example
:class: screenshot

The Vertical lift tab on the medium tiltrotor example.
:::
