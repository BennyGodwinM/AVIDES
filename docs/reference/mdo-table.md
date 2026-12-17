# The `[mdo]` table

The optional `[mdo]` table configures `acd-mdo`. Every key is optional; `acd run` ignores the whole
table. Any key can be overridden for one run with `--set KEY=VALUE`.

| Key | Default | Meaning |
|---|---|---|
| `engine` | `"python"` | `python` (OpenMDAO), or `native` / `auto`: the built-in Rust optimizer when it supports the run (W/S and loading only, SLSQP; weight, area, thrust and cost objectives (with `[mdo.cost]` inputs), `ws_bounds`, `loading_bounds`, multistart, `pareto`, `parametric`, `design_variables` and `parametric` studies on any numeric project parameter (including the resolved `layout.*` factors and landing-roll options, with unit strings for values), `[mdo.geometry]` wing-geometry variables (any method, with a drag buildup, CFD polar or CFD response surface), bounds as numbers (SI) or strings with units such as `"4000 ft"`), else OpenMDAO. The native engine also reports the constraint table with Lagrange multipliers, KKT residuals, post-optimal sensitivities (envelope theorem, numeric project parameters) and a derivative cross-check; sensitivities cover the same parameters as OpenMDAO's: numeric project fields, resolved layout factors, takeoff and landing-roll defaults, statistical weight coefficients and the `[mdo.geometry]` values (the constraints a layout adds, such as STOL ground rolls and hover floors, have no sensitivities natively; the cost model's top speed is differentiated natively but held fixed in OpenMDAO). The result carries `native_fallback` when it fell back |
| `optimizer` | `"SLSQP"` | `SLSQP`, `COBYLA`, `trust-constr`, or a pyOptSparse optimizer (`IPOPT`, `SNOPT`, `PSQP`, `NSGA2`, `ALPSO`); the latter need a self-installed pyOptSparse (not available on Windows, not shipped) and give a clear error otherwise |
| `objective` | the project's | `takeoff_weight`, `empty_weight`, `fuel_weight`, `wing_area`, `installed`, `cost`, or a table of weights such as `{ takeoff_weight = 1.0, fuel_weight = 0.5 }` |
| `tol` | `1e-10` | Optimizer tolerance |
| `maxiter` | 300 | Iteration limit |
| `multistart` | 0 | Number of extra Latin-hypercube starts |
| `seed` | 0 | Random seed for the starts |
| `doe` | none | Design of experiments: `{ method = "lhs", samples = 60, parameters = [{ param = "aero.cd0", lower = 0.02, upper = 0.03 }] }` (`lhs`, `sobol`, `random` or `grid`, 2 to 5000 samples). Evaluates the model, without optimizing, at sampled wing loading, loading and `design_variables`; reports objective, feasibility and ranked standardized main effects in `doe`. `parameters` adds project parameters to the sampled space (their effect is ranked; the optimum is unchanged). With an output folder, every sample is written to `mdo_doe.csv`. With a `parametric` study also set, each parametric value gets its own DOE summary (`doe.feasible`, `doe.best`). The native optimizer samples the same space (`grid` matches OpenMDAO point for point; the other methods use their own generators, so rows differ but bounds and effects agree). Where the sizing does not close, native records no objective for that sample (OpenMDAO reports a non-physical weight); both mark it infeasible. Both engines sample the baseline's box at every parametric value, so feasible counts are comparable. Native falls back to OpenMDAO only for more than 24 sobol variables |
| `workers` | 0 (auto) | Processes for multistart, Pareto and parametric runs |
| `check_totals` | `true` | Compare total derivatives with finite differences |
| `sensitivities` | `true` | Compute post-optimal sensitivities |
| `ws_bounds` | the `[sweep]` range | Bounds on wing loading, `["40 psf", "120 psf"]` |
| `loading_bounds` | from the envelope | Bounds on T/W (or P/W), in SI. Both engines honour them; the native default is 0.01 to 20 times the starting loading |
| `design_variables` | none | Extra design variables: `{ param = "aero.cl_max_takeoff", lower = 1.6, upper = 2.4 }` |
| `geometry` | none | Reference wing planform (`[mdo.geometry]`: `aspect_ratio`, `sweep`, `thickness`, `ref_*`, `ar_exponent`, ...) that makes `geometry.aspect_ratio`, `geometry.sweep` and `geometry.thickness` design variables. With `[structures] use_in_sizing = true` the structures box takes its aspect ratio, quarter-chord sweep and thickness-to-chord (and the `[loads]` gust mean-chord aspect ratio) from these values at every evaluation, so the optimizer trades them against box weight; `taper_ratio` stays the `[structures]` value, sweep only changes the box when `torsion = true`, and the statistical wing-mass scaling is replaced along with the statistical wing. Both engines do this (OpenMDAO with complex step, native with finite differences); with a `[aero_buildup]` the wing components take the geometry's thickness and sweep (`wing_components` names them; default: lifting components named "wing") and a `[aero_cfd.surrogate]` supplies CD0 and K1 directly, in both engines |
| `check_constraints` | off | `[mdo.check_constraints]` (`enabled`, `sections`, `checks`): use design checks as optimizer constraints: the carrier and solar cruise-CL W/S ceilings (`W/S / ws_max - 1 <= 0`) and the stability static margin and tail volume bands (sized design, `[balance]` CG range). Off by default; both engines. See [Design checks](../workflow/design-checks.md) |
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
