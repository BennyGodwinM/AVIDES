# Optimization

The `acd-mdo` engine formulates the sizing as a nonlinear program in OpenMDAO
{cite:p}`gray2019` and solves it with gradient-based optimization.

## The OpenMDAO model

```text
design  ->  constraints  ->  mission  ->  weights  ->  objective
(W/S, T/W)   g_loading,      fuel          W0, W_fuel,    f
             g_wing, g_aux   fraction      W_wing, ...
```

Every numeric input in the project file (CD0, a constraint's speed, a mission segment's range) is
an input of the model. This is what makes both sensitivities and extra design variables possible.

## Exact derivatives

Gradients come from two sources:

* **Complex-step** {cite:p}`martins2003` for the physics: the code is written to run with complex numbers, and
  $f'(x) \approx \operatorname{Im} f(x + i h)/h$ with a tiny $h$, which has no subtractive
  cancellation, so it is exact to machine precision. Sparsity colouring reduces the number of
  evaluations when many inputs affect few outputs.
* **Analytic partials** for the weight closure ({eq}`eq-closure` is simple enough to differentiate by hand).

Every run checks the total derivatives against central finite differences; the maximum relative
error is printed (`derivatives max rel. error 4.9e-10 over 8 pairs (ok)`).

## Constraints in the program

Each constraint is normalised so that $g_i \le 0$ is satisfied:

* thrust constraints: $g = (\text{required}(W/S) - T/W)/L_\text{ref}$, with a fixed reference loading $L_\text{ref}$ so the scaling does not move during the solve;
* wing-loading ceilings: $g = (W/S)/(W/S)_\text{max} - 1$;
* reachability rows (lift coefficient, rotation distance, thrust lapse): smooth versions of the
  physical limits that the Rust engine reports as "impossible";
* the weight closure: denominator above its minimum.

## KKT conditions and Lagrange multipliers

At a constrained minimum the gradient of the objective is a non-negative combination of the
gradients of the active constraints,

$$\nabla f + \sum_{i\in\mathcal{A}} \lambda_i\,\nabla g_i = 0,\qquad \lambda_i \ge 0,$$

and $\lambda_i = 0$ for inactive constraints. ACD finds $\lambda$ by non-negative least squares on
this stationarity condition ({cite:t}`martins2021`, Chapter 5, for the theory), reports the **residual** as the KKT
stationarity measure, the largest constraint violation, and the complementarity.

Interpretation: $\lambda_i$ is the rate at which the optimum objective rises per unit
tightening of $g_i$. A large multiplier marks the constraint to relax. In the
[airlifter run](../workflow/optimizing.md), the takeoff multiplier (about 11,400 kg per
unit of normalised requirement) is the biggest.

## Post-optimal sensitivities

For a parameter $p$ (any input), the derivative of the **optimal** objective $f^*$ follows from
the envelope theorem: it is the partial derivative of the Lagrangian,

$$\frac{df^*}{dp} = \frac{\partial f}{\partial p} + \sum_i \lambda_i \frac{\partial g_i}{\partial p},$$

with no re-optimization. The dimensionless **elasticity** is $(p/f^*)(df^*/dp)$. The test suite
confirms these against re-optimization with perturbed inputs.

## Multistart

With `multistart = N`, ACD solves from N Latin-hypercube starting points {cite:p}`mckay1979` in
$(W/S,\ T/W)$ and reports how many converged and how many *distinct* optima were found. For the
smooth problems here, one is the norm; more than one signals a non-convex region (for example,
two competing constraints that each win in different wing-loading ranges), and you should look at
the diagram.

## Pareto and parametric studies

**Pareto** (epsilon-constraint {cite:p}`haimes1971`): minimize objective $A$ subject to objective $B \le \varepsilon$,
for a series of $\varepsilon$ between the single-objective optima.

**Parametric**: set one input to each of a list of values, re-optimize, and record the optimum and
the active set. Use it for questions such as "how does the optimum change as the takeoff run goes
from 3,000 to 6,500 ft".

