# Sensitivity, carpet plots and growth factors

The constraint diagram tells you *where* the design point is. The trade tools tell you *why*, and
what it costs to move. They answer the questions a design review asks: which input matters most,
what happens to takeoff weight if the drag is 10 percent worse, how much weight does one more
kilogram of payload really cost, and what the T/W–W/S carpet looks like. The command is
`acd trades`; the app has the same tools on the **Sensitivity** tab.

All four studies re-size the aircraft with the same engine as `acd run`, so they use the project's
method, weight model, layout and drag source. Cases run in parallel; a tornado of about 70 inputs
takes well under a second on the bundled fighter.

## In the app

The **Sensitivity** tab has the same studies: a sorted tornado chart (hover a bar for values and units,
click a row for every metric), carpet plots with parameter pickers, growth-factor cards and the
"what drives my weight" ranking. Results are computed in the background and recomputed when the
project changes (untick *live* to freeze them). The carpet presets (T/W against W/S, cruise L/D and
SFC, induced and parasite drag, payload and range) are starting points: change any input, range or
level count and press *Save preset* to keep it (right-click a saved preset to delete it). Everything
exports to CSV or JSON.

:::{figure} /_static/screenshots/ui-sensitivity-tornado.png
:alt: The Sensitivity tab showing a tornado chart of the lightweight fighter
:class: screenshot

Tornado of takeoff mass on the lightweight fighter, inputs changed by 10 percent. Blue bars are the
input lowered, orange raised; the number on the right is the elasticity.
:::

:::{figure} /_static/screenshots/ui-sensitivity-carpet.png
:alt: A T/W against W/S carpet plot with infeasible cells marked
:class: screenshot

The T/W against W/S carpet. Crosses are cells whose pinned design point misses a constraint; the
diamond is the lightest feasible cell.
:::

:::{figure} /_static/screenshots/ui-sensitivity-growth.png
:alt: Growth factor cards and the ranking of what drives weight
:class: screenshot

Growth-factor cards and the ranking of what drives weight.
:::

(trades-tornado)=
## Tornado: one input at a time

```console
$ acd trades tornado examples/fighter.toml
```

```{literalinclude} /_generated/trades/tornado.txt
:language: text
```

Every numeric input (aerodynamics, propulsion, mass fractions, payload, mission segments and the
parameters of every enabled constraint) is lowered and raised by the same percentage and the design
is re-optimised. *low* and *high* are the change of the sort metric. *elast.* is the elasticity

$$\varepsilon = \frac{\mathrm{d}\ln y}{\mathrm{d}\ln x} \approx \frac{\ln y_+ - \ln y_-}{\ln x_+ - \ln x_-},$$

so an elasticity of 0.4 means that 1 percent more of the input gives 0.4 percent more of the
output, whatever the units. Elasticities make inputs with different units comparable and are the
numbers to rank by. A side that is invalid (a weight fraction above 1) or has no feasible design
is reported as *n/a* and the elasticity becomes one-sided.

Useful options: `--only id,id` restricts the list, `--multipliers` adds the L/D and SFC
multipliers, `--pinned` keeps W/S and T/W at the baseline optimum instead of re-optimising (the
pure weight-closure sensitivity, without the design point moving), `--sort fuel` sorts by another
metric, and `--format csv|json` plus `--out file` export everything (all metrics, low, high and
elasticity). `acd trades params project.toml` lists the input ids.

(trades-growth)=
## Growth factors: what drives my weight

```console
$ acd trades growth examples/fighter.toml
```

```{literalinclude} /_generated/trades/growth.txt
:language: text
```

At the design point the weight closure is $W_0 = W_\mathrm{PL} / (1 - f_\mathrm{fuel} - f_\mathrm{empty})$.
The partial derivatives of $W_0$ are the **growth and trade factors** of {cite:t}`roskam1`
(Part I, Section 2.7, pp. 67 to 80: Eq. 2.27 for payload, Eq. 2.29 for empty weight, Eqs. 2.42 to
2.44 and Table 2.20 for range, endurance, L/D and SFC) and the growth-sensitivity trade studies of
{cite:t}`raymer2018` (Section 19.5, pp. 724 to 725, Table 19.1, including the "dead weight" study).

- **Payload.** For the simple weight model $\partial W_0/\partial W_\mathrm{PL} = W_0/W_\mathrm{PL}$:
  for each kilogram of payload added, the aircraft grows by this many kilograms, mission unchanged.
- **Empty weight.** Raising the empty weight terms and re-closing gives
  $\partial W_0/\partial W_E = 1/(1 - f_\mathrm{fuel})$ in the simple model: the extra structure has
  to be carried, and the fuel to carry it.
- **Range, endurance, L/D, SFC.** With one Breguet cruise segment of fuel burn
  $X = Rc/(V\,L/D)$ and end-of-mission fraction $\beta$ the partials are
  $\partial W_0/\partial R = (W_0^2/W_\mathrm{PL})\,k_\mathrm{res}\,\beta\,X/R$ and
  $\partial W_0/\partial(L/D) = -(W_0^2/W_\mathrm{PL})\,k_\mathrm{res}\,\beta\,X/(L/D)$, and the same
  with $+X/c$ for SFC. The unit tests check these closed forms against the app's numbers, and
  against a hand calculation of a single cruise segment.

