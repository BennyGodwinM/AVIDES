# Parameter glossary

One entry per input, written so that the desktop app can link a slider or a field straight to its
explanation. Every entry has a **stable anchor** (the `help-...` names below), meaning
`parameters.html#help-cd0` will keep working across releases. Each entry says what the input
means, what range is sensible, what it does to the design, and where to read more. Ranges are
rough starting points; see [Choosing the model inputs](../workflow/choosing-inputs.md).

:::{tip}
To find how much an input matters for *your* design, run `acd-mdo` and read its elasticity in
`mdo_sensitivities.csv`; the path name in each entry below (for example `aero.cd0`) is the name used there.
:::

## Aerodynamics

(help-cd0)=
### CD0: zero-lift drag coefficient

`aero.cd0` · slider range 0.008 to 0.05 · typical 0.015 to 0.035

The drag coefficient at zero lift, referenced to wing area. Larger means more parasite drag,
so more thrust in every cruise, climb and turn constraint and a higher fuel burn. Its effect is
largest where the aircraft is parasite-drag limited (high speed, low wing loading).
Theory: [the master equation](../theory/master-equation.md). Recipe: [the cost of drag](../examples/short/cost-of-drag.md).

(help-k1)=
### K1: induced-drag factor

`aero.k1` · slider range 0.03 to 0.25 · typical 0.04 to 0.12 (0.02 for very high aspect ratios)

The coefficient on $C_L^2$, equal to $1/(\pi A e)$. Smaller means a more efficient wing
(high aspect ratio, good span efficiency). It matters most in turns, at high wing loading and at low speed,
and it sets the best $L/D$ for loiter and range. See the [UAV example](../examples/full/male-uav.md)
for how strongly it can drive an endurance design.

(help-k2)=
### K2: linear lift term

`aero.k2` · default 0

Moves the minimum-drag lift coefficient away from zero for cambered wings. Leave at zero unless you
have a polar that needs it.

(help-clmax-clean)=
### CLmax, clean

`aero.cl_max_clean` · slider range 0.8 to 2.2 · typical 1.2 to 1.8

Sets the stall-speed limit on wing loading and the **lift limit** of every flight-condition constraint
(a condition needing more lift is unreachable). The maximum safe lift coefficient, with margin, is
what a stall requirement should use. Recipe: [active constraints](../examples/short/active-constraints.md).

(help-clmax-takeoff)=
### CLmax, takeoff

`aero.cl_max_takeoff` · slider range 1.0 to 3.0 · typical 1.6 to 2.6

