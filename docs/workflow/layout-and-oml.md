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
| SVG three-view drawing, STEP (faceted and smooth), IGES, OpenVSP `.vsp3` and script, CPACS | `acd oml --formats svg,step,step-smooth,iges,vsp3,vspscript,cpacs` (also in the crate as `acd_oml::export`) |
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
* the fuel volume check, the landing-gear check (a `gear_checks` table: nose load, tipback, overturn, tail strike,
  lateral stability and the ground clearance of the propellers, nacelles, wingtips and tail, with limit, margin and
  pass or fail per row, and what the automatic fix changed) and the area-rule check,
* notes: every rule that fired and every check that failed.

Read the notes first. A design with a failed gear check or an unreachable static margin still produces
geometry, but the note tells you it is not a design to trust. Before it gives up on the static margin the design pass
reduces the front surface of a canard or tandem, or stretches the fuselage, and says so in a note. A gear row that no
tricycle placement can pass (a CG range too wide for the fuselage, or a tall gear under a large propeller) is marked
*infeasible* with the numbers behind it, not just failed.

## The stages

The same sequence is used for every aircraft, whatever the class; see the theory page for each one.

| Stage | Decides | Main sources |
|---|---|---|
| Wing and airfoil | Aspect ratio, thickness, sweep, taper, dihedral, twist, camber | Korn ({cite:t}`torenbeek2013` ch. 10), Mach angle, Raymer Table 4.2 |
| Tail volumes | Horizontal and vertical tail area and arm | Raymer Eqs. 6.28, 6.29 and Table 6.4 |
| Fuselage and compartments | Length, section, radome, cockpit, bays, fuel tank | Raymer Table 6.3 |
| Engines and inlets | Diameter, length, inlet area, propeller diameter | Raymer Eq. 10.23; scaled public engine data (rules of thumb) |
| Rotors, tilt and lift | Rotor radius, positions, hover and cruise axes | Disk loading |
| Landing gear | Wheelbase, track, strut height, tires; the clearance check and its automatic fix (strut, track, gear position) | Raymer ch. 11 and Table 11.1; clearance limits are partly rules of thumb |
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
| `--formats a,b` | Comma-separated model formats to write; the default is all that are available. These are `stl`, `step`, `step-smooth`, `iges`, `svg`, `vsp3`, `cpacs`, `vspscript`, `json` and `md`, plus the opt-in `step-united` (not in the default set; see [United STEP](#united-step)). An unknown name is an error that lists the available ones. |
| `--guided` | Also print the parameter walkthrough: every parameter, value, unit and source, then the notes. |

The files written: `airframe.stl`, `airframe.step`, `airframe_smooth.step`, `airframe.igs`, `three-view.svg`, `airframe.vsp3`, `airframe.cpacs.xml`, `airframe.vspscript`, and with `step-united` `airframe_united.step` (each only if its format is listed; all by default) and, **always**, `oml-report.json` and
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
| **SVG three-view** (library: `export::svg`) | One A3 landscape sheet: top, side and front views at a common scale, optional shaded isometric, hidden gear, rotor disks or lofted propeller blades (a tilt rotor also shows its hover position and a pivot marker), CG and neutral point, MAC, compartments, dimensions, title block | Plain SVG with inline attributes, light and dark themes; renders in any browser. |
| **STEP** (library: `export::step`) | ISO 10303-21 AP214, one closed `FACETED_BREP` solid per part, millimetres | **Faceted, not smooth**: the triangles of the STL, so CAD sees solids it cannot re-blend. The crate's tests check the file structure (closed shells, entity counts); it has not been verified here by loading it into a CAD system. |
| **IGES** (library: `export::iges`) | IGES 5.3, each triangle an Entity 128 degree 1 by 1 patch | A **surface set**, not a solid: patches a CAD system can sew. Use STEP when you need a solid. |
| **Smooth STEP** (`--formats step-smooth`, library: `export::step_smooth`) | ISO 10303-21 AP214, one `MANIFOLD_SOLID_BREP` per part on `B_SPLINE_SURFACE_WITH_KNOTS` and analytic (`PLANE`, `CYLINDRICAL_SURFACE`) faces, millimetres | **Smooth**, pure Rust (no CAD kernel). See below for what is lofted and what was checked. |
| **United STEP** (`--formats step-united`, post-process `tools/occ/unite.py`) | The smooth STEP's solids fused by OpenCASCADE, `airframe_united.step` | {bdg-info}`partial` Optional, needs Python with `cadquery-ocp`. Valid on every layout example, with the airframe fused into one solid; the lift+cruise rotor booms are joined to the wing by pylons and fuse with it; gear that hangs clear and rotor disks stay separate; see [United STEP](#united-step). |
| **OpenVSP `.vsp3`** (`--formats vsp3`, library: `export::vsp3`) | OpenVSP 3 XML: one `Wing` per surface, `Fuselage` per body, `Propeller` per rotor, with the parameter values of the script below | {bdg-info}`partial` Well-formed and checked against the model, **not opened in OpenVSP**. See below. |
| **CPACS 3.4** (`--formats cpacs`, library: `export::cpacs`; read back by `import::cpacs` and `acd import`) | DLR's aircraft XML: `header`, `vehicles/aircraft/model` with `reference`, a `wing` per surface (sections, elements with `airfoilUID`, positionings, segments, `symmetry`), a `fuselage` per body (sections, elements with `profileUID`; nacelles, booms and pods are fuselages), `profiles` (NACA outlines as `pointList`, superellipse rings), and an `acd` block under `toolspecific` for roles, rotors, gear and masses | {bdg-info}`partial` Well-formed, uIDs unique, every reference resolves, and the geometry round-trips through the importer (span, area, chord, twist, fuselage length and sections). **Not validated against the CPACS XSD and not loaded in TiGL or TiXI**: the DLR repositories could not be fetched from the build container and TiGL has no pip package. Rotors, gear and engines are not written as CPACS engine or landing-gear elements. See below. |
| **OpenVSP script** (library: `export::vsp`) | An AngelScript `.vspscript` that rebuilds one `WING` per surface, one `FUSELAGE` per body, one `PROP` per rotor (with the blade chord, twist and thickness curves when blades are given), then writes the `.vsp3` | {bdg-info}`partial` The API names follow the public OpenVSP scripting documentation, but the script has not been run against OpenVSP (an install of the OpenVSP Python package was tried and no package exists on the package index here, so nothing in the script or the `.vsp3` has been verified). Gear, compartments and mass items appear only as comments. The `SetPCurve` blade calls and their constant names (`PROP_CHORD`, `PROP_TWIST`, `PROP_THICKNESS`) are likewise unverified. |

### What each export says about itself

Units, axes (x aft, y to starboard, z up), the origin (the model datum, x = 0 at the nose, y = 0 on the centre line),
the project name, the run ID and the AVIDES version go into the STEP header (with the project's marking), the STL
header (version, run ID, units and axes) and the bottom of the three-view (with the marking top and bottom). A JSON
companion lists the same for every format, with the files written: `<name>-oml.export.json` from the tab and
`oml-export.json` from `acd oml`.

### Geometry check

Before you export, the Export card says whether every part of the STL and STEP mesh is a closed solid with outward
normals, no zero-area faces and no faces cutting through each other, and names the parts that are not. `acd oml`
prints the same result, and the JSON companion records it. Each part is checked on its own, so a wing running into the
fuselage is expected and not reported. Faces lying in the same plane are not tested against each other, and the smooth
STEP surfaces and the other formats are not checked.

### Smooth STEP

`airframe_smooth.step` is the CAD route when the faceted STEP is not enough: the same airframe as real surfaces,
so a CAD system sees faces it can offset, blend, section and mesh at any density.

- **Wings, fins, tails, propeller blades**: the airfoil sections (NACA outlines, 24 points per side) are interpolated by cubic
  splines, upper and lower side, with a common tangent at the leading edge, and lofted between the sections of the surface.
  The span direction is ruled (straight between sections) because planforms have real kinks at section breaks; a segment
  gets extra stations where thickness (quadratic in span when t/c varies linearly) or twist would sag from the design
  surface by more than 0.2 mm. Root and tip are planar caps. A symmetric surface is one solid from tip to tip; a canted
  (V-tail) surface is two solids.
- **Fuselage, nacelles, booms**: each superellipse section is four spline quadrants with the exact axis tangents, so the
  ring is G1, and the sections are lofted along x by a monotone cubic blend (a section never overshoots its neighbours). Four
  faces run the full length; the ends are planar caps (a pointed nose or tail closes with a 0.1 mm cap, as in the mesh).
- **Rotor disks and tires** are exact cylinders. A propeller or tilt rotor with `[oml] propeller` gets one lofted solid per blade.
- Every part is a closed shell: each edge is shared by exactly two faces with opposite senses. Parts are separate solids
  (not boolean-united, see [United STEP](#united-step) for the optional fuse): wing, fuselage and the rest overlap where they meet, as in the STL.

The OpenCASCADE check is `python3 -I tools/occ/occ_check.py airframe_smooth.step` after `pip install cadquery-ocp`.

Checked here: the structure (entity references, edge sharing, loop closure, knot vectors; crate tests), and loading in
**OpenCASCADE 8.0 (`cadquery-ocp`) with `STEPControl_Reader`**: every solid read back, `BRepCheck_Analyzer` valid for each
solid and for the whole shape, positive volumes, faces typed B-spline, plane or cylinder (no triangulated faces), maximum
edge tolerance below 0.0005 mm, bounding box identical to the STL, total volume within about 1.5 % of the STL (the mesh
is inscribed), and the STL vertices lie within 0.25 mm of the STEP surfaces (fighter example). Tested on the trainer,
fighter, tiltrotor, box-wing and twin-boom examples, with and without blades, and with a canted tail. **Not checked**: other
CAD systems (SolidWorks, CATIA, Fusion, FreeCAD's own importer), G1 continuity across the nose and quadrant seams as seen by a
CAD kernel (it is constructed, not measured), and boolean operations inside the Rust crate (there are none; see below for the OpenCASCADE post-process).

### United STEP

`acd oml --formats step-united` writes the smooth STEP (as `airframe_smooth.step`, or temporarily if that format was
not asked for) and then runs `tools/occ/unite.py`, which reads the solids with OpenCASCADE and fuses them. There is no
boolean in Rust; the step needs Python 3.10+ with `pip install cadquery-ocp`. Python is found like for the other tools
(`ACD_PYTHON`, a bundled runtime, then `python3`); the script is found through `ACD_OCC_TOOLS` (the `tools/occ` folder),
next to the executable, or in the checkout. If Python, OCP or the script is missing, the command prints
`step-united skipped: <reason>` and still writes everything else. The format is not in the default set, so a plain
`acd oml` never needs Python.

How the fuse works, and why it is not one big `BRepAlgoAPI_Fuse`:

- The airframe solids (wings, fuselage, nacelles, tails, pods, gear) are fused **one at a time, largest first**, each
  into the group it touches. A result is accepted only if it is a single valid solid (`BRepCheck_Analyzer`) **and no
  material was lost**: the volume must equal the first operand plus what a cut of the second by the first leaves (or the
  mirror identity). Without that check OpenCASCADE can return a valid solid that silently lacks half a wing.
- A fuse that fails the checks is retried with a fuzzy value of 0.01, 0.05, 0.2, 0.5 and 1 mm, with the operands
  swapped, and with a `ShapeFix` pass; if the whole sequence fails, the whole fuse is repeated in another order (smallest
  first, largest last). A solid that no attempt can join stays separate, and the script reports it.
- **Rotor disks, props and blades are never fused.** A rotor disk is a virtual actuator disk (a 1 % thick cylinder that
  marks the swept area, not material) and a blade rotates; fusing either into a nacelle or the wing would cut material out
  of the airframe that is not there. They are written as separate solids in the same file.
- Landing gear is fused when it touches the airframe (the blended wing body's main gear does) and otherwise stays a
  separate solid: the wheels hang below the fuselage in the model. The rotor booms of the lift+cruise layouts used to hang about
  170 mm above the wing with nothing between them; the OML now adds pylons (see below), so the booms fuse with the wing.
- **Pylons** (`BodyRole::Pylon`, `Pylon (right) 1` and so on): short streamlined struts, smooth-section bodies like the
  nacelles, from the wing mean plane (inside the wing) up to the boom axis, in the 18 to 82 % chord band of the wing at the
  boom's span station. Every boom gets at least two; one more per 2.5 rotor radii of boom length, up to five and as many
  as fit without touching. A boom whose rotors are all ahead of or all behind the wing is lengthened to cover the pylons.
  Inboard booms (axis inside 55 % of the semi-span) get a horizontal `Pylon brace` to the fuselage side when the fuselage
  reaches the boom height and the brace is clear of the wing. The struts stay out of the lift discs (the discs are ahead
  of and behind the wing, and the struts end below the disc plane); `tests/rotors.rs` checks it. Pylons are in the Airframe,
  mesh, SVG, STEP, smooth STEP and the report notes. The fuse takes the booms last (see `tools/occ/unite.py`); the
  rotorcraft lift+cruise example (`oml_rotorcraft_lift_cruise`) needs about five minutes in OpenCASCADE.

Cause of the earlier tilt-rotor failure: the wing and the fuselage. A plain fuse of the two finds no intersection at the
default tolerance (the cause inside OpenCASCADE was not pinned down further), so the result is
the wing cut into two pieces next to the fuselage, or a valid solid with part of the wing missing; further fuses on top
of that gave the extra and negative-volume solids. It is not the rotor disks, the pivot or the nacelles. A fuzzy value
of 0.01 mm joins them, and cutting the rotor disks out of the fuse removes the thin-cylinder contacts altogether.

Results on every layout example (OpenCASCADE 8.0, `BRepCheck_Analyzer` on each solid written, all volumes positive):

| Example | Solids in | Solids out | Valid | Fused into the airframe solid | Separate solids |
| --- | ---: | ---: | --- | --- | --- |
| fighter, turboprop trainer (`class_trainer`) | 9 | 4 | yes | wing, fuselage, canopy, chin inlet, tails | 3 gear units |
| `layout_canard` | 9 | 4 | yes | canard, wing, fuselage, canopy, inlet, fin | 3 gear units |
| `layout_tandem` | 9 | 4 | yes | both wings, fuselage, canopy, inlet, fin | 3 gear units |
| `layout_flying_wing` | 9 | 4 | yes | wing, fuselage, canopy, inlet, 2 fins | 3 gear units |
| `layout_joined_wing` | 9 | 4 | yes | both wings, fuselage, canopy, inlet, fin | 3 gear units |
| `layout_box_wing` | 10 | 4 | yes | both wings, 2 tip connectors, fuselage, canopy, inlet | 3 gear units |
| `layout_twin_boom` | 12 | 4 | yes | wing, fuselage, 2 booms, 2 fins, tail, canopy, inlet | 3 gear units |
| `layout_vstol_vectored` | 9 | 4 | yes | wing, fuselage, tails, canopy, inlet | 3 gear units |
| `layout_blended_wing_body` | 9 | 2 | yes | wing, fuselage, 2 fins, 2 nacelles, main gear | nose gear |
| `layout_stol` | 11 | 5 | yes | wing, fuselage, tails, 2 nacelles, nose gear | 2 main gear, 2 propellers |
| `layout_vtol_tiltrotor` (was 11 in, 13 out, invalid) | 11 | 6 | yes | wing, fuselage, tails, 2 nacelles | 3 gear units, 2 rotor disks |
| `oml_rotorcraft_tiltrotor` | 11 | 6 | yes | wing, fuselage, tails, 2 nacelles | 3 gear units, 2 rotor disks |
| `layout_vtol_lift_plus_cruise` | 21 | 9 | yes | wing, fuselage, tails, 2 nacelles, nose gear, 2 booms, 4 pylons | 2 main gear, 4 lift rotors, 2 propellers |
| `oml_rotorcraft_lift_cruise` | 28 | 13 | yes | wing, fuselage, tails, 2 nacelles, 2 booms, 8 pylons | 3 gear units, 8 lift rotors, 1 cruise propeller |

The airframe is one solid on every layout; what stays separate is only gear that hangs clear of the fuselage, rotor
rotor disks and other rotating parts. The command warns (and `unite.py` exits 2) if a wing, fuselage, nacelle, tail
or pod could not be joined, or any solid is invalid. Use the separate-solid `airframe_smooth.step` if you need every
part untouched.

### CPACS

`airframe.cpacs.xml` is a CPACS 3.4 file for exchange with CPACS-based MDO tools. Each lifting surface is a `wing`
(`symmetry="x-z-plane"` when mirrored; translation is the root leading edge, rotation x the cant, or 90 degrees for a
fin) with one section and element per planform station: the element's scaling is the chord, its rotation y the twist
plus incidence about the leading edge (with the translation that reproduces the quarter-chord pivot the OML uses), and
its `airfoilUID` a NACA 4-digit outline in `wingAirfoils`. `positionings` give each section's `length`, `sweepAngle` and
`dihedralAngle` from the previous one: with the offset `(dx, dy, dz)`, `dihedralAngle = atan2(dz, dy)` and
`sweepAngle = atan2(dx, hypot(dy, dz))`. This is the convention both the writer and the reader use; TiGL's own
positioning convention was not checked. Bodies are `fuselage` elements with unit superellipse profiles scaled by width
and height, positioned along x. `reference` holds the main wing area, MAC and quarter-MAC point.

`acd import file.cpacs.xml` (or `acd_oml::import::cpacs::airframe`) reads wings and fuselages back; airfoils are reduced
to thickness, camber and camber position, fuselage profiles to width, height and a superellipse exponent. Files
written here return their surface and body roles, incidence, rotors, gear and masses from the `toolspecific/acd` block;
for other files the roles are guessed (largest horizontal surface is the wing). Wing scaling, element rotations other
than y, `parentUID`, component segments, control surfaces, engines and the schema's own mass and landing-gear data
are not read.

### OpenVSP `.vsp3`

`airframe.vsp3` is written directly so OpenVSP opens it without running the script. Each wing panel carries `Span`,
`Root_Chord`, `Tip_Chord`, `Sweep`, `Sweep_Location`, `Dihedral`, `Twist` and the derived `Area`, `Aspect` and `Taper`
(so any driver group reproduces the same panel), each section a NACA 4-series `XSecCurve` (`ThickChord`, `Camber`,
`CamberLoc`), and fuselages the section stations (`XLocPercent`, `ZLocPercent`) with ellipse or super-ellipse curves.
Parameters are elements named after the OpenVSP parameter with `Value`, `Type="Parm"` and a unique 10-letter `ID`.

**What was validated**: the file is well-formed XML, the ids are unique, the geometry counts, spans, chords, lengths and
section counts match the model (crate tests), and the acd importer (`acd import`) reads the wing back. **What was not**:
OpenVSP is not available in the build environment (no package, no wheel), so the file has never been opened in OpenVSP. The
element nesting, version stamp (`3` / `9`) and the written-out names for the airfoil shape and driver choice are from the
public documentation and sample files as far as known, and OpenVSP stores more per-parameter data (limits, units,
display and mesh settings) that is omitted and left at its defaults. If OpenVSP rejects or misreads the file, use the
`.vspscript`, which goes through the documented scripting API and lets OpenVSP write the `.vsp3` itself, and report the
difference.

### Propeller blades

By default a propeller or tilt rotor is a flat disk in the meshes. Add `[oml] propeller = "prop.toml"` (path relative to the project file, same format as `acd prop`) and `acd oml` designs that propeller and meshes `blade_count` blades from its stations instead: an airfoil-like lens per station with the station thickness ratio, chord and twist about the quarter-chord line, placed around the rotor axis (also at the tilt angle). Each blade is a closed shell, so STL, STEP, smooth STEP (lofted blade solids) and IGES stay valid. If the airframe rotor radius differs from the propeller design, the blades are scaled uniformly (radius, chord, thickness) so the tip lands on the airframe radius, and the report notes say so; the airframe blade count is used. The same blades appear in every other output when the project path is known:

- **3-view SVG**: each blade as a planform polygon (leading and trailing edge from the station chords, twist foreshortened by the view) inside a dashed swept-disc edge, in the top, side and front views and in the isometric. Where the rotor axis lies in the view plane the blades collapse to a line and the dashed disc edge shows the swept area. A tilt rotor with a pivot (rotorcraft data) gets a small circle-and-cross pivot marker in every view.
- **Layout / OML tab**: the tab reads the `[oml] propeller` file relative to the folder of the loaded or saved project, on its background thread, and draws the blades like the SVG (blade planforms, swept-disc edge, pivot marker); the legend reads "rotor blades / swept disc". A new or example project has no folder, so it keeps the discs and a note says to save the project; a missing or invalid propeller file also keeps the discs and the note gives the error. In the browser build the file cannot be read, so discs remain.
- **OpenVSP script**: each propeller and tilt-rotor `PROP` also gets `SetPCurve` calls with the blade chord (c/R), twist (degrees) and thickness (t/c) against r/R, and the station table and tilt pivot as comments. The `.vsp3` carries the same table and pivot as XML comments, not as OpenVSP curve elements. Neither has been run against OpenVSP.

Not modelled: hub, spinner, blade root fillets. The library does no file IO: pass a `blades::BladeSet` (for example from `blade.json`, schema `acd-prop-blade/1`) to `Design::set_propeller`.

### Rotors from rotorcraft data

A project can carry the rotorcraft data of `acd rotor` (the `examples-vtol/*.toml` format) as an `[oml.rotorcraft]` table: `name`, `kind`, `disk_loading`, `[[oml.rotorcraft.rotors]]` groups, `[oml.rotorcraft.wing]`, `[oml.rotorcraft.requirements]` and `[oml.rotorcraft.masses]`. Examples: `examples/oml_rotorcraft_tiltrotor.toml` and `examples/oml_rotorcraft_lift_cruise.toml`. Without the table nothing changes; with it, `acd oml` sizes the rotorcraft (`rotorcraft::size`) and builds the rotors from it instead of the class tables:

| Group `role` | Rotor kind | Geometry |
| --- | --- | --- |
| `lift` | `lift`: fixed, vertical axis | Rows beside the fuselage, ahead of the wing leading edge and behind the trailing edge, so no disc sits over the wing or the body; a boom each side. Odd counts put the extra rotor on the right. |
| `tilt` | `tilting`: hover axis up, cruise axis forward | On a nacelle at the wing tip (more than two: further in, staggered ahead of the wing when the span runs out). The nacelle is 1.3 R long and 0.3 R wide, the **pivot** is on its axis near the nose and the tilt axis is the y axis; a pin 0.45 R long is meshed at the pivot (part `Tilt pivot (...)`). `tilt_range_deg` is the smallest and largest tilt over the conversion corridor of `rotorcraft_ext::tilt_corridor` (0 is hover, 90 is airplane mode). |
| `cruise` | `propeller`: fixed, forward | By default one at the tail, the others in pairs on the wing trailing edge outboard of the lift rows; see `mount` below. |

Optional keys of each `[[oml.rotorcraft.rotors]]` group (and of `[[rotors]]` in `examples-vtol/*.toml`); all default to the old behaviour:

| Key | Default | Meaning |
| --- | --- | --- |
| `radius_m` | none | Radius of every rotor in the group (m). Without it, lift and tilt groups share the radius the project disk loading leaves over (the total disk area `W / disk_loading` is unchanged, so is the hover power). A fixed radius that uses up the whole disk area is an error. For a cruise group it is the propeller radius. |
| `blades` | 3 | Blades per rotor, 2 to 12. |
| `mount` | `auto` | `wingtip`, `boom`, `tail`, `nose` or `auto`. Lift: `auto`/`boom` rows beside the fuselage, `wingtip` the rows at the wing tip. Tilt: wing-tip nacelles (`auto`/`wingtip`). Cruise: `tail` or `nose` put the whole group in a row on the fuselage, `wingtip` pairs at the wing tip, `boom` one pusher at the aft end of each lift boom (needs lift rotors), `auto` the odd one at the tail and pairs on the trailing edge. A mount that does not fit the role is ignored and a note says so. |
| `stowed_in_cruise` | false | Lift groups only: the rotors are stopped in cruise. They are drawn as a bar along the flow (a dashed disc shows the hover disc in the SVG) and are left out of the cruise overlap check; the hover check still applies. Needs a `[wing]`. |

`rotorcraft::size` returns the radius, disk area and blade count of every group (`VtolSolution::groups`); `rotor_radius_m` and `disk_area_m2` stay as the totals and the equal-radius value. The counts of the groups add up to the rotor count, and lift rotors are moved away from the wing in 0.25 R steps if they would touch a tilt disc, in hover or in cruise configuration.

**Cruise propeller radius.** The rotorcraft data has no propeller diameter. For a cruise group without `radius_m` the OML takes the cruise shaft power of the rotorcraft sizing (`cruise_power_w`), divides it by the number of propellers (cruise rotors and tilt rotors), and uses Raymer Eq. 10.23 (metric), `D = K_p P^0.25` with P in kW per propeller and `K_p` 0.56, 0.52 or 0.49 for 2, 3 or 4 or more blades, the same rule the class propellers use. This is a **rule of thumb** fitted to existing propellers: it does not check tip speed, noise or the disk loading of the propeller. If there is no cruise power the radius is the old fixed 40 % of the lifting rotor radius, and the note says which rule was used. Set `radius_m` to override it.

The notes in `oml-report.md` and `oml-report.json` report: the counts and, per group, the radius and how it was found, the blade count and the mount; the **disk loading** at the rotorcraft gross weight and at the OML takeoff mass, with a CHECK if it differs from the input by more than 5 % or if the two masses differ by more than 10 %; the tilt range; the tip speeds; and the **spacing**: the closest pair of discs in hover and in cruise configuration (a tip gap in metres and in radii, CHECK if negative), the lateral gap from the fuselage side to the nearest lift or tilt disc, and the gap from the lift discs to the wing planform. The airframe takeoff mass still comes from the project's own sizing, so the two masses agree only if the rotorcraft table describes the same aircraft. In the two example projects the rotorcraft `payload` is the mass-closure payload that makes the rotorcraft gross mass equal to the OML takeoff mass (about 3880 kg and 5370 kg); it is not the payload of the project.

## Checking the result

1. Open the notes in `oml-report.md`. A failed check is spelled out.
2. Look at **static margin at the forward CG** next to the aft one. A margin of 5 to 15 % at the aft CG
   is typical; a very large margin at the forward CG means a wide CG range (see the airlifter example).
3. Compare the **tail volume coefficients** in the report with the Table 6.4 targets: they are re-computed from
   the final geometry, so a small difference is normal.
4. Check the **fuel** table: the wing tank capacity against the requirement shows how much goes in the fuselage.
5. Use the STL, SVG, or the smooth STEP and `.vsp3` in a CAD tool to look at the shape. This is a conceptual first guess; a hand
   check by a designer is part of the method.

:::{admonition} What the layout does not do
:class: warning
It does not feed back into the sizing: weights, drag and the constraint diagram are unchanged by the
geometry it produces. To bring geometry-based drag back, use the
[`[aero_buildup]`](../reference/project-file.md) table and the CFD hook. See the known limits on the
[theory page](../theory/oml.md).
:::
