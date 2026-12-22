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
| `fitted` | $W_e/W_0 = A\,W_0^{C}$ fitted to the cited aircraft database: `jet_airliner`, `jet_trainer`, `single_turboprop` | `data/aircraft` (Wikipedia, article revisions cited) |
| `torenbeek_transport` | Jet transport empty weight built up part by part from the configuration | {cite:t}`torenbeek2013`, Eqs. 8.1 to 8.10 |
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

## Fitted to the aircraft database

Least squares on the logarithms of $W_e/W_0$ against $W_0$ (kg), over `data/aircraft/aircraft.toml`. The 737, 777,
PC-12, T-46 and MQ-9 are left out so the [benchmarks](../about/benchmarks.md) stay independent. A test recomputes every row.

| `class` | Sample | $A$ | $C$ | rms scatter | $W_0$ range (kg) |
|---|---|---|---|---|---|
| `jet_airliner` | 61 turbofan airliners | 1.367 | -0.0828 | 7.4 % | 15,500 to 396,830 |
| `jet_trainer` | 12 turbojet and turbofan trainers | 1.933 | -0.1398 | 10.6 % | 2,982 to 10,722 |
| `single_turboprop` | 46 single-engine turboprops | 1.210 | -0.0974 | 14.3 % | 1,179 to 11,181 |

The scatter is the spread of real aircraft about the line, so treat it as the least uncertainty of one estimate. A
sized weight outside the sample range adds a "Range warning" note. The database figure is the published empty
weight, which is not always the operating empty weight. There is no row for MALE UAS: the database holds too few.

## Jet transport buildup

`torenbeek_transport` computes wing, tails, fuselage, landing gear, power plant, systems, furnishings and operator's
items from the configuration. The wing area and thrust come from the design point, so the empty weight depends on $W/S$
and $T/W$ and needs no reference point. The closure takes the smallest takeoff mass at which
$W_0 (1 - f_{fuel}) - W_{empty}(W_0) = W_{payload}$.

```toml
[weight_model]
kind = "torenbeek_transport"
aspect_ratio = 9.44
taper = 0.278
thickness_ratio = 0.11
sweep_deg = 25.0            # quarter chord
fuselage_length_m = 38.08
fuselage_diameter_m = 3.73  # mean of width and height
seats = 160
# engines = 2, decks = 1; operator_items_n_per_seat: 350 N below 4.5 m diameter, else 500 N
```

Against the printed operating empty weights of 54 airliners from 35 to 397 t (Jenkinson, Simpkin and Rhodes, Data A),
at their printed takeoff weight, geometry and thrust, it is 1 percent low on average and 8.0 percent rms. Nothing is
fitted to that sample; where the tables print no thickness ratio, 0.11 is assumed. The data and the test are in
`crates/acd-validation`. It is for jet transports only.

## Weight confidence

The closure is $W_0 = W_{payload} / (1 - f_{fuel} - f_{empty})$. When payload is under 15 percent of takeoff mass, a
small error in the empty fraction becomes a large error in $W_0$, and the solve adds a "Weight confidence: low" note
saying how much one more point of empty fraction would add. For a `fitted` row it also gives $W_0$ with the
empty fraction one rms of the sample's scatter lower and higher, at the same wing and thrust loading. These notes show
on the Overview, in the reports and under each [benchmark](../about/benchmarks.md). They are not a statistical
confidence interval: they cover the empty-weight fit only, not drag, fuel or mission assumptions.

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
$C_{L,\max}$; `[loads] gust = "far25"` uses the 14 CFR 25.341(a) design gust velocity with the same Kg alleviation, see the project file reference; `far25_continuous` uses the 25.341(b) continuous turbulence limit load `n = 1 + A U_sigma` with a von Karman spectrum and a rigid heave response, and `far25_envelope` the larger of the two). With $W_b$ and $W_f$ the box and shell masses, times the `[technology]`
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
By default the box is spar cap bending material only (times `wing_non_optimum_factor`) and the shell is a thin
cylinder: no buckling or compression knockdown, no torsion or shear-web sizing, one load case, no
concentrated masses. The box uses the `[structures]` aspect ratio, sweep, thickness and taper, except
inside the optimizer with `[mdo.geometry]` (next section). Expect it to come out light until the non-optimum factors are calibrated against your own data. For
`examples/structures_light.toml` replaced by `examples/structures_sizing_light.toml` the takeoff weight falls by
about a third, mostly because the placeholder wing of 12 kg/m² is replaced by a bending-only box. Treat it as a
first consistency check of loads against weight, not as a weight prediction. The optional terms below make it
less optimistic; they are off by default so existing projects do not change.
:::

