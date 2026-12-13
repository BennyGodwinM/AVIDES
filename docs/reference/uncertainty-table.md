# The `[uncertainty]` table

The optional `[uncertainty]` table declares which project parameters are uncertain and how. `acd run`, `acd mdo` sizing and the
constraint diagram ignore it; `acd uncertainty`, the Uncertainty tab and the robust option of the optimizer read it.

```toml
[uncertainty]
samples = 2000
seed = 42
sampling = "lhs"
reliability = 0.95
design_point = { ws = "70 psf", loading = 0.9 }
robust_objective = { kind = "mean_k_sigma", k = 1.0 }

[[uncertainty.inputs]]
name = "aero.cd0"
dist = "normal"
sd = 0.07

[[uncertainty.correlations]]
a = "aero.cd0"
b = "aero.k1"
rho = 0.5
```

## Table keys

| Key | Default | Meaning |
|---|---|---|
| `samples` | 2000 | Number of samples (10 to 1,000,000) |
| `seed` | 42 | Random seed; one seed gives one answer on any number of threads |
| `sampling` | `"lhs"` | `"lhs"` (Latin hypercube) or `"monte_carlo"` |
| `reliability` | 0.95 | Share of samples a robust design must satisfy, in (0, 1) |
| `design_point` | nominal optimum | Fixed design to test: `{ ws = "70 psf", loading = 0.9 }` (`loading` is T/W, or P/W in W/N for propellers) |
| `robust_objective` | `{ kind = "mean" }` | What the robust design minimises over the mass distribution: `{ kind = "mean" }`, `{ kind = "mean_k_sigma", k = 1.0 }` or `{ kind = "percentile", p = 0.95 }` |

## `[[uncertainty.inputs]]`

| Key | Used by | Meaning |
|---|---|---|
| `name` | all | Parameter path (below) |
| `dist` | all | `normal`, `lognormal`, `uniform` or `triangular` |
| `spread` | all | `"relative"` (default; spread values are fractions of the nominal) or `"absolute"` (SI units of the parameter) |
| `sd` | normal, lognormal | Standard deviation. A lognormal keeps the nominal value as its mean |
| `half_width` | uniform | Half width about the nominal |
| `low`, `high` | uniform, triangular | Lower and upper offsets from the nominal (`low = -0.03`, `high = 0.08`) |
| `mode` | triangular | Offset of the most likely value (default 0) |
| `bias` | normal, lognormal, uniform | Shift of the centre from the nominal, in the same convention as the spread |
| `min`, `max` | all | Hard physical bounds in SI units; the distribution is truncated by inverse CDF, so no sample is discarded |

Strictly positive parameters are truncated at 1e-6 of their nominal value by default, and a few have physical caps: propeller
efficiency at 1, `fixed_fraction` in [0, 0.95], `fuel_reserve_factor` at least 1, the `cl_max_*` values at the plausibility
limit, mission `fraction` at most 1 and `beta` at most 1.2.

## Parameter paths

| Path | Parameter |
|---|---|
| `aero.cd0`, `aero.k1`, `aero.k2`, `aero.cl_max_clean`, `aero.cl_max_takeoff`, `aero.cl_max_landing`, `aero.delta_cd0_takeoff` | Drag polar and maximum lift |
| `aero_cfd.cd0`, `aero_cfd.k1` | CFD polar (use these when `[aero_cfd]` replaces `aero`) |
| `propulsion.eta`, `propulsion.throttle_ratio` | Propeller efficiency and the engine lapse model's throttle ratio |
| `masses.payload`, `masses.fixed_fraction`, `masses.wing_mass_per_area`, `masses.engine_specific`, `masses.fuel_reserve_factor` | Weight model constants and payload |
| `weight_model.a`, `weight_model.b`, `weight_model.c` | Constants of the custom Raymer and Roskam models |
| `weight_model.empty_fraction_factor` | Multiplier on the statistical empty-weight fraction We/W0 (Raymer and Roskam models) |
| `mission.<segment>.sfc`, `.range`, `.endurance`, `.fraction`, `.mach`, `.altitude` | Mission segment inputs, addressed by the segment name or its index |
| `constraints.<name>.speed`, `.mach`, `.distance`, `.rate`, `.n`, `.altitude`, `.beta`, `.cdr`, `.gradient`, ... | Any numeric field of a constraint, addressed by name or index |
| `layout.*` | Numeric fields of the layout |

`acd uncertainty project.toml --list-parameters` prints every path the project offers with its nominal value. A path that is not
there is reported with the closest matches. Segment and constraint names may contain spaces and dots.

## `[[uncertainty.correlations]]`

| Key | Meaning |
|---|---|
| `a`, `b` | Two inputs of the table |
| `rho` | Gaussian-copula (normal-score) correlation in (-1, 1). The Spearman rank correlation of the sampled values is `(6/pi) asin(rho/2)` |

The set of correlations must form a positive definite matrix; otherwise the table is rejected with a message.
