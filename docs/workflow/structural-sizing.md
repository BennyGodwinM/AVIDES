# Structural sizing

The **Structural sizing** tab (Analyze, with **Advanced** on) sizes the wing box and the fuselage skin of the design point
and shows which failure mode sets each thickness. Pick the view with the **Wing box / Fuselage / Detail checks / Optimize** switch. It is a first-pass sizing for trades, not a stress
analysis: nothing it finds changes the sized aircraft unless you turn on the one switch under
[Optimize](#optimize).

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

## Detail checks

Hand checks of one part under one **ultimate** load that you type in. They need no `[structures]` table or design
point, and nothing here changes the sized aircraft. The starting values are a worked example: replace them with
your part and your handbook allowables. Editing any input adds a `[detail_checks]` table to the project; save to
keep it. Pick the check in the list on the left. The result lists each failure mode with the load the part carries
in it and the margin of safety, strength over (load times factor) minus 1. The lowest margin governs, and a
negative one means the part does not carry the load.

| Check | What it covers | Not covered | Source |
|---|---|---|---|
| Column and crippling | A formed angle in compression: crippling, and the Johnson or Euler column allowable at its length and end fixity, with the column curve | Torsional and inter-rivet buckling, eccentric load | AFFDL-TR-69-42, Table 2-1, Eqs. 2-10, 2-26, 2-28 |
| Fastened joint | One row of equal fasteners: fastener shear, bearing, net tension, shear-out | Load sharing between rows, single-lap bending, pull-through, yield | Statics of the joint; fitting factor from 14 CFR 25.625 |
| Lug and pin | A male lug between two female lugs: shear-bearing, net tension, pin shear and pin bending | Bushings, oblique load, lug yield, redistribution for a weak pin (you get a warning) | AFFDL-TR-69-42, ch. 9, Eqs. 9-1 to 9-7, 9-12, 9-15 |
| Cutout and hole | A central hole in a flat strip under tension: net-section stress and the elastic peak at the hole edge | Reinforcement, framed cutouts, biaxial load, shear | Roark, Table 17.1, case 7a (Heywood's fit agrees) |
| Bonded joint | A double lap: elastic shear along the overlap, average shear, sheet tension, with the shear plot | Plasticity (so the peak margin is a lower bound), peel, single laps, temperature and moisture | Volkersen shear lag (Hart-Smith, NASA CR-112235) |
| Sandwich panel | A strip with equal faces: face wrinkling (honeycomb or foam core), face yield, core shear | Overall buckling, crimping, dimpling, inserts | NASA CR-1457, Eqs. 2.2-5 and 2.2-14 |
| Composite ply | One ply under its in-plane stresses: maximum stress in each direction and Tsai-Hill, with the failure envelope | Laminate analysis, holes, joints, ply drops, free edges, impact | Maximum stress; Tsai-Hill (ESDU 83014, Eq. 9.1) |
| Fatigue | Safe life of a repeated flight from an S-N curve *S*<sub>a</sub> = *A* (2*N*)<sup>b</sup>, with Goodman mean stress and the damage of each load level | Notches (use a curve for your detail), load order | Palmgren-Miner; Goodman (Megson, Eq. 15.4) |
| Crack growth | A through crack in a wide sheet under one stress range: life to the critical crack and the longest inspection interval | Retardation, stiffeners, multiple cracks, changing geometry factor | Linear fracture mechanics with a Walker-type stress-ratio term; 14 CFR 25.571 |

For the lug, *K* and *K*<sub>n</sub> exist only as charts (Figs. 9-2 and 9-4 of the manual), so you read them and
type them in.

### Take a load from the wing box

With the wing box sized (first view), the column, joint, hole, bonded joint and sandwich checks have a **From the wing box** card. Pick a station and
press **Use this load**. It takes the cover load per unit width at ultimate, which is the cap load divided by the
box width (compression in the upper cover, tension in the lower), and fills in the check's load: times the stringer
pitch for the column, times the part's width for the joint and the hole, and as it is for the bonded joint and the
sandwich panel. It is a starting load for a part in the cover, not a stress analysis of that part.

## Optimize

Pick the study in the list on the left.

### Fully stressed or lightest

The classic three-bar truss: two outer bars at 45 degrees and a vertical middle bar, loaded by *P* at 45
degrees below horizontal from one side and then the other. **Resizing** multiplies each area by its stress over
the allowable (the stress-ratio rule), which is how a structure is made *fully stressed*. The study shows that
this does not find the lightest truss: on the design-space plot, resizing runs along the limit of bar 1 past the
green point (the lightest design) toward a truss with no middle bar, 7.2 % heavier. Change the load, allowable,
height, density, starting areas and number of steps. The inputs are not saved and nothing here changes your
aircraft.

### Feed back into sizing

Needs a sized wing box (first view). **Compare** sizes the aircraft both ways, with the statistical wing weight
and with the sized wing box and fuselage shell, and lists wing mass, takeoff mass and wing area side by side.
The switch below sets `use_in_sizing` in `[structures]`, which makes the sized structure the one your aircraft
uses; sizing is slower while it is on.

Read the comparison before you believe it. The sized box counts what you switched on (buckling, torsion) times
your non-optimum factor, so with those off it can come out far too light, and the view warns when it is less
than half the statistical wing. The fuselage shell is added on top of the other fixed weights unless
`fuselage_statistical_fraction` says how much of them it replaces.

## Limits

There are no frames, stringers, cutouts, bulkheads, joints, concentrated masses (engines, gear), aeroelastic
stiffness or damage-tolerance checks yet. The non-optimum factors that cover the rest of the structure are your
inputs in `[structures]`. The same sizing is available from `acd structures`.
