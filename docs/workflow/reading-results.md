# Reading the results

A solved project gives you a diagram, a design point and a buildup. This page shows how to
interpret each, using the tactical airlifter as the running example.

:::{figure} /_static/figures/diagram-tactical_airlifter.png
:alt: Constraint diagram of the tactical airlifter
:name: fig-diagram-airlifter

Constraint diagram of the tactical airlifter. The takeoff constraint (blue) rises with wing
loading and sets the design point at the right-hand end of the envelope, where the landing
constraint stops the sweep at 130 psf.
:::

## Which constraint is driving the design?

At the design point, look at **active**. In {numref}`fig-diagram-airlifter` the 4,500 ft takeoff
sets the thrust requirement. That tells you what to do next:

* Reducing thrust requires relaxing the takeoff distance, raising `cl_max_takeoff`, lowering
  `delta_cd0_takeoff` or the rolling friction `mu`, or accepting a higher wing loading limit.
* Adding more thrust capacity than the takeoff needs buys nothing: the other constraints are all
  below the line.

The [Buildup tab](../getting-started/tour.md) and the HTML report list the **margin** of every
constraint at the design point. A constraint with a small margin is nearly active: a modest
change in any input will make it the driver.

### Let the assistant read it for you

The Diagram tab has a collapsible **Explain this design** panel, and `acd explain project.toml`
prints the same thing. It lists every requirement as a ranked card: whether it is active, the
physics of why, and its **cost**, the change in the objective per 1 percent tighter requirement
(found by tightening and relaxing the requirement 5 percent and re-sizing the aircraft, so it
works like a Lagrange multiplier). It also says what pins wing loading and ranks the levers that
would move the design point, for example "relax the takeoff distance 10 percent saves 340 lb".
Click a card to thicken its curve on the diagram. Nothing is sent anywhere: the text is computed
from the solver, so the same project always gives the same explanation. Costs are local, so a
large relaxation can hand the design to another requirement.

The **Compliance** view of the Requirements tab (and `acd compliance project.toml`) lists every
requirement with its source, the loading it demands, the loading the design provides, and the
margin, with an "N of M met" count. A requirement within half a percent of its limit is marked
*sizing*: it is the one driving the design. Click a row to open the constraint in the Editor, which scrolls to it and
briefly highlights it. Chips above the table limit the list to All, Sizing, Fail or one source (spec,
regulation, program, user), and "Tightest margin first" puts the lowest margins at the top;
`acd compliance project.toml --sort margin` does the same in the text output.

## Minimum on the envelope versus the edge of the feasible region

The design point is the minimum of the objective along the envelope. The envelope falls as W/S
falls on the left (a bigger wing needs less thrust for takeoff) but the bigger wing weighs more;
the minimum balances the two. The minimum can also sit on an **edge of the feasible region**:

* at a **wing-loading ceiling** (dashed vertical line, from stall or landing), or
* where a constraint becomes **unreachable**, as the 2 g turn does in the airlifter at 130 psf.

When the point is on an edge, that edge is what stops you from going to a smaller wing. Relaxing
that requirement (a lower stall speed would move a ceiling; a higher CLmax or a lower load factor
would move the turn limit) is where the next kilogram is saved. In the optimizer this appears as an
active constraint with a large multiplier: the airlifter's 2 g turn "lift coefficient" row.

## The buildup

:::{figure} /_static/figures/buildup-tactical_airlifter.png
:alt: Weight buildup of the airlifter as a stacked bar
:name: fig-buildup-airlifter

Takeoff weight buildup of the airlifter at its design point.
:::

Payload is fixed by the requirement. **Fuel** comes from the mission. **Wing** and **engine** weights
are the parametric terms of the weight closure; **other empty** is `fixed_fraction` times takeoff
weight. Compare these fractions with a similar aircraft: if the empty-weight fraction is far off,
adjust `fixed_fraction` ([Calibration](calibration.md)).

## What "unreachable" means

A constraint reports *unreachable* (or the diagram line breaks) where the requested condition
cannot be flown at that wing loading: the lift coefficient needed, $nW/(qS)$, is above
`cl_max_clean`, the rotation distance leaves no room for the ground roll, or the thrust lapse
has gone to zero. The Rust engine reports the whole wing-loading point as impossible; the
OpenMDAO engine turns each of these into a smooth *reachability* constraint (see the
`reachability` rows in `mdo_constraints.csv`), so it can still make progress.

In the airlifter diagram, the 2 g turn (pink) stops at about 130 psf for exactly this reason: at
higher wing loadings the turn needs more lift than the clean wing can give.

## When no design exists

*No feasible design point found* means the sizing never closes. Common reasons:

| Message or sign | Likely cause | Fix |
|---|---|---|
| Every curve is blank | The sweep range is outside the feasible region, or the lift coefficient needed exceeds CLmax everywhere | Widen `ws_min`/`ws_max`, check units, raise CLmax |
| Curves exist but no point | The weight closure diverges: fuel + fixed + wing + engine fractions add to nearly 1 | Reduce range or endurance, lower `fixed_fraction`, improve L/D, raise `engine_specific` |
| The point is at the edge of the sweep | The minimum is outside the range | Widen the sweep |
| `weight closure` constraint is active in `acd-mdo` | The mission is not feasible with this airframe technology | See the [UAV example](../examples/full/male-uav.md), where 30 h of endurance fails to close |
