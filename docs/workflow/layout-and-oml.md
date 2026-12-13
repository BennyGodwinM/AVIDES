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
| Layout engine (crate `acd-oml`), including the blended wing body, joined wing and box wing layouts | available |
| `acd oml` command and the `[oml]` project table | available |
| STL mesh and the JSON and Markdown reports | written by `acd oml` |
| SVG three-view drawing, STEP, IGES and OpenVSP script | `acd oml --formats svg,step,iges,vspscript` (also in the crate as `acd_oml::export`) |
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

With the `acd oml` command:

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
| `--formats a,b` | Comma-separated model formats to write; the default is all that are available. These are `stl`, `step`, `iges`, `svg`, `vspscript`, `json` and `md`. An unknown name is an error that lists the available ones. |
| `--guided` | Also print the parameter walkthrough: every parameter, value, unit and source, then the notes. |

The files written: `airframe.stl`, `airframe.step`, `airframe.igs`, `three-view.svg`, `airframe.vspscript` (each only if its format is listed; all by default) and, **always**, `oml-report.json` and
`oml-report.md` (all parameters with sources, notes, CG cases, stability, fuel, gear and area-rule results), whatever
`--formats` says. The command prints one summary line (name, class, takeoff mass, aft-CG static margin) and the path
of each file. `acd oml` stops with an error if the project has no feasible design point.

The figures on the example page come from the same library call (`acd_oml::design`) through a test of the
crate, so that the guide can quote them; they match what `acd oml` reports. The exports can also be called from Rust
(for example `acd_oml::export::step::step(&design.airframe, true, true)`).

## Exports

All exports come from the same airframe model, so they agree with each other and with the report.

| Format | What it is | Notes |
|---|---|---|
| **STL** (binary or ASCII) | One triangle mesh of every part, in millimetres | Written by `acd oml --formats stl` (binary, with rotors and gear). Wings, fuselage, nacelles, rotor disks and tires. For 3D printing, CFD meshing, visual checks. |
| **SVG three-view** (library: `export::svg`) | One A3 landscape sheet: top, side and front views at a common scale, optional shaded isometric, hidden gear, rotor disks (a tilt rotor also shows its hover position), CG and neutral point, MAC, compartments, dimensions, title block | Plain SVG with inline attributes, light and dark themes; renders in any browser. |
| **STEP** (library: `export::step`) | ISO 10303-21 AP214, one closed `FACETED_BREP` solid per part, millimetres | **Faceted, not smooth**: the triangles of the STL, so CAD sees solids it cannot re-blend. The crate's tests check the file structure (closed shells, entity counts); it has not been verified here by loading it into a CAD system. |
| **IGES** (library: `export::iges`) | IGES 5.3, each triangle an Entity 128 degree 1 by 1 patch | A **surface set**, not a solid: patches a CAD system can sew. Use STEP when you need a solid. |
| **OpenVSP script** (library: `export::vsp`) | An AngelScript `.vspscript` that rebuilds one `WING` per surface, one `FUSELAGE` per body, one `PROP` per rotor, then writes the `.vsp3` | {bdg-info}`partial` The API names follow the public OpenVSP scripting documentation, but the script has not been run against OpenVSP. A `.vsp3` file is not written directly; let OpenVSP write it by running the script. Gear, compartments and mass items appear only as comments. |

### Propeller blades

By default a propeller or tilt rotor is a flat disk in the meshes. Add `[oml] propeller = "prop.toml"` (path relative to the project file, same format as `acd prop`) and `acd oml` designs that propeller and meshes `blade_count` blades from its stations instead: an airfoil-like lens per station with the station thickness ratio, chord and twist about the quarter-chord line, placed around the rotor axis (also at the tilt angle). Each blade is a closed shell, so STL, STEP and IGES stay valid. If the airframe rotor radius differs from the propeller design, the blades are scaled uniformly (radius, chord, thickness) so the tip lands on the airframe radius, and the report notes say so; the airframe blade count is used. Not modelled: hub, spinner, blade root fillets. The library does no file IO: pass a `blades::BladeSet` (for example from `blade.json`, schema `acd-prop-blade/1`) to `Design::set_propeller`.

