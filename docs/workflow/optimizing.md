# Trade and optimize

`acd run` gives you the answer. `acd-mdo run` helps you understand it. The OpenMDAO engine solves
the same problem with gradient-based optimization and exact derivatives, then analyses the
optimum: which constraints are active, what each costs, and which inputs matter.

## The mathematical problem

Choose wing loading $W/S$ and thrust (or power) loading $T/W$ to

$$\min_{W/S,\ T/W}\ f \quad\text{subject to}\quad g_i(W/S,\ T/W)\le 0,$$

where $f$ is the objective and each $g_i$ is a normalised constraint. The constraints are the
thrust constraints (required loading minus available), the wing-loading ceilings (stall, landing),
some physical *reachability* conditions, and the weight closure. [Theory: optimization](../theory/optimization.md)
defines each.

## Running it

```console
$ acd-mdo run examples/tactical_airlifter.toml --out out
```

`--out` writes `mdo.json`, `mdo_report.html` and the CSV tables, from either engine. In the app, the
OpenMDAO tab has a **Save** row under the result heading: on Windows and macOS it writes them all to a
folder you pick; in the browser each file downloads on its own button.

```{literalinclude} /_generated/tactical_airlifter/mdo.txt
:language: text
```

The summary lines mean:

`status OPTIMAL`
: The optimizer converged and the KKT conditions hold to tolerance.

`active`
: Each active constraint with its **Lagrange multiplier** λ. A multiplier is the marginal cost
  of the constraint: a unit tightening of the normalised $g_i$ raises the optimum objective by λ.
  Two constraints are active here: the takeoff run and the lift-coefficient limit of the 2 g turn.
  The multiplier on the takeoff constraint (about 11,000 kg per unit of normalised
  requirement) is larger than any other: that is the constraint to attack.

`KKT`
: The size of the stationarity residual and the largest constraint violation. Values near
  $10^{-9}$ or below mean a proven local optimum.

`derivatives`
: Maximum relative error between the exact (complex-step) total derivatives and central finite
  differences. This is a self-test: if it were large, the optimizer's answer would not be
  trustworthy.

`top drivers`
: The five inputs with the largest **elasticity**: percentage change in the optimum per
  percentage change in the input. See below.

`multistart`
: How many Latin-hypercube starting points converged, and how many *distinct* optima were
  found. One distinct optimum means the problem is unimodal in practice.

`vs Rust`
: The check against the Rust engine's design point. They should agree to $10^{-6}$.

## Running it from the app

The **▶ Optimize** button in the top bar (visible on every tab) and **Run optimizer** on the **OpenMDAO** tab start the
same run on the current project, in the background; the button then reads "Optimizing…" and is disabled until the run ends. The
tab opens and shows the engine's progress while it works, instead of waiting for the final answer: the **stage**
(for example the first optimization or a multistart) with its position, the **job count** for multistart, Pareto and
parametric runs, the **objective trace** so far, and the **design point found so far**. **Cancel** stops the engine process
itself; nothing is left running, and the result of a cancelled run is discarded.

:::{figure} /_static/screenshots/ui-mdo-topbar.png
:alt: The OpenMDAO tab with the Optimize button in the top bar and a finished run
:class: screenshot
:name: fig-mdo-topbar

The **OpenMDAO** tab after a run: **Optimize** in the top bar, the options on the left, the engine
summary, the comparison with the Rust solution and the multipliers on the right.
:::

If the engine is not found the tab says "engine unavailable"; see [Troubleshooting](../reference/troubleshooting.md).
The objective drop-down offers takeoff, empty and fuel weight, wing area, installed thrust or power and
[program cost](program-cost.md) per aircraft. Tick **Blend objectives** to minimise a weighted sum instead: give each
objective a weight (0 leaves it out). Each term is divided by its value at the starting design, so weights are
comparable across weight, area and cost. The same blend can be written as `objective = { takeoff_weight = 1.0, cost = 0.5 }`
in the project's [`[mdo]` table](../reference/mdo-table.md). With a blend the result tables show the first objective.

## Sensitivities: what drives the answer?

:::{figure} /_static/figures/sensitivities-tactical_airlifter.png
:alt: Elasticities of the optimum takeoff weight of the airlifter
:name: fig-sens-airlifter