*change of W0* is for the step in the last column; *elast.* is $(\partial W_0/\partial y)(y/W_0)$,
the percent change of takeoff weight for one percent change of the driver. The list is sorted by
the absolute elasticity: that is the ranking of what drives weight. The L/D and SFC elasticities
are equal and opposite, as Breguet's equation demands.

The factors hold the **design point** (W/S and T/W) fixed. That is how the books define them, and
it answers "how much does the airplane that I have grow". The tornado above re-optimises instead.
Where the two differ, the design point is moving: the constraints are working.

(trades-carpet)=
## Carpet plots

```console
$ acd trades carpet examples/fighter.toml \
    --a design.ws:-20%:+20%:3 --b design.loading:-30%:+30%:3 --x ws --y loading
```

A carpet plot ({cite:t}`raymer2018`, Section 19.4, pp. 717 to 724; also {cite:t}`roskam1` Chapter 3)
evaluates two parameters at N levels each over the full grid and draws the results in a plane of two
output metrics, as two families of curves of constant parameter. `--a` and `--b` are
`ID:LO:HI:N`; bounds are percentages of the baseline (`-20%`), quantities with units (`"35000 ft"`),
or bare SI numbers. The parameters can be any input (`acd trades params`), the L/D and SFC
multipliers (`aero.ld_factor`, `mission.sfc_factor`) or the design variables `design.ws` and
`design.loading`, which pin the design point: the classic T/W–W/S carpet with the constraints drawn
as infeasible cells.

```{literalinclude} /_generated/trades/carpet.txt
:language: text
```

A cell is **infeasible** when the aircraft has no closed design, when a pinned design point misses a
constraint (the failing constraint is named), or when it breaks a `--limit w0<=20000` or
`--limit ld>=12`. The **optimum** cell is the feasible one with the lowest `--objective` (default
takeoff mass). Other useful pairs: aspect ratio and sweep with a drag buildup
(`buildup.aspect_ratio`), cruise L/D and SFC, payload and range.

(trades-doe)=
## Design of experiments

```console
$ acd trades doe examples/fighter.toml --var mass.payload:-20%:+20%:3 \
    --var aero.cd0:-10%:+10%:4 --sampling grid --out doe.csv
$ acd trades doe examples/fighter.toml --var aero.k1:-20%:20% --var mass.fixed_fraction:-10%:10% \
    --sampling lhs --n 200 --seed 3 --format json --out doe.json
```

`--sampling grid` runs every combination of the levels, `lhs` a Latin hypercube
({cite:t}`mckay1979`) and `random` uniform points. Any number of `--var` axes; up to 200 000 runs.
Results are one row per run with the inputs, a feasibility flag and every output (SI units).

## In reports

`acd run project.toml --format pdf,xlsx --trades` adds a **Sensitivity** page to the PDF buildup report
(tornado figure, the table of the 14 largest inputs with elasticities, and the growth-factor ranking)
and a *Sensitivity* sheet to the workbook (every input, low and high values and elasticities of takeoff
mass, fuel, wing area, T/W, W/S and cost, then the growth factors). The Reports tab includes the
sections whenever the Sensitivity tab has results.

`acd run project.toml --format xlsx --uncertainty` adds an *Uncertainty* sheet: spread of takeoff weight, fuel and loadings (mean, SD, P5, P50, P95), the probability that each constraint drives the design, the probability that the fixed design stays feasible, and the sensitivity of takeoff weight to each uncertain input. It uses the project's `[uncertainty]` inputs, or the standard distributions when there are none (see [Uncertainty](uncertainty.md)).

## Which metric is what

| key | metric | unit in files |
| --- | --- | --- |
| `w0`, `empty`, `fuel` | takeoff, empty and fuel mass | kg |
| `area` | wing area | m² |
| `installed` | sea-level thrust (N) or power (W) | N or W |
| `ws`, `loading` | W/S and T/W (P/W for propellers) | N/m², –, W/N |
| `cost` | cost per aircraft, DAPCA IV with the project's `[mdo.cost]` inputs | USD |
| `ld` | L/D of the mission segment that burns the most fuel | – |
| `fuel_fraction` | mission fuel fraction including reserves | – |

:::{admonition} Limits of the method
:class: note
Perturbations of 10 percent are in the linear range for most inputs; large steps through a kink
(a constraint changing from active to inactive) are not linear, which is what the low and high
columns show. With `--pinned` or the growth factors the design point is held, so constraints can
be violated at the perturbed point: read them as weight-closure sensitivities, not as designs.
Drag inputs are overridden when the project has an `[aero_cfd]` or `[aero_buildup]` block; the
tool then offers the block's own inputs (the CFD polar, or aspect ratio and sweep of the buildup).
:::