Maximum lift coefficient with takeoff flaps. A larger value lowers the lift-off speed
$V_\text{TO} = k\,V_\text{stall}$ and so shortens the takeoff run: one of the strongest levers on the thrust
a field-limited aircraft needs. See [Takeoff](../theory/constraints.md#constraint-takeoff) and the recipe
[high-lift devices](../examples/short/high-lift.md).

(help-clmax-landing)=
### CLmax, landing

`aero.cl_max_landing` · slider range 1.0 to 3.5 · typical 1.9 to 3.0

Sets the landing wing-loading ceiling: a higher value lets the wing be smaller for the same landing distance.
See [Landing](../theory/constraints.md#constraint-landing).

(help-delta-cd0-takeoff)=
### Delta CD0, takeoff

`aero.delta_cd0_takeoff` · default 0 · typical 0.01 to 0.02

Extra zero-lift drag with takeoff flaps and gear down. Applies to the takeoff constraint only.

## Propulsion

(help-propulsion-kind)=
### Engine kind

`propulsion.kind` · one of `high_bypass`, `low_bypass_dry`, `low_bypass_max`, `turbojet`, `propeller`

Selects the lapse model and, for `propeller`, switches the vertical axis from thrust loading to
power loading. See [Propulsion lapse](../theory/propulsion.md).

(help-throttle-ratio)=
### Throttle ratio

`propulsion.throttle_ratio` · default 1.07 (high-bypass), 1.0 (others)

The total temperature ratio $\theta_0$ up to which the engine holds its rated thrust. A lower value means the
lapse falls earlier, so a larger engine is needed. It is among the most influential propulsion inputs:
see [engine lapse](../examples/short/engine-lapse.md).

(help-eta)=
### Propeller efficiency

`propulsion.eta` · default 0.8 · typical 0.75 to 0.88

Converts shaft power to thrust: $T = \eta P/V$. A lower value raises the power loading required by every
constraint in proportion.

(help-prop-lapse)=
### Propeller power lapse

`propulsion.lapse` · `piston` or `pressure_ratio`

Selects how shaft power falls with altitude: density-based for a naturally aspirated piston engine,
total-pressure-based as a simple turboprop estimate.

## Weights

(help-payload)=
### Payload

`masses.payload`

Crew, payload and anything carried the whole mission. Takeoff weight is exactly proportional to it in this model
(elasticity 1.0). Recipe: [payload growth](../examples/short/payload-growth.md).

(help-fixed-fraction)=
### Fixed fraction

`masses.fixed_fraction` · slider range 0.05 to 0.45 · typical 0.20 to 0.35

All empty weight other than wing and engines, as a fraction of takeoff weight: fuselage, tail, gear, systems,
equipment. Calibrate it to a reference aircraft ([Calibration](../workflow/calibration.md)).

(help-wing-mass)=
### Wing mass per area

`masses.wing_mass_per_area` · slider range 5 to 80 kg/m² · typical 15 to 60

Wing structure mass per unit wing area. Penalizes a big wing: it is why the weight surface has a minimum in wing loading.

(help-engine-specific)=
### Engine specific weight

`masses.engine_specific` · slider range 2 to 15 · typical 5 to 10 (jets); about 400 to 500 W/N (turboprops); about 110 W/N (small piston)

Installed engine thrust-to-weight (W/N for propellers). It penalizes thrust: why the weight surface rises with
thrust loading.

(help-reserve-factor)=
### Fuel reserve factor

`masses.fuel_reserve_factor` · default 1.06

Multiplies the burned fuel to include reserves and trapped fuel.

## Mission

(help-mission-fraction)=
### Fixed segment fraction

`mission.N.fraction`

$W_\text{end}/W_\text{start}$ for taxi, takeoff, climb, descent, landing. Often among the largest
elasticities, because the fuel burned compounds: see the [sensitivity plots](../workflow/optimizing.md).

(help-mission-range)=
### Cruise range, altitude, speed and fuel consumption

`mission.N.range`, `.altitude`, `.mach`, `.speed`, `.sfc`

The Breguet cruise segment. Range and `sfc` enter as a product; the speed and altitude set the dynamic
pressure and so the cruise lift coefficient. See [Mission and fuel](../theory/mission.md).

(help-mission-loiter)=
### Loiter endurance and fuel consumption

`mission.N.endurance`, `.sfc`

Breguet loiter at the best-endurance $L/D$.

(help-mission-climb)=
### Climb and accelerate

`mission.N.mach`

Weight fraction from Raymer Eqs. 6.9 and 6.10 for a climb and acceleration from Mach 0.1 to `mach`.
It does not depend on wing loading.

(help-mission-combat)=
### Combat and hover

`mission.N.duration`, `.thrust_ratio`, `.sfc`

Constant-thrust burn, $W_\text{end}/W_\text{start}=\exp(-c\,(T/W)\,t)$. Use $T/W=1$ for a hover.

## Constraints

(help-beta)=
### Weight fraction, beta

`constraints.N.beta` · default 1.0

The weight at the flight condition as a fraction of takeoff weight. An optimistic value understates the
thrust required. See [Choosing beta](../workflow/from-requirements.md).

(help-cdr)=
### Extra drag, CDR

`constraints.N.cdr` · default 0

Drag coefficient added for stores, gear, trim, or wave drag at that condition.

(help-takeoff-distance)=
### Takeoff distance

`constraints.N.distance` (type `takeoff_roll`)

Required ground roll plus rotation distance. See [Takeoff](../theory/constraints.md#constraint-takeoff).

(help-mu)=
### Rolling friction, mu

`constraints.N.mu` · default 0.04

Rolling-friction coefficient: about 0.02 to 0.04 on dry concrete, more on grass or gravel.

(help-liftoff-factor)=
### Lift-off speed factor

`constraints.N.liftoff_speed_factor` · default 1.2

$V_\text{TO}/V_\text{stall}$. The takeoff distance is roughly proportional to $V_\text{TO}^2$, so 1 % on this factor
costs about 2 % of ground roll.

(help-rotation-time)=
### Rotation time

`constraints.N.rotation_time` · default 3 s

Time between lift-off speed and takeoff, during which the aircraft rolls at $V_\text{TO}$.

(help-decel)=
### Landing deceleration

`constraints.N.decel_g` · default 0.4 g

Average braking deceleration over the landing roll.

(help-touchdown-factor)=
### Touchdown speed factor

`constraints.N.touchdown_speed_factor` · default 1.15

$V_\text{TD}/V_\text{stall}$.

(help-load-factor)=
### Load factor, n

`constraints.N.n` (types `turn`, `specific_excess_power`)

Raises the lift coefficient (and so the induced drag) in proportion to $n$. A level turn of bank $\phi$ has $n = 1/\cos\phi$.

(help-ps)=
### Specific excess power, Ps

`constraints.N.ps`

Required energy rate, in a speed unit: m/s or ft/s. 500 ft/s is a fighter requirement; 100 ft/min is the service-ceiling convention.

(help-rate-of-climb)=
### Rate of climb

`constraints.N.rate`

Required climb rate (`"3000 ft/min"`).

## Sweep

(help-sweep)=
### Wing-loading sweep

`sweep.ws_min`, `sweep.ws_max`, `sweep.n_ws`, `sweep.n_loading`, `sweep.loading_max`

The range and resolution of the diagram and surface. They change what you *see*, not the design point, as
long as the minimum lies inside the range.

## Objective

(help-objective)=
### Objective

`objective`

What is minimized. See [Sizing](../theory/sizing.md#objectives) and [change the objective](../examples/short/change-the-objective.md).

(help-units)=
### Display units

`units`

SI or imperial. Changes only what is shown. See [Units](units.md).
