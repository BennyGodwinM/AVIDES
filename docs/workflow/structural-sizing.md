# Structural sizing

The **Structural sizing** tab (Analyze, with **Advanced** on) sizes the wing box and the fuselage skin of the design point
and shows which failure mode sets each thickness. Pick the view with the **Wing box / Fuselage** switch. It is a first-pass sizing for trades, not a stress
analysis: nothing it finds changes the sized aircraft.

## Start

Press **Start structural sizing**. This adds a `[structures]` table to the project (and starting flight loads if
there are none, because the [limit load factor](../reference/ui.md#loads-tab) comes from the V-n diagram). The
wing planform is taken from `[stability]` when the project has it. Check every input, then save the project to
keep them.

## Wing box inputs

| Card | What to set |
|---|---|
| Load case | The limit load factor (from the V-n diagram unless you set it), the ultimate factor, an optional negative case, the fuel carried in the wing, and whether to also check empty tanks. |
| Planform and box | Aspect ratio, taper, thickness ratio, box width as a fraction of chord, rib pitch and quarter-chord sweep. |
| Material and checks | Yield and ultimate strength and density. Switches add panel buckling, torsion with spar webs, a 1 g fatigue stress limit for the lower cover, and a minimum gauge. |

## Wing box results

- **Cards**: root bending moment, root upper cover thickness with its governing mode, wing box mass and share of
  takeoff mass, tip deflection at limit load (cover bending only), and the fuselage shell when the fuselage
  length and diameter are set.
- **Thickness along the span**: upper cover, lower cover and spar web. Cover thickness is *smeared*: the skin plus
  the stringers spread over the box width. Click the plot to pick a station.
- **Shear, moment and torque**: each as a share of its root value.
- **Margins of safety**: at the chosen station, one row per failure mode for each part, smallest first. The margin
  is allowable divided by applied, minus 1. The mode marked **sets thickness** has margin 0. Click a mode to see
  the equation and its source.

## Wing box checks

| Mode | Rule | Source |
|---|---|---|
| Yield at limit load, ultimate strength | Cap load *P = M / d* over the cover area | Nicolai and Carichner, Vol. 1, Ex. 19.2; 14 CFR 25.303 |
| Stiffened panel buckling | Rib-supported stiffened cover, capped at 420 MPa | Torenbeek, *Advanced Aircraft Design*, Eq. 11.71 and Sec. 11.7.2 |
| Fatigue, 1 g stress | Lower cover tensile stress in level flight against your limit | Torenbeek, Sec. 11.7.1 (about 75 MPa for riveted 2024-T3 short-range, 110 MPa for integral long-range) |
| Torsion shear | *q = T / 2A* around the closed box | Raymer, Eq. 14.47 |
| Shear strength | Web carries half the shear plus the torsion flow | Torenbeek, Sec. 11.3.3 |
| Shear buckling | Flat web between ribs, simply supported | Raymer, Eq. 14.37 |
| Minimum gauge | The smallest thickness you can build | Your input |

## Fuselage

The shell is a thin cylinder. Bending comes from a uniformly loaded beam held at the wing, *M = n W_f L / 8*,
where *W_f* is the share of takeoff weight on the fuselage. If the project has no fuselage size yet, **Add
fuselage** starts from the configuration's fuselage body, or a small-aircraft placeholder that you should
replace.

| Input | Meaning |
|---|---|
| Length, diameter | Of the equivalent circular shell. |
| Cabin pressure differential | At the relief valve setting; 0 if unpressurized. |
| Pressure factor | On pressure alone; 2.0 is 1.33 (14 CFR 25.365(d)) times the 1.5 factor of safety. |
| Pressure fatigue limit | Optional. Largest hoop stress at one differential that gives the life you need. |
| Add pressure to bending | Optional. Adds the lengthwise pressure stress to flight bending (14 CFR 25.365(a)). |

The plot shows the thickness needed from nose to tail next to the single gauge the shell mass assumes. The
margins are at the section of largest bending.

| Mode | Rule | Source |
|---|---|---|
| Shell bending, ultimate | *ult M / (pi R^2 t)* against ultimate strength | Beam statics, thin-wall section |
| Shell buckling | Same stress against *0.3 E t / R* | Raymer, Eq. 14.33 |
| Hoop, pressure alone | *f dp R / t* against ultimate strength | 14 CFR 25.365(d), 25.303 |
| Hoop fatigue, 1P | *dp R / t* against your limit | Torenbeek, *Advanced Aircraft Design*, Eq. 6.6 |
| Bending plus pressure | *ult (M / (pi R^2) + dp R / 2) / t* against ultimate strength | 14 CFR 25.365(a) |
| Vertical tail | Side load at maneuver speed (needs the vertical tail keys in `[structures]`) | Raymer, Ch. 14 |

## Limits

There are no frames, stringers, cutouts, bulkheads, joints, concentrated masses (engines, gear), aeroelastic
stiffness or damage-tolerance checks yet. The non-optimum factors that cover the rest of the structure are your
inputs in `[structures]`. The same sizing is available from `acd structures`.
