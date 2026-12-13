# Theory

```{toctree}
:maxdepth: 1

atmosphere
master-equation
constraints
far-constraints
propulsion
mission
sizing
weights
layouts
vertical-lift
oml
optimization
uncertainty
methods
verification
```

This part of the guide derives or cites every equation the program uses, so that nothing it
reports is a black box. Each page states which equations are implemented, where they come from,
and how they were checked. Where a method exists in several textbooks with different
assumptions, the page says which one ACD implements today and which are
{bdg-warning}`planned`.

| Page | Topic |
|---|---|
| [Atmosphere](atmosphere.md) | The standard atmosphere and the ratios θ, δ, σ |
| [The master equation](master-equation.md) | One equation for cruise, turn, climb, specific excess power, ceiling |
| [Constraints](constraints.md) | Takeoff ground roll, landing roll, stall, and the physical limits |
| [FAR and CS climb and balanced field](far-constraints.md) | Climb gradient (FAR 23.67, 25.119, 25.121) and balanced field length (Torenbeek) |
| [Propulsion lapse](propulsion.md) | Thrust and power lapse models |
| [Mission and fuel](mission.md) | Breguet range and endurance, coupled to wing loading |
| [Sizing](sizing.md) | The weight closure and the design-point search |
| [Weight models](weights.md) | Simple, Raymer and Roskam empty weight |
| [Layouts and lift systems](layouts.md) | Canard, tandem, flying wing, BWB, twin boom, STOL and VTOL |
| [Layout and outer mold line](oml.md) | From the sizing result to wing, tails, fuselage, engines, gear, balance and area rule |
| [Optimization](optimization.md) | OpenMDAO, exact derivatives, KKT, multipliers, sensitivities, Pareto |
| [Uncertainty and robust design](uncertainty.md) | Input distributions, Monte Carlo and Latin hypercube sampling, probability of feasibility, sensitivities, chance-constrained design |
| [Methods and perspectives](methods.md) | Mattingly, Torenbeek and Loftin / Scholz overlays; what the other books add |
| [Verification](verification.md) | How each model is tested and against what |

## Notation

| Symbol | Meaning | Unit |
|---|---|---|
| $W_0$ or $W_\text{TO}$ | Takeoff weight (the app reports mass; $W = m g$) | N (kg) |
| $S$ | Wing reference area | m² |
| $W/S$ | Takeoff wing loading | N/m² |
| $T_\text{SL}/W_\text{TO}$ | Sea-level static thrust loading | – |
| $P_\text{SL}/W_\text{TO}$ | Sea-level static power loading (propeller aircraft) | W/N |
| $\alpha$ | Installed thrust (or power) lapse, $T/T_\text{SL}$ | – |
| $\beta$ | Weight fraction, $W/W_\text{TO}$ at the condition | – |
| $q$ | Dynamic pressure, $\tfrac12\rho V^2$ | Pa |
| $n$ | Load factor | – |
| $C_{D0},\ K_1,\ K_2$ | Drag polar coefficients | – |
| $C_{L\max}$ | Maximum lift coefficient | – |
| $P_s$ | Specific excess power | m/s |
| $\theta,\ \delta,\ \sigma$ | Temperature, pressure and density ratios to sea-level standard | – |
| $\eta$ | Propeller efficiency | – |
| $c$ | Thrust-specific fuel consumption | 1/s |

Weights are handled as forces in the equations and as masses in the app's input and output (kg
or lb), exactly as in the textbooks. A mass in kg multiplied by $g_0 = 9.80665$ m/s² is a force in N.
