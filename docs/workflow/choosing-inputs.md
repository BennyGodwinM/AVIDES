# Choosing the model inputs

Every input in the project file has a physical meaning, and the guide's rule is simple: **start
from a number you can defend, then use the sensitivities to see which ones matter**. The ranges
below are rough starting points drawn from textbook tables and typical designs; they are not
substitutes for the tables in your references. Verify before relying on them, especially for
unconventional aircraft.

## Aerodynamics: `[aero]`

The model is a parabolic polar,

$$C_D = C_{D0} + K_1 C_L^2 + K_2 C_L$$

| Field | Meaning | How to choose |
|---|---|---|
| `cd0` | Zero-lift drag coefficient (clean, based on wing reference area) | Component buildup or statistical: wetted-area ratio times skin friction (see {cite:t}`raymer2018`, Sections 12.5 and 12.6, and {cite:t}`nicolai2010`, Chapter 13). Fighters and transports are commonly 0.015 to 0.03; light GA aircraft 0.025 to 0.035. |
| `k1` | Induced-drag factor, $1/(\pi A e)$ for an uncambered wing | From aspect ratio $A$ and span efficiency $e$ (0.75 to 0.95). $A = 8$, $e = 0.85$ gives 0.047. High-aspect-ratio gliders and UAVs: 0.02 or lower. |
| `k2` | Linear term for cambered wings | Leave at 0 unless you have a polar with minimum drag away from $C_L = 0$. |
| `cl_max_clean` | Maximum lift coefficient, clean | Sets the stall speed and the lift limit for cruise, turn, climb. 1.2 to 1.8 depending on airfoil and sweep. |
| `cl_max_takeoff`, `cl_max_landing` | With flaps and slats | Plain flaps give about 1.6 to 2.0; slotted or Fowler flaps and slats up to 2.4 to 3.0; blown flaps higher. Takeoff is below landing. |
| `delta_cd0_takeoff` | Extra $C_{D0}$ with takeoff flaps and gear down | 0.01 to 0.02 is typical. Applied only to the takeoff constraint. |

:::{tip}
Because $K_1$ and $C_{D0}$ are inputs, aspect ratio and wetted area are not. If you are
exploring wing aspect ratio, change `k1` by hand, or use a parametric study on `aero.k1`
(see [the UAV example](../examples/full/male-uav.md)). The optimizer can also treat wing geometry as design variables through an `[mdo.geometry]` table; see
[Optimization](../theory/optimization.md).
:::

## Propulsion: `[propulsion]`

`kind` selects the lapse model ([theory](../theory/propulsion.md)):

| `kind` | Use for | Extra fields |
|---|---|---|
| `high_bypass` | Modern high-bypass turbofans (transports, tankers, airlifters) | `throttle_ratio` (default 1.07) |
| `low_bypass_dry` | Military low-bypass turbofan at military (dry) power | `throttle_ratio` (default 1.0) |
| `low_bypass_max` | Same engine with afterburner, maximum power | `throttle_ratio` (default 1.0) |
| `turbojet` | Turbojets | `throttle_ratio`, `military` (true for dry, false for maximum) |
| `propeller` | Piston and turboprop aircraft; the sizing axis becomes P/W | `eta` (propeller efficiency, default 0.8), `lapse` (`piston` or `pressure_ratio`) |

The throttle ratio is the maximum temperature ratio the engine can hold before it must throttle
back (a hot-day limit). The default values are the ones used in {cite:t}`mattingly2002` examples.

For a propeller aircraft, `eta` is applied at every constraint. A fixed-pitch propeller is
efficient only near its design speed, so `eta` is really a function of speed; if you have a
propeller map, use the value at the speed of your sizing-critical constraint and run a
parametric study on `propulsion.eta` to bracket the uncertainty.

## Weights: `[masses]`

The weight model is deliberately simple and transparent:

$$W_0 = \frac{W_\text{payload}}{1 - f_\text{fuel}(W/S) - f_\text{fixed} - c_w\,g/(W/S) - (T/W)/(T/W)_\text{eng}}$$

| Field | Meaning | Range to start from |
|---|---|---|
| `payload` | Crew, payload and anything carried the whole mission | From the requirements; give units (`"1800 kg"`, `"4000 lb"`) |
| `fixed_fraction` | Everything that scales with takeoff weight: fuselage, tail, landing gear, systems, equipment, trapped fuel | 0.20 to 0.35; calibrate to a similar aircraft ([Calibration](calibration.md)) |
| `wing_mass_per_area` | Structural wing mass per unit wing area, kg/m² | 15 (light composite) to 60 (heavy transport wing) |
| `engine_specific` | Installed engine thrust-to-weight (or W/N for propellers) | Turbofan 5 to 9; afterburning military 7 to 10; turboprop 4 to 5 kW/kg installed is about 400 to 500 W/N |
| `fuel_reserve_factor` | Multiplies the burned fuel to include reserves and trapped fuel | 1.05 to 1.10 |

The wing term $c_w g/(W/S)$ is the heart of the coupling: a smaller wing (higher W/S) weighs less,
but needs a higher T/W for takeoff and carries more induced drag in cruise. The engine term grows
with T/W. Those opposing trends are what produce a minimum.

## Mission: `[[mission]]`

An ordered list of segments. Each segment multiplies the weight by a fraction.

| `type` | Fields | Model |
|---|---|---|
| `fixed` | `fraction` | Start, taxi, takeoff, climb, descent, landing: a fixed $W_\text{end}/W_\text{start}$ (often 0.97 to 0.99 each) |
| `cruise` | `range`, `altitude`, `mach` or `speed`, `sfc` | Breguet range with $L/D$ evaluated at the actual wing loading ([theory](../theory/mission.md)) |
| `loiter` | `endurance`, `sfc` | Breguet endurance at maximum $L/D$ |
| `climb` | `mach` | Climb and accelerate from Mach 0.1 to `mach`: Raymer Eqs. 6.9 and 6.10 ($1.0065-0.0325M$ subsonic, $0.991-0.007M-0.01M^2$ supersonic) |
| `combat` | `duration`, `thrust_ratio`, `sfc` | Constant thrust-to-weight burn: $W_\text{end}/W_\text{start}=\exp(-c\,(T/W)\,t)$ |
| `hover` | `duration`, `thrust_ratio` (1), `sfc` | Same burn law with thrust equal to weight, for VTOL |

In the Editor, the Mission card has a palette of one-click segment presets (Takeoff, Climb, Cruise,
Loiter, Combat, Hover, Descent, Landing), rows reorder by dragging the `::` handle, and a profile
sketch under the list shows the altitude of each segment. Dropped stores and refuelling are not
modelled: the payload is carried for the whole mission.

`sfc` is the thrust-specific fuel consumption in 1/h (pounds of fuel per pound of thrust per hour).
For a propeller aircraft enter the equivalent TSFC at the segment's speed: $c_p V/\eta$, where
$c_p$ is the power-specific fuel consumption. The UAV example works through the conversion.

## Sweep: `[sweep]`

The range of wing loading the diagram covers (`ws_min`, `ws_max`), the number of grid points
(`n_ws`, default 400; `n_loading`, default 120 for the surface), and an optional `loading_max`
for the top of the surface. Wing-loading ceilings from stall and landing cut the sweep short
automatically. Pick a range wide enough to show the minimum clearly; the solver then refines the
minimum with a golden-section search and does not depend on the grid.