Both are independent optimizations, so they run in a process pool (`workers`).

## Parallelism

Multistart, Pareto and parametric studies run in a `ProcessPoolExecutor`. Starting each worker
costs about a second, so with fewer than 48 runs a single process is faster; the default
(`workers = 0`) picks automatically.

## Solvers

| Optimizer | Type | Notes |
|---|---|---|
| `SLSQP` (default) | Gradient, SQP {cite:p}`kraft1988` | Best choice for these problems |
| `COBYLA` | Derivative-free | Useful cross-check |
| `trust-constr` | Gradient, trust region | Driven directly through SciPy with the model's analytic totals (a workaround for OpenMDAO's wrapper) |
| `IPOPT`, `SNOPT`, `PSQP`, `NSGA2`, `ALPSO` | pyOptSparse | Only with a self-installed pyOptSparse (no PyPI wheel, no Windows build); otherwise a clear error. Not exercised in CI. SNOPT also needs a licence |

## Wing geometry as design variables

With a `[mdo.geometry]` table (a reference planform: aspect ratio, sweep, thickness) the optimizer can treat
`geometry.aspect_ratio`, `geometry.sweep` and `geometry.thickness` as design variables, with exact derivatives. The engine
then rescales the project's polar and weights with geometry: $K_1 \propto 1/\text{AR}$, $C_{D0}$ with the wing form
factor, $C_{L\max}$ with $\cos\Lambda$, wing mass with aspect ratio, thickness and sweep, and it adds Korn wave drag.
The bundled `examples/mdo_geometry_fighter.toml` frees all three:

```{literalinclude} /_generated/short/geometry.txt
:language: text
```

:::{admonition} Treat the geometry scalings as unverified
:class: warning
The weight scalings are flagged in the code for verification against {cite:t}`raymer2018`, and the lower bound of aspect ratio
1.0 lets the optimizer choose a stubby delta-like wing (here AR 1.8 with 45° sweep and 5.7 % thickness). The result shows
the machinery working (optimal, KKT satisfied, derivatives verified to 1e-8), not that this is a good fighter. Narrow the
bounds to the range you believe, and compare against a design you trust. The Rust solver ignores the table.
:::

## Drag polar from a component buildup

An optional `[aero_buildup]` table replaces `aero.cd0` and `aero.k1` with a Tier 2 buildup: component skin friction and form
factors ({cite:t}`raymer2018` Eqs. 12.26 to 12.33), Korn/Lock wave drag, and an induced-drag factor from the empirical Oswald
efficiency (Eqs. 12.47 to 12.49). Raymer's swept-wing formula falls far below real aircraft for moderate aspect ratios (A = 10, 35 deg sweep gives e = 0.41 by hand) and is not valid for sailplanes, while the book states that e is typically 0.7 to 0.85 (p. 444), so the value used never goes below 0.7 and a note in the result says when the floor applied. For a sailplane or HALE wing enter your own `k1` in `[aero]`. Component areas are ratios to the wing area, so the buildup stays valid as wing loading
changes. See `examples/aero_buildup_fighter.toml`. When it is combined with `[mdo.geometry]`, the optimizer drives the buildup
directly: the geometry thickness goes to the wing components' form factor (`wing_components` in `[mdo.geometry]` names them;
default: lifting components whose name contains "wing"), their max-thickness sweep follows the leading-edge sweep, and aspect
ratio and sweep give $K_1$. This replaces the single-factor scalings above for $C_{D0}$ and $K_1$; $C_{L\max}$, wing mass and
the wave-drag term still come from the geometry model. The fuselage form factor equation was read from a garbled scan and is
marked for checking in the code.

Coupling further disciplines (aerodynamics, structures, propulsion) through the weight closure, with external tools as components
(see [External tools](../external-tools/index.md)), is {bdg-warning}`planned`.
