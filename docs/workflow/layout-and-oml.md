# Layout and OML

Once a design is sized, the **layout** step answers: what does this aircraft look like? From the sizing
result (takeoff mass, wing area, installed thrust or power, masses, Mach numbers) `acd-oml` builds wing,
tails, fuselage with compartments, engines and inlets, rotors, landing gear, fuel volume, a mass and
balance table with the wing placed for the static margin, and (for transonic and supersonic designs) an
area-rule check. The same model feeds a set of file exports. The equations and the book each number comes
from are on the theory page, [Layout and outer mold line](../theory/oml.md); a worked example for the
fighter and the airlifter is in [Layout and OML of the fighter and the airlifter](../examples/full/oml.md).

:::{admonition} What is available today
:class: note
{bdg-info}`partial`

| Piece | State |
|---|---|
| Layout engine and STL export (crate `acd-oml`, run through its tests) | in this branch |
| `acd oml` command and the `[oml]` project table | planned: [PR 151](https://github.com/BennyGodwinM/Constraint-Optimization/pull/151) (`claude/oml-cli`) |
| STEP and IGES export | planned: [PR 164](https://github.com/BennyGodwinM/Constraint-Optimization/pull/164) (`claude/oml-step`) |
| SVG three-view drawing and OpenVSP script | planned: [PR 165](https://github.com/BennyGodwinM/Constraint-Optimization/pull/165) (`claude/oml-vsp-svg`) |
| Blended wing body, joined wing and box wing layouts | planned: [PR 183](https://github.com/BennyGodwinM/Constraint-Optimization/pull/183) |

Those pull requests are open; the pages describe their intended behaviour as it is on those branches.
:::

## What goes in, what comes out

**In:** a solved project (`acd oml` solves it first and stops with an error if no feasible design point
exists), plus the optional `[oml]` table of designer overrides ([reference](../reference/oml-table.md)).
Everything not set is chosen from the aircraft-class tables.

**Out:** an airframe model (surfaces, bodies, rotors, gear, mass items, all in metres and kilograms, with $x$
aft from the nose, $y$ to starboard and $z$ up) and a **report**:

* every chosen parameter with its unit and its source (a book table, an equation, or "class table / override"),
* the centre-of-gravity cases and the static margin of each,
* the neutral point, tail volume coefficients and tail arm,
* the fuel volume check, the landing-gear check (nose load, tipback, overturn, tail strike) and the area-rule
  check,
* notes: every rule that fired and every check that failed.

Read the notes first. A design with a failed gear check or an unreachable static margin still produces
geometry, but the note tells you it is not a design to trust.

## The stages

The same sequence is used for every aircraft, whatever the class; see the theory page for each one.

| Stage | Decides | Main sources |
|---|---|---|
| Wing and airfoil | Aspect ratio, thickness, sweep, taper, dihedral, twist, camber | Korn ({cite:t}`torenbeek2013` ch. 10), Mach angle, Raymer Table 4.2 |
| Tail volumes | Horizontal and vertical tail area and arm | Raymer Eqs. 6.28, 6.29 and Table 6.4 |
| Fuselage and compartments | Length, section, radome, cockpit, bays, fuel tank | Raymer Table 6.3 |
| Engines and inlets | Diameter, length, inlet area, propeller diameter | Raymer Eq. 10.23; scaled public engine data (rules of thumb) |
| Rotors, tilt and lift | Rotor radius, positions, hover and cruise axes | Disk loading |
| Landing gear | Wheelbase, track, strut height, tires | Raymer ch. 11 and Table 11.1 |
| Fuel volume | Wing tank and fuselage tank volumes | Raymer ch. 10 |
| Mass, balance, static margin | Wing position, CG range, neutral point | Raymer ch. 16, Roskam, Munk |
| Area rule | Fuselage waisting | Whitcomb, Sears-Haack |

## Running it

With the pending `acd oml` command ([PR 151](https://github.com/BennyGodwinM/Constraint-Optimization/pull/151)):

```console
$ acd oml examples/fighter.toml --out out-oml
$ acd oml examples/tactical_airlifter.toml --out out-oml --formats stl,md --guided
$ acd oml my.toml --out out-oml --class jet_trainer
```

| Flag | Meaning |
|---|---|
| `<project.toml>` | The project to size and lay out. |
| `--out DIR` | Output directory, created if needed (required). |
| `--class C` | Aircraft class as a snake_case id (`jet_fighter`, `ga_twin`, `uav_male`, ...; dashes are accepted). Wins over `[oml] class`. |
| `--formats a,b` | Comma-separated model formats to write; the default is all that are available. Today `stl`, plus the report formats `json` and `md`. An unknown name is an error that lists the available ones. |
| `--guided` | Also print the parameter walkthrough: every parameter, value, unit and source, then the notes. |

The files written: `airframe.stl` and, always, `oml-report.json` and `oml-report.md` (all parameters with
sources, notes, CG cases, stability, fuel, gear and area-rule results). The command prints one summary line
(name, class, takeoff mass, aft-CG static margin) and the path of each file.
Until the command lands, the layout is available as a library (`acd_oml::design`) and through the crate's
tests; the figures in the example page come from there.

## Exports

All exports come from the same airframe model, so they agree with each other and with the report.

| Format | What it is | Notes |
|---|---|---|
| **STL** (binary or ASCII) | One triangle mesh of every part, in millimetres | Available now. Wings, fuselage, nacelles, rotor disks and tires; rotors and gear can be left out. For 3D printing, CFD meshing, visual checks. |
| **SVG three-view** ([PR 165](https://github.com/BennyGodwinM/Constraint-Optimization/pull/165)) | One A3 landscape sheet: top, side and front views at a common scale, optional shaded isometric, hidden gear, rotor disks (a tilt rotor also shows its hover position), CG and neutral point, MAC, compartments, dimensions, title block | Plain SVG with inline attributes, light and dark themes; renders in any browser. |
| **STEP** ([PR 164](https://github.com/BennyGodwinM/Constraint-Optimization/pull/164)) | ISO 10303-21 AP214, one closed `FACETED_BREP` solid per part, millimetres | **Faceted, not smooth**: the triangles of the STL, so CAD sees solids it cannot re-blend. Loaded and checked with OpenCASCADE (solid count, volume and area equal the mesh). |
| **IGES** ([PR 164](https://github.com/BennyGodwinM/Constraint-Optimization/pull/164)) | IGES 5.3, each triangle an Entity 128 degree 1 by 1 patch | A **surface set**, not a solid: patches a CAD system can sew. Use STEP when you need a solid. |
| **OpenVSP script** ([PR 165](https://github.com/BennyGodwinM/Constraint-Optimization/pull/165)) | An AngelScript `.vspscript` that rebuilds one `WING` per surface, one `FUSELAGE` per body, one `PROP` per rotor, then writes the `.vsp3` | {bdg-info}`partial` The API names follow the public OpenVSP scripting documentation, but the script has not been run against OpenVSP. A `.vsp3` file is not written directly; let OpenVSP write it by running the script. Gear, compartments and mass items appear only as comments. |

## Checking the result

1. Open the notes in `oml-report.md`. A failed check is spelled out.
2. Look at **static margin at the forward CG** next to the aft one. A margin of 5 to 15 % at the aft CG
   is typical; a very large margin at the forward CG means a wide CG range (see the airlifter example).
3. Compare the **tail volume coefficients** in the report with the Table 6.4 targets: they are re-computed from
   the final geometry, so a small difference is normal.
4. Check the **fuel** table: the wing tank capacity against the requirement shows how much goes in the fuselage.
5. Use the OpenVSP script, STL or STEP to look at the shape. This is a conceptual first guess; a hand
   check by a designer is part of the method.

:::{admonition} What the layout does not do
:class: warning
It does not feed back into the sizing: weights, drag and the constraint diagram are unchanged by the
geometry it produces. To bring geometry-based drag back, use the
[`[aero_buildup]`](../reference/project-file.md) table and the CFD hook. See the known limits on the
[theory page](../theory/oml.md).
:::
