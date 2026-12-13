# Constraints

Thrust-type constraints (cruise, turn, climb, specific excess power, ceiling) use the
[master equation](master-equation.md). Takeoff gives a thrust loading through its own equation;
landing and stall limit the wing loading.

(constraint-takeoff)=
## Takeoff ground roll

The takeoff distance is the ground roll plus a rotation distance:
$S_\text{TO} = S_G + S_R$. ACD implements the integrated ground roll of
{cite:t}`mattingly2002` (Chapter 2, Case 6, Eqs. 2.23 to 2.26). Integrating
$V\,dV/ds$ along the roll, with thrust constant and lift and drag evaluated at the lift-off
attitude, gives

:::{math}
:label: eq-takeoff
S_G = \frac{\beta\,(W/S)}{\rho\, g\,\psi}\;
\ln\!\left\{\frac{1}{1 - \dfrac{\psi\,k^{2}\,\beta}{C_{L\max}\,\bigl(\alpha\,T/W - \beta\mu\bigr)}}\right\},
\qquad \psi = C_D + C_{DR} - \mu\,C_L,
:::

where

* $V_\text{TO} = k\,V_\text{stall}$ with $k$ = `liftoff_speed_factor` (default 1.2),
  $V_\text{stall} = \sqrt{2\beta(W/S)/(\rho C_{L\max,TO})}$,
* $C_L = C_{L\max,TO}/k^2$ is the lift coefficient at lift-off and $C_D$ is evaluated there with
  the takeoff polar $C_{D0} + \Delta C_{D0,TO}$,
* $\mu$ = `mu` is the rolling-friction coefficient (0.04 is a typical dry-concrete value; use
  higher for grass or soft ground),
* $S_R = t_R V_\text{TO}$ with $t_R$ = `rotation_time` (default 3 s).

The required thrust loading follows from solving {eq}`eq-takeoff` for $\alpha T/W$ in closed
form, which the code does for each wing loading. Two details matter:

* **Lapse is evaluated at $0.7\,V_\text{TO}$.** The integrated roll assumes a constant thrust; the
  mean over the roll is represented by the value at 70 % of lift-off speed. The book uses a single
  representative mean value too (its example uses $M = 0.1$).
* **If the rotation distance alone is longer than the field** ($S_G \le 0$), the constraint is
  *impossible* at that wing loading.

When $\psi \to 0$ the equation reduces to the thrust-only roll
$S_G = \beta V_\text{TO}^2/(2g(\alpha T/W))$, which the code uses as a limit.

:::{figure} /_static/figures/theory-takeoff.png
:alt: Required thrust loading for the takeoff constraint at five field lengths
:name: fig-takeoff

Takeoff constraint for five distances, fighter aerodynamics, sea level. Shorter fields need more
thrust at every wing loading, and the requirement rises almost linearly with wing loading.
:::

:::{admonition} Other formulations and what is not implemented
The obstacle-clearance (air-distance) phase of Mattingly's Case 6 is implemented, as is Torenbeek's
span-loading takeoff formulation ({cite:t}`torenbeek2013`, Eqs. 9.9 to 9.20) as a method overlay: see
[Methods and perspectives](methods.md). Balanced field length and the one-engine-inoperative climb rules of FAR/CS 25 are described
[below](constraint-far).
:::

(constraint-landing)=
## Landing ground roll

Landing limits the **wing loading**. With an average deceleration $a = $ `decel_g` (in g) over
the ground roll $S_L$, the touchdown speed is $V_\text{TD} = \sqrt{2 a g S_L}$. The touchdown speed
is a multiple of the stall speed, $V_\text{TD} = k_\text{TD}\,V_\text{stall}$ with
$k_\text{TD}$ = `touchdown_speed_factor` (default 1.15, the usual 1.15 times stall at touchdown). Then

$$\frac{W}{S}\le \frac{\rho\,V_\text{stall}^2\,C_{L\max,L}}{2\,\beta},\qquad V_\text{stall} = \frac{V_\text{TD}}{k_\text{TD}}.$$

The default 0.4 g is a typical value with brakes and spoilers; with thrust reversers or drag
chutes the effective deceleration is higher, so raise `decel_g`. Set `beta` to the landing weight
fraction (fuel burned off).

(constraint-stall)=
## Stall speed

A stall or approach-speed requirement also limits wing loading:

$$\frac{W}{S}\le \frac{\rho\,V_s^2\,C_{L\max}}{2\,\beta}.$$

ACD uses `cl_max_clean` here. For a requirement in the landing configuration, specify the
stall speed with a `landing_roll` constraint instead, or lower `cl_max_clean` for that constraint's
purposes using a separate run.

Military requirements often define the speed as a multiple of $V_s$ (for example 1.2 or 1.3
times). Do the multiplication yourself when writing `speed`.

(constraint-reachability)=
## Physical reachability

Some wing loadings make a condition physically unreachable:

* **Lift limit.** The lift coefficient $nW/(qS)$ exceeds $C_{L\max}$. The Rust engine marks the
  condition `Impossible`; the optimizer adds a smooth constraint
  $C_L/C_{L\max} - 1 \le 0$ ("lift coefficient" rows).
* **Rotation distance.** $S_R \ge S_\text{TO}$: no room left for the ground roll. The optimizer
  uses a "rotation distance" row.
* **Thrust lapse.** $\alpha \le 0$: the engine produces no thrust in that condition (for example a
  turbojet at a very high Mach number and altitude). The optimizer uses a "thrust lapse" row.

## Constraint summary

| Type | Output | Equation |
|---|---|---|
| `cruise`, `turn`, `climb`, `specific_excess_power` | Minimum $T_\text{SL}/W$ or $P_\text{SL}/W$ | {eq}`eq-master` |
| `takeoff_roll` | Minimum $T_\text{SL}/W$ or $P_\text{SL}/W$ | {eq}`eq-takeoff` |
| `stall`, `landing_roll` | Maximum $W/S$ | $W/S \le \rho V_s^2 C_{L\max}/(2\beta)$ |

(constraint-far)=
## FAR and CS climb and balanced field

**Climb gradient** (`climb_gradient`). The FAR/CS 25 climb rules (second segment, en-route, approach climb, landing
climb) require a gradient $\gamma$ at a speed that is a multiple of the stall speed of a flap configuration (1.2 for the
second segment, 1.3 for the landing climb; {cite:t}`roskam1` Part I Sec. 3.4.6). The constraint evaluates the master
equation at that speed with the configuration's CLmax and drag, with $\gamma$ as the climb term. One engine inoperative
is set with `engines_total`, which scales the thrust by $(n-1)/n$. For the FAR 23.67 twin the rate of climb is
$c\,V_{so}^2$ (feet per minute, knots) with $c = 0.027$, so the gradient follows from the wing loading.

**Balanced field length** (`balanced_field`). The accelerate-stop distance equals the continued-takeoff distance after an
engine failure at the decision speed. ACD uses Torenbeek's quasi-analytical expression ({cite:t}`torenbeek2013`,
Eqs. 9.9 to 9.11): the takeoff run plus the air distance to 21 m at the one-engine-out gradient, solved for the thrust
loading at $V_2 = 1.2\,V_s$. The run factor $k_T$ (about 0.85) is statistical. Needs two or more engines.

**Requirement presets.** `acd new --class <c> --requirements far23 [--turbine]` and
`--requirements far25 --engines <2-4>`, and the menus in the Editor's Constraints card, add these cases;
`--requirements mil3013` applies the MIL-STD-3013 definitions (50 ft obstacle, 1.10 Vs liftoff and so on) from the
[requirements library](../requirements-library.md).
