# Weight models

The sizing closure ([Sizing](sizing.md)) needs an **empty weight** for every candidate design. The project's
`[weight_model]` table selects how it is computed. The default keeps the parametric placeholder
used throughout the examples; two statistical models from the textbooks replace it when you want
numbers that follow published aircraft.

| `kind` | What it does | Source |
|---|---|---|
| `simple` (default) | Fixed fraction plus wing mass per area plus engine mass from installed thrust: the closure of [Sizing](sizing.md) | placeholder |
| `raymer` | Empty-weight fraction $W_e/W_0 = A\,W_0^{C}\,K_{vs}$ for a chosen aircraft class | {cite:t}`raymer2018`, Table 3.1 |
| `roskam` | $\log_{10}W_E = (\log_{10}W_{TO} - A)/B$ for a chosen class | {cite:t}`roskam1`, Section 2.5, Eq. 2.16 and Table 2.15 |
| `raymer_custom`, `roskam_custom` | The same forms with your own constants | your data |

## Raymer

The fraction is a regression on takeoff weight. $A$ and $C$ come from the class (for example
`jet_fighter`), with $W_0$ in kilograms in the metric column of the table; $K_{vs}$ is 1.04 for a
variable-sweep wing and 1.00 otherwise. Composite structure is taken as 0.95 times the
statistical value, the book's rule of thumb. ACD implements the 16 classes of Table 3.1.

## Roskam

Weights are in pounds in the regression. ACD implements the rows of Table 2.15 whose text could be
read reliably. Several rows (homebuilt, single-engine piston, agricultural, and the military
patrol, bomber and transport rows) are not available; choose `roskam_custom` with your own
$A$ and $B$ for those.

## Tying the regression to the design point

A statistical regression depends only on $W_0$, not on wing loading or thrust loading, so by itself it
would make the weight surface flat in $W/S$ and $T/W$ and the minimum meaningless. Two optional
adjustments reintroduce the dependence. Each adds only the *difference* from a reference design that is already inside the regression:

* `reference_loading`: the $T/W$ (or $P/W$) the regression already contains. Empty weight changes by $W_0\,(\text{loading}-\text{reference})/\text{engine\_specific}$.
* `reference_wing_loading` (N/m²): the wing loading already contained. Empty weight changes by $W_0\,\big(c_w g/(W/S) - c_w g/(W/S)_{ref}\big)$, with $c_w$ the `wing_mass_per_area`.

Leave both out to use the pure regression.

```toml
[weight_model]
kind = "raymer"
class = "jet_fighter"
reference_loading = 0.9
reference_wing_loading = 3500.0
```

:::{admonition} Statistical models do not agree with each other
:class: warning
For the lightweight fighter (payload 1,800 kg) the simple model gives 9,760 lb, the Roskam class
regression 11,166 lb and the Raymer jet-fighter regression 21,112 lb. Regressions describe
*typical* aircraft of the class; a 1,800 kg payload is a small fraction of the takeoff weight of
the aircraft in the book's data. Use the statistical models when your payload and mission resemble
the class, and treat a large spread as information about how far outside the data you are. See the short
example [Compare weight models and layouts](../examples/short/layouts-and-weights.md).
:::

## Structures as a weight model

With `[structures] use_in_sizing = true` the wing box and fuselage shell of the first-pass
structures module (spar cap bending material from a Schrenk load, plus a thin pressure and bending
shell; {cite:t}`nicolai2010`, Chapter 19) replace the statistical wing and fuselage structural mass
inside the closure. It works on top of any `[weight_model]`.

The wing area is $S = W_0 g/(W/S)$ and the limit load factor is `n_limit` or, from `[loads]`, the
positive limit of the V-n diagram (maneuver or gust, evaluated at the current weight and the clean
$C_{L,\max}$). With $W_b$ and $W_f$ the box and shell masses, times the `[technology]`
`structure_factor`, the empty mass changes by

$$
\Delta(W_0) = W_b + W_f - W_0\,(c_w g/(W/S) + f_f),
$$

with $c_w$ the `wing_mass_per_area` (layout factor applied) and $f_f$ the `fuselage_statistical_fraction`
(taken only when a fuselage is sized). The closure is then
$W_0 = W_\text{payload} / (1 - f_\text{fuel} - \ldots - W_e/W_0 - g_m \Delta/W_0)$, iterated like
the statistical models. For `simple` this swaps the wing term for the box and the fixed fraction
for itself minus $f_f$ plus the shell. For `raymer` and `roskam`, which give only a total, the same
$\Delta$ is added to the regression, so the wing the regression is assumed to carry is the simple
wing estimate, which is a modelling choice and not a result of the books.

:::{admonition} First-pass limits
:class: warning
The box is spar cap bending material only (times `wing_non_optimum_factor`) and the shell is a thin
cylinder: no buckling or compression knockdown, no torsion or shear-web sizing, one load case, no
concentrated masses, and no coupling to the planform in `geometry` (it uses the `[structures]`
aspect ratio and taper). Expect it to come out light until the non-optimum factors are calibrated
against your own data. For `examples/structures_light.toml` replaced by
`examples/structures_sizing_light.toml` the takeoff weight falls by about a third, mostly because
the placeholder wing of 12 kg/m² is replaced by a bending-only box. Treat it as a first
consistency check of loads against weight, not as a weight prediction.
:::

The OpenMDAO engine mirrors this with complex-step safe arithmetic (`python/acd_mdo/structures.py`),
so gradients through the closure are exact; the two engines agree to the closure tolerance.

Selecting a model in the app: **Weight model** in the sidebar (with a class picker for Raymer and
Roskam) or the **weights** section of the Editor.