### Coupling to the wing-geometry design variables

When the optimizer runs with `[mdo.geometry]` (design variables `geometry.aspect_ratio`, `geometry.sweep`,
`geometry.thickness`) and `use_in_sizing` is on, the box no longer uses the `[structures]` planform values. At every
evaluation the design vector supplies the aspect ratio $A$ (span $b=\sqrt{AS}$, so the Schrenk load and the root chord
follow), the thickness-to-chord ratio (spar depth, so cap area scales as $1/(t/c)$) and the quarter-chord sweep
(`sweep_qc_deg`, used by the torsion term only: the bending model itself has no $1/\cos\Lambda$ factor). The `[loads]`
gust mean chord takes the same aspect ratio. The taper ratio stays the `[structures]` value. The statistical
$A^{n}(t/c)^{-0.4}/\cos\Lambda$ wing-mass scaling of `[mdo.geometry]` is subtracted together with the statistical wing, so it
no longer acts. A high aspect ratio then lowers induced drag but raises the cap mass roughly as $A^{1.5}$ at fixed area
and load factor, which gives the interior optimum the statistical scaling only imitates. Both engines implement this
(OpenMDAO by complex step through `structures.with_geometry`, native by finite differences), and they agree on the
bundled test case to 1e-5 in takeoff weight. Without `[mdo.geometry]` nothing changes.

### Optional terms: buckling, second case, torsion, vertical tail

Each term is a switch in `[structures]` and only adds material (or a load case); with every switch off the
numbers are those above.

**Compression buckling** (`buckling = true`). The upper cover is sized to the stiffened-panel stress of
{cite:t}`torenbeek2013` (Eq. 11.71, Sec. 11.7.2),

$$
\sigma_c = k_F \sqrt{E_t\,\frac{L/w}{r}}\quad(\sigma_c \le 420\ \text{MPa}),
$$

with $L/w$ the cover running load (ultimate cap load over the box width, `box_width_fraction` of the chord), $r$
the rib pitch (`rib_pitch_m`, 0.75 m typical, Sec. 11.3.5), $E_t$ the tangent modulus (71 GPa) and $k_F$ Farrar's
efficiency (0.85 for weight prediction). The cover area is the larger of this and the plain tension/yield
area, so buckling never lightens the box. The spar webs (with `torsion`) must not buckle in shear: the
simply supported plate $\tau_{cr} = k_s \pi^2 E/(12(1-\nu^2))\,(t/h)^2$, with
$k_s = 5.35 + 4/(a/h)^2$ ($a$ the rib pitch, $h$ the web height), solved for the thickness (this form,
{cite:t}`raymer2018` Eq. 14.37 with $K$ from the plate theory, is a conservative unstiffened-web check: diagonal
tension is not credited). The fuselage shell compression is limited to Raymer's Eq. 14.33,
$F_\text{crippling} \approx 0.3\,E\,t/R$, which sets $t = \sqrt{n_u M/(0.3\pi E R)}$ in bending.

**Second load case** (`n_negative`). Moments scale with the load factor, so the negative case gives
$P^- = (n^-/n)P^+$ in the caps with tension and compression swapped. The upper cover is the larger of its
compression requirement at $+n$ and its tension requirement at $-n^-$, and the lower cover likewise.

