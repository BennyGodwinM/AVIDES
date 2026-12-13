# Mission and fuel

The mission is a list of segments, each with a weight fraction $W_\text{end}/W_\text{start}$.
The product of the fractions is the mission end-to-start weight ratio, and the **fuel fraction**
is

$$f_\text{fuel} = k_\text{res}\,\bigl(1 - \prod_i \tfrac{W_{i+1}}{W_i}\bigr),$$

where $k_\text{res}$ = `fuel_reserve_factor` scales the burned fuel to include reserves and
trapped fuel. This is the weight-fraction method of {cite:t}`raymer2018` (Section 3.4) and
{cite:t}`nicolai2010` (Chapter 5).

## Segment models

**Fixed fraction** (start, taxi, takeoff, climb, descent, landing): you give $W_\text{end}/W_\text{start}$
(0.97 to 0.995 per segment is typical).

**Breguet cruise.** From $dW = -c\,T\,dt$ with $T = D = W/(L/D)$ and $ds = V\,dt$,

$$\frac{W_\text{end}}{W_\text{start}} = \exp\!\left(-\frac{R\,c}{V\,(L/D)}\right),$$

where $c$ is the thrust-specific fuel consumption in 1/s (the input is in 1/h) and $L/D$ is the
lift-to-drag ratio at the segment's actual weight and speed:

$$\frac{L}{D} = \frac{C_L}{C_{D0} + K_1 C_L^2 + K_2 C_L},\qquad C_L = \frac{\beta_\text{seg}\,(W/S)}{q}.$$

ACD evaluates $L/D$ at the *start-of-segment* weight, not an average over the segment. For a long
leg, split it into two or three `cruise` segments to follow the aircraft getting lighter.

**Breguet loiter** at best endurance:

$$\frac{W_\text{end}}{W_\text{start}} = \exp\!\left(-\frac{E\,c}{(L/D)_\text{max}}\right),\qquad
\left(\frac{L}{D}\right)_\text{max} = \frac{1}{2\sqrt{K_1 C_{D0}}}.$$

## Coupling to wing loading

This is why the constraint diagram and the mission belong together. $L/D$ in cruise depends on
$C_L = \beta (W/S)/q$, so the fuel fraction depends on the wing loading:

:::{figure} /_static/figures/theory-mission-coupling.png
:alt: Cruise L/D and mission fuel fraction against wing loading for the fighter
:name: fig-mission-coupling

The fighter's outbound-cruise $L/D$ and total mission fuel fraction against wing loading. A
cruise $L/D$ peaks near the wing loading of maximum $L/D$ at that altitude and Mach number; fuel
fraction is lowest there, and rises on either side.
:::

## Propeller aircraft

For propeller aircraft the Breguet range equation uses propeller efficiency and
power-specific fuel consumption, $R = (\eta/c_p)(L/D)\ln(W_0/W_1)$. ACD's mission input takes
an *equivalent* thrust-specific consumption instead, so the same code serves both:

$$c = \frac{c_p\,g\,V}{\eta}.$$

At 150 kt (77 m/s) with $c_p = 0.50$ lb/hp/h ($= 8.45\times10^{-8}$ kg/J) and $\eta = 0.8$,
$c = 8.45\times10^{-8}\times 9.81\times 77/0.8 = 8.0\times10^{-5}\ \text{s}^{-1} = 0.29\ \text{h}^{-1}$.
The [UAV example](../examples/full/male-uav.md) uses 0.25 and 0.20 1/h, typical of an efficient
turbocharged engine with a good propeller.

## Limits

* Climb, combat and hover segments exist (Raymer Eqs. 6.9 and 6.10 for climb); descent still uses a fixed fraction.
* No step cruise (altitude changes during cruise), reserve fuel as a mission (alternate and hold):
  use the reserve factor, or add `cruise` and `loiter` segments for them.
* Payload drop and weight changes other than fuel burn are not modelled as segment effects.
