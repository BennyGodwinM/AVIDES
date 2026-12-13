# The `[mdo]` table

The optional `[mdo]` table configures `acd-mdo`. Every key is optional; `acd run` ignores the whole
table. Any key can be overridden for one run with `--set KEY=VALUE`.

| Key | Default | Meaning |
|---|---|---|
<<<<<<< HEAD
| `engine` | `"python"` | `python` (OpenMDAO), or `native` / `auto`: the built-in Rust optimizer when it supports the run (W/S and loading only, SLSQP; weight, area, thrust and cost objectives, multistart), else OpenMDAO. The result carries `native_fallback` when it fell back |
| `optimizer` | `"SLSQP"` | `SLSQP`, `COBYLA`, `trust-constr`, or a pyOptSparse optimizer (`IPOPT`, `SNOPT`, `PSQP`, `NSGA2`, `ALPSO`); the latter need a self-installed pyOptSparse (not available on Windows, not shipped) and give a clear error otherwise |
=======
| `engine` | `"python"` | `python` (OpenMDAO), or `native` / `auto`: the built-in Rust optimizer when it supports the run (W/S and loading only, SLSQP; weight, area, thrust and cost objectives, multistart, `design_variables` on plain numeric project fields with numeric SI bounds), else OpenMDAO. The result carries `native_fallback` when it fell back |
| `optimizer` | `"SLSQP"` | `SLSQP`, `COBYLA`, `trust-constr`, or a pyOptSparse optimizer (`IPOPT`, `SNOPT`, `PSQP`, `NSGA2`, `ALPSO`) when pyOptSparse is installed |
>>>>>>> origin/main
| `objective` | the project's | `takeoff_weight`, `empty_weight`, `fuel_weight`, `wing_area`, `installed`, `cost`, or a table of weights such as `{ takeoff_weight = 1.0, fuel_weight = 0.5 }` |
| `tol` | `1e-10` | Optimizer tolerance |
| `maxiter` | 300 | Iteration limit |
| `multistart` | 0 | Number of extra Latin-hypercube starts |
| `seed` | 0 | Random seed for the starts |
| `workers` | 0 (auto) | Processes for multistart, Pareto and parametric runs |
| `check_totals` | `true` | Compare total derivatives with finite differences |
| `sensitivities` | `true` | Compute post-optimal sensitivities |
| `ws_bounds` | the `[sweep]` range | Bounds on wing loading, `["40 psf", "120 psf"]` |
| `loading_bounds` | from the envelope | Bounds on T/W (or P/W) |
| `design_variables` | none | Extra design variables: `{ param = "aero.cl_max_takeoff", lower = 1.6, upper = 2.4 }` |
| `pareto` | none | `{ objectives = ["takeoff_weight", "installed"], points = 11 }` |
| `cost` | none | `[mdo.cost]`: inputs of the `cost` objective (quantity, flight-test aircraft, wrap rates, engine and avionics cost, factors); all optional. See [Program cost](../workflow/program-cost.md). The Editor edits it in the "Program cost" section |
| `parametric` | none | List of studies: `{ param = "...", values = [...] }` or `{ param = "...", lower = .., upper = .., points = N }` |

**Parameter paths**: `aero.<field>`, `propulsion.<field>`, `masses.<field>`,
`constraints.<index>.<field>`, `mission.<index>.<field>`, with indices from 0 in file order.
`mdo.json` lists every available path under `sensitivities`.

Example from the airlifter project:

```toml
[mdo]
optimizer = "SLSQP"
objective = "takeoff_weight"
multistart = 8
pareto = { objectives = ["takeoff_weight", "installed"], points = 9 }
parametric = [
  { param = "constraints.0.distance", values = ["3000 ft", "3500 ft", "4000 ft", "4500 ft", "5500 ft", "6500 ft"] },
]
```
