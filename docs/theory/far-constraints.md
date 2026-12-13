# FAR and CS climb and balanced field

Two constraint types model the airworthiness rules that size multi-engine aircraft: `climb_gradient`
(the FAR/CS 23 and 25 climb requirements) and `balanced_field` (the FAR/CS 25 field length with an
engine failure). Both give a **thrust loading** at each wing loading, like the other thrust-type
constraints, and are drawn as curves on the constraint diagram.

(constraint-climb-gradient)=
## Climb gradient

The rules (FAR 25.111, 25.119, 25.121) fix a climb *gradient* $\gamma$ (rise over run) at a speed
that is a multiple $k$ of the stall speed of a flap and gear configuration. With
$C_L = C_{L\max}/k^2$ at that speed, steady climb at small angle needs

:::{math}
:label: eq-climb-gradient
\frac{T}{W} = \frac{\beta}{\alpha}\left(\gamma + \frac{C_D}{C_L}\right),
:::

with $C_D = C_{D0} + \Delta C_{D0} + C_{DR} + K_1 C_L^2 + K_2 C_L$ where $\Delta C_{D0}$ is the
takeoff-flap increment (takeoff configuration only) and $C_{DR}$ is the constraint's extra drag
(`cdr`, for example 0.02 for landing gear). The lift coefficient does not depend on wing loading,
so the *thrust loading* (not the speed) is almost flat in $W/S$; the curve slopes only through the
lapse $\alpha$, which is evaluated at the climb speed.

| Key | Meaning |
|---|---|
| `gradient` | Required gradient as a fraction, for example 0.024 for 2.4 percent |
| `speed_factor` | $k$: 1.2 second segment, 1.25 en route, 1.3 landing climb, 1.5 approach climb as `acd new` sets them |
| `configuration` | `clean`, `takeoff` or `landing`: which $C_{L\max}$ and drag the case uses |
| `engines_total` | Common key. With $n \ge 2$ engines the survivors give $(n-1)/n$ of the thrust: the one-engine-inoperative cases |
| `cdr` | Extra drag, for example gear |
| `delta_isa` | Hot-day offset, used by the 5,000 ft / 81 F turbine cases |

The one-engine-out gradients of FAR 25 grow with the engine count; the presets use the values of
{cite:t}`roskam1` Part I Sec. 3.4.6 (second segment 2.4, 2.7, 3.0 percent for two, three, four
engines; en route 1.2, 1.5, 1.7; approach 2.1, 2.4, 2.7; landing climb 3.2 percent with all engines).

(constraint-far23-67)=
### FAR 23.67: rate from the stall speed

The one-engine-inoperative climb of a light twin is written as a *rate* tied to the stall speed,
$\dot h = c\,V_{so}^2$ in feet per minute with $V_{so}$ in knots (the landing-configuration stall
speed), where $c = 0.027$ for a twin of 6,000 lb or less (FAR 23.67(a)(1)). Setting
`stall_rate_coefficient = 0.027` on a `climb_gradient` constraint switches to this form: the code
computes $V_{so}$ from the wing loading and $C_{L\max,L}$ (so the constraint now depends on
$W/S$), converts the rate to a gradient $\gamma = \dot h / V$ at the flown speed, and uses
{eq}`eq-climb-gradient`. The `gradient` value is then ignored. Use it with `engines_total = 2`; the bundled
`examples/light_twin_far23.toml` has the case at 5,000 ft.

(constraint-balanced-field)=
## Balanced field length

The balanced field length is the distance at which the accelerate-stop distance equals the
continued-takeoff distance after an engine fails at the decision speed. ACD uses the
quasi-analytical continued-takeoff expression of {cite:t}`torenbeek2013` (Eqs. 9.9 to 9.11): the
takeoff run on all engines plus the air distance to a reference height $h = 21$ m (twice the 35 ft
obstacle) flown at the one-engine-out climb gradient:

:::{math}
:label: eq-bfl
L = \frac{W/S}{\rho\,g\,C_{L2}\,k_T\,(T/W)} + \frac{h}{\left(1 - \frac1N\right)(T/W) - C_{D2}/C_{L2}}
:::

where $C_{L2} = C_{L\max,TO}/k_2^2$ is the lift coefficient at $V_2 = k_2 V_s$, $C_{D2}$ the takeoff
polar there, $N$ the installed engine count, and $T/W$ the thrust loading at $V_2$ with all engines.
Multiplying out gives a quadratic in $T/W$,

$$L\,n\,t^2 - (L\,c + A\,n + h)\,t + A\,c = 0,\qquad n = 1-\tfrac1N,\ c = \tfrac{C_{D2}}{C_{L2}},\ A = \tfrac{W/S}{\rho g C_{L2} k_T},$$

and the code takes the larger root, which is the physical one, so no iteration is needed. The
result is converted to the sea-level static loading with the lapse at $V_2$ (and for propeller
aircraft to power loading).

| Key | Default | Meaning |
|---|---|---|
| `altitude` | | Field pressure altitude |
| `distance` | | Balanced field length to meet |
| `engines` | | Installed engines, 2 or more. Do not also set `engines_total` on this constraint |
| `v2_speed_factor` | 1.2 | $k_2$: 1.2 for jets and twin turboprops |
| `run_factor` | 0.85 | $k_T$: thrust and drag allowance in the run, statistical |

:::{admonition} What it does not model
:class: note
This is a concept-design estimate. It is the continued-takeoff side of the balance; it does not compute
the stop leg or the decision speed. A four-engine aircraft can instead be limited by 1.15 times the
all-engine distance, which this constraint does not check. Use the `climb_gradient` cases for the
second-segment climb separately. The tactical airlifter example (`examples/tactical_airlifter.toml`)
carries a 9,000 ft case together with the three FAR 25 climb cases.
:::

## Where they come from in the app

* Editor, **Constraints**, **+ Add constraint**: "Climb gradient (FAR)" and "Balanced field (FAR)", each with a
  form for the keys above. **Requirements sets** adds the FAR 23 and FAR 25 cases, including the "twin piston"
  FAR 23.67 case. See [Requirement presets](../workflow/requirements-presets.md).
* `acd new --requirements far25|far23`: the preset cases.
* In-app Guide topics `constraint.balanced_field` and `constraint.climb_gradient`.