Elasticity of the optimum takeoff weight to each input, airlifter. Bars to the right: increasing
the input increases the optimum weight.
:::

Every numeric input of the project (CD0, each constraint's speed or distance, each mission
segment's range and fuel consumption, ...) is an input of the OpenMDAO model, so **every one of
them gets a derivative** of the optimum with respect to it, computed with the envelope theorem
(no re-optimization). The elasticity is the dimensionless version: +1 means a 1 % increase gives a 1 %
heavier aircraft.

Reading {numref}`fig-sens-airlifter`:

* The three fixed mission fractions (start, climb, landing) have elasticity about −2.5: a 1 %
  better fixed fraction saves about 2.5 % in takeoff weight. These look like tiny numbers but
  fuel fraction compounds.
* Payload has elasticity exactly +1.0: the optimum weight is proportional to payload in this
  model.
* `fixed_fraction` +0.85 shows how much the airframe empty weight matters; the sensitivity of the
  takeoff constraint's β (+0.38) and liftoff speed factor (+0.33) show that the *takeoff
  requirement* dominates the thrust sizing.

Use the table in `mdo_sensitivities.csv` for every input.

## Parametric studies

A parametric study re-optimizes for each value of one input and records the whole optimum. In
the project file:

```toml
[mdo]
parametric = [
  { param = "constraints.0.distance", values = ["3000 ft", "3500 ft", "4000 ft", "4500 ft", "5500 ft", "6500 ft"] },
]
```

:::{figure} /_static/figures/parametric-tactical_airlifter-0.png
:alt: Optimum takeoff weight and T/W against takeoff distance
:name: fig-param-airlifter

Parametric study of the takeoff distance requirement: the optimum takeoff weight (left) and
the thrust loading at the optimum (right).
:::

Parameters are named by path: `aero.<field>`, `propulsion.<field>`, `masses.<field>`,
`constraints.<index>.<field>` and `mission.<index>.<field>`, with indices counted from 0 in file
order. Values may be unit strings or numbers; use `lower`, `upper` and `points` for an evenly
spaced range. The path list is in `mdo.json` under `sensitivities`.

## Pareto fronts

```toml
[mdo]
pareto = { objectives = ["takeoff_weight", "installed"], points = 9 }
```

The epsilon-constraint method {cite:p}`haimes1971` minimizes the first objective while bounding the second, at a series of
bounds. The result is the trade-off curve between the two.

:::{figure} /_static/figures/pareto-tactical_airlifter.png
:alt: Pareto front of takeoff weight against installed thrust for the airlifter
:name: fig-pareto-airlifter

Takeoff weight against installed thrust for the airlifter: buying down installed thrust by 12 % costs about 6 %
in takeoff weight.
:::

Objectives are `takeoff_weight`, `empty_weight`, `fuel_weight`, `wing_area`, `installed`
(sea-level static thrust or power) and `cost`. You can also blend them:
`objective = { takeoff_weight = 1.0, fuel_weight = 0.5 }`; each term is normalised by its value
at the reference design.

## Extra design variables

By default the optimizer varies only $W/S$ and $T/W$. To also let it choose, for example,
the takeoff CLmax (within technology limits):

```toml
[mdo]
design_variables = [ { param = "aero.cl_max_takeoff", lower = 1.6, upper = 2.4 } ]
```

It will push the variable to a bound if the objective improves monotonically. A bound that ends
up active appears in the `KKT` section of the result (*active_bounds*); treat that as a prompt
to ask whether the bound is physically right.

## Choosing an optimizer

SLSQP {cite:p}`kraft1988` (via SciPy {cite:p}`virtanen2020`) is the default and is the right choice for these small, smooth problems.
COBYLA is derivative-free and a useful cross-check; trust-constr is available too.
pyOptSparse optimizers (IPOPT, SNOPT, PSQP, NSGA2, ALPSO) run only if you install
pyOptSparse yourself (it has no PyPI wheel and no Windows build, so the app does not ship it; SNOPT also needs a
licence). Otherwise the engine stops with an error saying what to install, and `python -m acd_mdo --version`
lists the usable optimizers under `capabilities`. Use `--set optimizer=COBYLA` for a quick cross-check:

```{literalinclude} /_generated/short/cobyla.txt
:language: text
```

Both reach the same optimum. For why the derivatives are exact, see
[Theory: optimization](../theory/optimization.md).
