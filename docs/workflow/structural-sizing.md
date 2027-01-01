# Structural sizing: the wing box

The **Structural sizing** tab (Analyze, with **Advanced** on) sizes the wing box of the design point station by
station and shows which failure mode sets each thickness. It is a first-pass sizing for trades, not a stress
analysis: nothing it finds changes the sized aircraft.

## Start

Press **Start structural sizing**. This adds a `[structures]` table to the project (and starting flight loads if
there are none, because the [limit load factor](../reference/ui.md#loads-tab) comes from the V-n diagram). The
wing planform is taken from `[stability]` when the project has it. Check every input, then save the project to
keep them.

## Inputs

| Card | What to set |
|---|---|
| Load case | The limit load factor (from the V-n diagram unless you set it), the ultimate factor, an optional negative case, the fuel carried in the wing, and whether to also check empty tanks. |
| Planform and box | Aspect ratio, taper, thickness ratio, box width as a fraction of chord, rib pitch and quarter-chord sweep. |
| Material and checks | Yield and ultimate strength and density. Switches add panel buckling, torsion with spar webs, a 1 g fatigue stress limit for the lower cover, and a minimum gauge. |

## Results

- **Cards**: root bending moment, root upper cover thickness with its governing mode, wing box mass and share of
  takeoff mass, tip deflection at limit load (cover bending only), and the fuselage shell when the fuselage
  length and diameter are set.
- **Thickness along the span**: upper cover, lower cover and spar web. Cover thickness is *smeared*: the skin plus
  the stringers spread over the box width. Click the plot to pick a station.
- **Shear, moment and torque**: each as a share of its root value.
- **Margins of safety**: at the chosen station, one row per failure mode for each part, smallest first. The margin
  is allowable divided by applied, minus 1. The mode marked **sets thickness** has margin 0. Click a mode to see
  the equation and its source.

## What each check is

| Mode | Rule | Source |
|---|---|---|
| Yield at limit load, ultimate strength | Cap load *P = M / d* over the cover area | Nicolai and Carichner, Vol. 1, Ex. 19.2; 14 CFR 25.303 |
| Stiffened panel buckling | Rib-supported stiffened cover, capped at 420 MPa | Torenbeek, *Advanced Aircraft Design*, Eq. 11.71 and Sec. 11.7.2 |
| Fatigue, 1 g stress | Lower cover tensile stress in level flight against your limit | Torenbeek, Sec. 11.7.1 (about 75 MPa for riveted 2024-T3 short-range, 110 MPa for integral long-range) |
| Torsion shear | *q = T / 2A* around the closed box | Raymer, Eq. 14.47 |
| Shear strength | Web carries half the shear plus the torsion flow | Torenbeek, Sec. 11.3.3 |
| Shear buckling | Flat web between ribs, simply supported | Raymer, Eq. 14.37 |
| Minimum gauge | The smallest thickness you can build | Your input |

## Limits

There are no cutouts, joints, concentrated masses (engines, gear), aeroelastic stiffness or damage-tolerance
checks yet, and the weight factor `wing_non_optimum_factor` that covers ribs and fittings is 1 until you set it.
Treat the mass as bending and torsion material only. The same numbers come from `acd structures`.