**Wing torsion and shear webs** (`torsion = true`). The torque about the elastic axis, summed from the tip
({cite:t}`raymer2018` Ch. 14, which applies the airfoil moment coefficient to spanwise strips), is

$$
T(y) = \int_y^{b/2}\!\Big[-n\,l'(\eta)\,\big(x_{ac}-x_{ea}\big)\cos\Lambda_{ea} + C_{m0}\,q_D\,c^2\cos\Lambda_{ea}\Big]\,d\eta,
$$

positive nose up. The lift offset $x_{ac}-x_{ea}$ is the aft distance of the quarter-chord line from the elastic
axis (`elastic_axis_fraction` at the root, sweep `elastic_axis_sweep_deg`, default parallel to the
quarter-chord line of sweep `sweep_qc_deg`); $q_D$ is the dive dynamic pressure. This reproduces the trends in
{cite:t}`torenbeek2013` Sec. 11.3.4: a straight wing with the lift ahead of the axis twists nose up, an elastic
axis swept relative to the center-of-pressure line changes the sign inboard, and camber (negative $C_{m0}$)
adds a nose-down moment at dive speed. Three cases are evaluated at every station, positive limit, 1 g at dive
speed and the negative limit (when set), and the largest $|T|$ is used. The closed single-cell box (width
`box_width_fraction` $c$, depth the cap spacing) carries the Bredt-Batho shear flow $q_T = T/(2A)$
({cite:t}`raymer2018` Eq. 14.47). The two spar webs share the vertical shear equally
({cite:t}`torenbeek2013` Sec. 11.3.3), so each web carries $q = n_u(V/(2h) + T/(2A))$ and has thickness
$q/\tau_a$, with $\tau_a$ = `shear_allowable_fraction` $\times F_{tu}$ (Torenbeek takes about half the
cover stress). Cover skin is added only where $q_T/\tau_a$ exceeds the bending cover thickness. Web and torsion
skin are added to the box without the non-optimum factor (which then already includes ribs and fasteners, so
you may want to lower it). The inertia of the wing structure is not applied to the torque.

**Vertical tail case on the fuselage** (`vtail_*` keys). {cite:t}`raymer2018` requires a vertical tail normal
force coefficient of 0.45 at maneuver speed, so $Y = 0.45\,q_A\,S_v$ (limit). The shell at the sized section
carries side bending $Y\,l_v$, shear $Y$ and torque $Y\,z_v$; the thin-tube peak shear stress is
$\tau = n_u\,[\,Y/(\pi R t) + T/(2\pi R^2 t)\,]$ and the thickness is the largest of side bending, crippling
and shear against $\tau_a$. The shell is the thickest of the vertical bending, pressure, vertical tail and minimum gauge cases.

:::{admonition} Verified and not verified
:class: note
Verified in the books or a public source: shell crippling (Raymer Eq. 14.33),
Farrar cover stress (Torenbeek Eq. 11.71, with its 350/420 MPa limits), Bredt-Batho $q=T/2A$ (Raymer
Eq. 14.47), the vertical tail $C_n = 0.45$ requirement (Raymer Ch. 14) and plate buckling $k=4$ and
$k_s = 5.35 + 4(b/a)^2$ for simply supported edges (standard plate theory). Not verified and not
included: Euler column buckling of the caps (Raymer Eq. 14.31; spar caps are laterally constrained by the skin and ribs and treated as stiffened panels instead), Raymer's Fig. 14.39 shear-web coefficient (a graph), clamped-edge coefficients, Johnson
inelastic column curves and the Nicolai Chapter 19 buckling allowables (qualitative only in the book),
and Roskam Part V (statistical weights, no analytic buckling). The default values of `cm0`, the elastic
axis position and the shear allowable fraction are engineering choices, not book numbers.
:::

The OpenMDAO engine mirrors this with complex-step safe arithmetic (`python/acd_mdo/structures.py`),
so gradients through the closure are exact; the two engines agree to the closure tolerance.

Selecting a model in the app: **Weight model** in the sidebar (with a class picker for Raymer and
Roskam) or the **weights** section of the Editor.
