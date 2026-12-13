# Full project examples

```{toctree}
:maxdepth: 1

fighter
trainer
airlifter
male-uav
oml
```

Each of these pages takes a requirements sheet to a sized aircraft and then interrogates the result.
They follow the same structure:

1. the requirements and the concept,
2. the project file, annotated,
3. the constraint diagram and design point,
4. the weight buildup and the mission,
5. the optimizer analysis: multipliers, sensitivities,
6. trade studies and what they teach,
7. what to try next.

| Example | Class | Propulsion | What it teaches |
|---|---|---|---|
| [Lightweight fighter](fighter.md) | Military, supersonic | Afterburning low-bypass turbofan | Takeoff-driven design, energy-maneuverability constraints, lapse |
| [Turboprop trainer](trainer.md) | Military, subsonic | Propeller (power loading) | Stall-driven design, multiple active constraints, parametric studies |
| [Tactical airlifter](airlifter.md) | Transport | High-bypass turbofan | Field performance, high CLmax, reachability limits, Pareto |
| [MALE UAV](male-uav.md) | Long-endurance UAV | Piston propeller | Endurance-driven mission, where the weight closure fails |
| [Layout and OML](oml.md) | Fighter and airlifter | Turbofans | From the sizing result to dimensions, balance and gear checks |

:::{note}
The numbers describe *the example's assumptions*, not any real aircraft. The aerodynamic and weight
inputs are plausible, textbook-flavoured values chosen to make the examples instructive.
:::