### Rotors from rotorcraft data

A project can carry the rotorcraft data of `acd rotor` (the `examples-vtol/*.toml` format) as an `[oml.rotorcraft]` table: `name`, `kind`, `disk_loading`, `[[oml.rotorcraft.rotors]]` groups, `[oml.rotorcraft.wing]`, `[oml.rotorcraft.requirements]` and `[oml.rotorcraft.masses]`. Examples: `examples/oml_rotorcraft_tiltrotor.toml` and `examples/oml_rotorcraft_lift_cruise.toml`. Without the table nothing changes; with it, `acd oml` sizes the rotorcraft (`rotorcraft::size`) and builds the rotors from it instead of the class tables:

| Group `role` | Rotor kind | Geometry |
| --- | --- | --- |
| `lift` | `lift`: fixed, vertical axis | Rows beside the fuselage, ahead of the wing leading edge and behind the trailing edge, so no disc sits over the wing or the body; a boom each side. Odd counts put the extra rotor on the right. |
| `tilt` | `tilting`: hover axis up, cruise axis forward | On a nacelle at the wing tip (more than two: further in, staggered ahead of the wing when the span runs out). The nacelle is 1.3 R long and 0.3 R wide, the **pivot** is on its axis near the nose and the tilt axis is the y axis; a pin 0.45 R long is meshed at the pivot (part `Tilt pivot (...)`). `tilt_range_deg` is the smallest and largest tilt over the conversion corridor of `rotorcraft_ext::tilt_corridor` (0 is hover, 90 is airplane mode). |
| `cruise` | `propeller`: fixed, forward | One at the tail, the others in pairs on the wing trailing edge outboard of the lift rows. |

All lifting rotors (lift and tilt) have the radius `rotor_radius_m` of the rotorcraft sizing; the groups' counts add up to the rotor count. The rotorcraft data has no propeller diameter, so a cruise propeller is 40 % of that radius, and every rotor has 3 blades. Lift rotors are moved away from the wing in 0.25 R steps if they would touch a tilt disc, in hover or in cruise configuration.

The notes in `oml-report.md` and `oml-report.json` report: the counts and radii; the **disk loading** at the rotorcraft gross weight and at the OML takeoff mass, with a CHECK if it differs from the input by more than 5 % or if the two masses differ by more than 10 %; the tilt range; the tip speeds; and the **spacing**: the closest pair of discs in hover and in cruise configuration (a tip gap in metres and in radii, CHECK if negative), the lateral gap from the fuselage side to the nearest lift or tilt disc, and the gap from the lift discs to the wing planform. The airframe takeoff mass still comes from the project's own sizing, so the two masses agree only if the rotorcraft table describes the same aircraft.

## Checking the result

1. Open the notes in `oml-report.md`. A failed check is spelled out.
2. Look at **static margin at the forward CG** next to the aft one. A margin of 5 to 15 % at the aft CG
   is typical; a very large margin at the forward CG means a wide CG range (see the airlifter example).
3. Compare the **tail volume coefficients** in the report with the Table 6.4 targets: they are re-computed from
   the final geometry, so a small difference is normal.
4. Check the **fuel** table: the wing tank capacity against the requirement shows how much goes in the fuselage.
5. Use the STL (or, from Rust, the SVG, STEP or OpenVSP script) to look at the shape. This is a conceptual first guess; a hand
   check by a designer is part of the method.

:::{admonition} What the layout does not do
:class: warning
It does not feed back into the sizing: weights, drag and the constraint diagram are unchanged by the
geometry it produces. To bring geometry-based drag back, use the
[`[aero_buildup]`](../reference/project-file.md) table and the CFD hook. See the known limits on the
[theory page](../theory/oml.md).
:::
