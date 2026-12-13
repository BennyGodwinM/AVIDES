# Landing gear checks

Add a `[landing_gear]` table (see [project file](../reference/project-file.md)) and the report gains a landing gear section. It is report only and never feeds the sizing. It uses the sized takeoff mass and the most forward and most aft CG of [`[balance]`](balance.md), or stations you give.

## What is computed

1. **Static load split** over the CG range (Raymer Sec. 11.3, Fig. 11.6): maximum main load W Na/B (Eq. 11.1), maximum nose load W Mf/B (Eq. 11.2), minimum nose load W Ma/B (Eq. 11.3) and the added nose load under 10 ft/s2 braking, 10 H W/(g B) (Eq. 11.4). Ma/B must exceed 0.05 and Mf/B stay below 0.20 (0.08 to 0.15 preferred). `far25_margin` adds 7 % and `growth_margin` (0.25 is common) the growth allowance.
2. **Tire sizing** (Raymer Table 11.1): diameter and width A Ww^B in inches for the load on one main wheel in lb, by class; +30 % for rough fields. Nose tires are 60 to 100 % of the main tires (a quarter to a third for a tail wheel). Pick the real tire from a manufacturer catalog: a selected rated load is compared with the design wheel load.
3. **Tip-back** (tricycle): the angle from the main gear to the most aft CG must be at least 15 deg and at least the tail strike angle (Roskam Part II Fig. 9.1a, Part IV Fig. 2.48a; Raymer Sec. 11.3). Above 25 deg the nose is hard to lift. For a taildragger the CG must sit 16 to 25 deg behind the vertical through the mains (Raymer Fig. 11.4).
4. **Tail clearance**: atan(height / distance) from the main wheel to the lowest tail point must exceed the rotation or landing attitude (`rotation_angle_deg`, Raymer 10 to 15 deg, Roskam about 15 deg). With `strut_stroke` it is also shown with the strut fully compressed.
5. **Lateral overturn angle**: tan psi = H/d with d the distance from the CG to the ground line from the nose (tail) wheel to the main wheel, at the most forward CG (tricycle) or most aft CG (taildragger). At most 55 deg on a hard surface, 50 deg on a rough field (Roskam Part IV Fig. 2.48a); Raymer gives 63 deg as the largest value and that is the failure limit here.
6. **Lateral clearance**: the roll angle at which the wingtip touches, above 5 deg (Roskam Part II Fig. 9.1b).
7. **Flotation first look**: the main tire pressure against the maximum for the `surface` (Roskam Part IV Table 2.3). The table does not apply above 10,000 lb per strut; the report says so.

## Limits

Placeholders are marked: `rotation_angle_deg` and the geometry in the example. Not modelled: bicycle and tandem gear, shock-absorber energy sizing, propeller ground clearance, dynamic landing loads, and ACN/PCN (or LCN) pavement loading, whose ESWL charts (Roskam Part IV Fig. 2.12) are not legible in the available text. Heights are static values with tires and struts at static deflection.

Example: `examples/landing_gear_light.toml`. Output: `landing_gear.csv` with the geometry, load split, wheel loads, tires, angles and checks.
