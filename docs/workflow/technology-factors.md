# Technology factors and weight margin

The `[technology]` table lets you say how advanced the airframe is and how much weight growth you
want to carry, without changing the weight inputs themselves. It is applied inside the sizing, so
the takeoff weight, the constraint diagram's objective surface and the report all see it.

```toml
[technology]
structure_factor  = 0.88   # composite wing, Raymer Table 15.4: 0.85 to 0.90
propulsion_factor = 0.95   # placeholder: lighter engine
systems_factor    = 1.0
growth_margin     = 0.06   # 6 percent of empty weight
```

Every key is optional. The defaults (factors 1, margin 0) change nothing, and a project without the
table gives exactly the same result as before. In the app, use the **Technology and weight margin**
card in the Editor tab.

| Key | Default | Meaning |
|---|---|---|
| `structure_factor` | 1 | Multiplies the wing structural mass (`wing_mass_per_area`) |
| `propulsion_factor` | 1 | Multiplies the engine mass (`T/W` or `P/W` divided by `engine_specific`) |
| `systems_factor` | 1 | Multiplies the fixed fraction (fuselage, systems, tails, other) |
| `growth_margin` | 0 | Fraction of empty weight added for future growth, between 0 and 0.5 |

## What it does

The simple weight model closes `W0 = payload / (1 - f_fuel - (1 + g)(f_wing + f_engine + f_fixed + f_lift))`,
where each fraction already carries its factor and `g` is `growth_margin`. The margin is therefore
part of the empty weight, and the fuel needed to carry it is sized too. With a Raymer or Roskam
statistical weight model the regression gives the whole empty weight and already reflects its own
technology level (use the model's composite option), so the three factors act only on the
reference-loading corrections there, and the solve prints a note. The margin applies to every model.

The report shows the margin as its own row in the weight buildup (HTML and review package); the PDF
and Excel tables fold it into "other empty" so the items still add up to the takeoff weight. When
a `[component_weights]` buildup is present, its structure, propulsion and systems groups are scaled
by the same factors and a "Growth margin" line is added, so the comparison with the sized empty
weight stays like for like.

## Where the numbers come from

* Factors for advanced composites: Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed.,
  Table 15.4: wing 0.85 to 0.90, tails 0.83 to 0.88, fuselage and nacelle 0.90 to 0.95, landing
  gear 0.95 to 1.0. These are approximations (Raymer says so himself).
* Growth margin: Raymer sec. 15.3 adds "an empty weight allowance of 3 to 15 percent" to the
  as-drawn empty weight for future growth and requirements creep, as reported in the
  MIL-STD-1374 / SAWE-8 group weight statement, and a further percentage (perhaps 5 percent) for
  unknown items. Nicolai and Carichner, Vol. 1, Ch. 20, give 6 percent at the Lockheed Martin Skunk Works.
* The propulsion factor has no book source. Treat it as your own assumption.

## Not modelled

Engine SFC improvement is not a technology key. Edit the `sfc` of the mission segments to model a
better engine. Technology readiness levels and per-phase growth schedules are not implemented.

`examples/technology_trainer.toml` is a complete example (the class trainer with a composite wing,
a lighter engine and a 6 percent margin).
