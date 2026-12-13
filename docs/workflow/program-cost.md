# Program cost

ACD can estimate the cost of a design and use it as an optimization objective or as an axis of a
trade study. The model is Raymer's modified DAPCA IV ({cite:t}`raymer2018`, Ch. 18, Eqs. 18.1 to 18.9): hours for engineering, tooling,
manufacturing and quality control are fitted to empty weight, maximum speed and production quantity, multiplied by fully
burdened wrap rates, and added to development support, flight test, materials, engines and avionics. The result is the research,
development, test and evaluation (RDT&E) plus flyaway cost of the whole run, and per aircraft, in 2012 US dollars unless you
set an escalation factor.

:::{admonition} Use it to rank designs, not to quote a price
:class: warning
The fits were made on 1970s to 2000s aircraft. Treat the result as a comparison between designs
of the same kind.
:::

## Entering the inputs

In the app, open the **Editor** tab and the **Program cost** section (the last card). It edits the
`[mdo.cost]` table of the project file; every key has a default and the section header shows the
quantity and the flight-test aircraft count.

| Key | Default | Meaning |
|---|---|---|
| `quantity` | 200 | Production quantity Q |
| `flight_test_aircraft` | 4 | Flight-test aircraft (Raymer: 2 to 6) |
| `engines` | 1 | Engines per aircraft |
| `max_speed_kt` | fastest enabled constraint | Maximum speed |
| `cargo` | false | Cargo airplane: quality-control factor 0.076 instead of 0.133 |
| `material_factor` | 1 | Hour multiplier for non-aluminium airframes (composite or titanium 1.1 to 1.8, steel 1.5 to 2) |
| `modern_factor` | 1 | About 1.2 for modern stealth or composite designs |
| `wrap_rates` | 115, 118, 108, 98 | USD per hour for engineering, tooling, quality and manufacturing |
| `engine_unit_cost` | Raymer's equations | USD per engine; if absent, the turbojet equation for jets (using `turbine_inlet_k`, default 1600 K) or 150 USD/kW for propellers (an assumption) |
| `avionics_cost` | 0 | USD per aircraft (Raymer: 4000 to 8000 USD per lb) |
| `escalation` | 1 | Factor from 2012 dollars to the year wanted |

```toml
[mdo.cost]
quantity = 300
flight_test_aircraft = 4
material_factor = 1.0
```

`examples/mdo_cost_fighter.toml` is a complete example. Nothing in the project changes unless you use the cost as an objective.

## Using the cost

* **Trade study tab and `acd pareto`.** `cost` (cost per aircraft) is an objective next to takeoff weight, empty weight,
  fuel weight, wing area and installed thrust:
  `acd pareto project.toml --objectives w0,cost`. The Trade study tab lists "cost per aircraft" among its objectives.
* **OpenMDAO engine.** Set `objective = "cost"` or a weighted table in the `[mdo]` table, for example
  `objective = { takeoff_weight = 1.0, cost = 1.0 }`, and `pareto = { objectives = ["takeoff_weight", "cost"], points = 7 }`.
  Or use `acd-mdo run project.toml --set objective=cost`. The OpenMDAO tab's objective drop-down lists the five weight, area and
  thrust objectives only; set the cost objective in the file or with `--set`.

The in-app Guide has a topic, "Program cost model (DAPCA IV)", with the equations and pitfalls.
