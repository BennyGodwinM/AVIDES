# Configuration builder

The configuration builder is the detailed way to edit an airframe: a list of components (wings, tails,
canards, fuselage, nacelles, pods, booms, rotors, propellers and landing gear), each with its own position,
rotation and shape parameters. The automatic layout in [Layout and OML](layout-and-oml.md) stays the quick
starting point; the builder lets you change any part of it, or build an airframe from nothing.

The built geometry is not a picture. Every number below reads the built airframe:

* the 3-view and the exports (STL, STEP, IGES, OpenVSP, CPACS);
* wetted areas per component and the component drag buildup (`CD0`);
* the vortex-lattice neutral point and static margin;
* tail volume coefficients, the wing reference area, span and mean aerodynamic chord.

## The builder tab

![The configuration builder on a tilt-rotor seeded from the automatic layout](../images/configuration-builder.png)

Open **Configuration builder** in the tab bar. The left column lists the components (tick to hide, **Add** for
the preset menu, **Duplicate**, **Delete**). The centre shows an orbit 3D view (drag to rotate, scroll to zoom,
click a part to select it) above the three-view. The right column edits the selected component and shows the
analysis. See [the tab reference](../reference/ui.md#configuration-builder-tab).

With no configuration yet you can start from the automatic layout (it is copied into editable parts and
reproduces the same geometry), from a small airplane, or empty. **More, Remove the configuration** goes back to
the automatic layout.

## The `[configuration]` table

```toml
[configuration]
name = "My airplane"
ground_z = -1.4

[[configuration.components]]
id = "c-1f0a5c9d2e7b4a11"       # written by the builder
name = "Wing"
type = "wing"
role = "wing"
origin = [2.6, 0.0, -0.45]     # root leading edge, m
root_chord = 1.6
tc = 0.12
camber = 0.02
camber_pos = 0.4
[[configuration.components.segments]]
span = 7.7                     # lateral span of the panel, m
tip_chord = 0.96
sweep_deg = 0.0                # at sweep_loc of the chord
sweep_loc = 0.25
dihedral_deg = 3.0
twist_deg = -2.0               # at the tip, nose up positive
```

Component types:

| `type` | Fields |
| --- | --- |
| `wing` | `role` (`wing`, `canard`, `horizontal_tail`, `vertical_tail`, `v_tail`, `rear_wing`, `winglet`), `symmetric`, `root_chord`, `tc`, `camber`, `camber_pos`, `root_twist_deg`, `segments` (any number) |
| `body` | `role` (`fuselage`, `nacelle`, `boom`, `pylon`, `pod`), `length`, `width`, `height`, `nose_length`, `tail_length`, `nose_end`, `tail_end`, `nose_exp`, `tail_exp`, `section_exp`, `tail_rise`, or explicit `stations` |
| `rotor` | `kind`, `radius`, `blades`, `axis_hover_deg`, `axis_cruise_deg`, `tilt_deg`, `stowed_in_cruise`, `symmetric`, optional `pivot_offset`, `tilt_axis`, `tilt_range_deg` |
| `gear` | `wheel_offset`, `tire_diameter`, `tire_width`, `wheels`, `symmetric` |

Every component also has `origin` (m), `roll_deg` (90 stands a wing up as a fin; other values cant it as a
V-tail), `pitch_deg` (incidence of a wing, thrust-axis pitch of a rotor) and `visible`. Yaw is not modelled.

For a tilting rotor, tick **Tilt pivot and corridor** in the Properties column to edit the pivot offset from the hub, the tilt axis and the tilt range; these keep the conversion-corridor markers and checks.
Axes: x aft from the nose, y to starboard, z up.

When `[configuration]` is present it replaces the geometry of the automatic layout. The report then takes the
wing fuel volume from your wing, checks the gear as you placed it, and moves the allowed CG range with your mass
items (below). The area rule and the fuselage tank still come from the automatic layout and are marked as such in
the report notes.

## Undo, redo, copy and paste

Every edit in the builder can be undone: **Undo** and **Redo** under the component list, or Ctrl+Z and Ctrl+Shift+Z
(Ctrl+Y); on a Mac use Cmd. Edits that follow each other within about half a second (dragging a value, typing) count as one
step, and the history keeps the last 200. **Copy** and **Paste** (Ctrl+C, Ctrl+V) copy the selected component with all its
settings and paste it as a new one with a unique name; Ctrl+D duplicates and Delete removes the selected component. The shortcuts
work when no text box has the keyboard. Loading, importing or syncing a different project starts a new history.
Undo restores the components; a sweep drag or built drag that you applied to the sizing is changed or removed on
its own card.

## Component IDs

Every component has an `id` in the project file (`id = "c-1f0a..."`). It stays the same when you rename or reorder the
component and when you save, so another tool or a review comment can point at a part. A copy (Paste, Duplicate or a
pattern) gets its own ID. Files saved by older versions get IDs when you open the builder, and they are written with
your next edit.

## Attaching components and yaw

Pick a parent under **Attached to** in the Properties column. The position then is an offset in the parent's axes (turned by its roll, pitch and yaw), added to the parent's own position, so a pod, a rotor or a gear leg follows the wing or boom it hangs on. In the file this is `parent = "Wing"` on the component. Attachments can be chained but not looped; a loop or a missing parent is an error on that component. Renaming a parent keeps its children attached, and deleting it leaves them where they were.

Wings and rotors also take a **Yaw** about the vertical axis (`yaw_deg`), which adds to the parent's. A yawed wing is turned as a whole about its root leading edge, which is how an oblique wing is drawn; it appears in the views, the 3D mesh, the STEP/STL/CPACS/OpenVSP exports and the area and volume figures. The vortex-lattice analysis (neutral point, derivatives) cannot model it yet and leaves the surface out with a note. Bodies and gear legs do not yaw.

## Bodies: shaping, stations and cross-sections

A body (fuselage, nacelle, boom, pod) is parametric by default: length, width, height, nose and tail shaping and a **Section shape**. The shape is the superellipse exponent `n` of the cross-section (`|y/a|^n + |z/b|^n = 1`): 1 is a diamond, 2 an ellipse, 4 a rounded box, 8 nearly a box; the menu next to it names these. Press **Edit stations** to turn the shaping into a table of cross-sections, one row per station with its position from the nose, width, height, centre height `z` and shape exponent. Change a number, **+** inserts a station halfway to the next, **−** deletes one (two stay), and **Set all…** gives every station the same shape. Positions must increase; a table that does not is an error and the body is left out until fixed. **Back to parametric** replaces the table by the shaping fields again. The area, volume, wetted area, area-rule distribution, drag buildup and the views all follow the stations.

## The 3D view

Drag to orbit, scroll or pinch to zoom, right-drag or two-finger drag to pan, double-click to reset. Surfaces and
bodies are smooth-shaded; tick **Perspective** for a foreshortened view. Hovering a part names it and a click selects
it. The selected component shows a **move gizmo**: three coloured arrows (x aft, y starboard, z up). Drag an arrow to
move the component's origin along that axis in 1 mm steps; it is the same edit as typing into the x, y, z fields, so
the analyses follow and **Undo** reverses it. The view has no depth buffer (it runs the same on the desktop and the
web), so triangles are sorted far to near and a wing passing through a fuselage can show a seam.

## Blends and wing-body fillets

**Blend to next** on a segment (0 to 100 %) rounds the joint at that panel's tip with the next panel. The leading
edge, chord, dihedral, twist and section shape follow a smooth curve (a quadratic Bezier through the joint, starting
at most halfway along each neighbouring panel), so a winglet or strake joins the wing the way OpenVSP's blending
does instead of with a kink. The rounded wing is what every analysis sees: wetted area and volume, the lattice,
the AVL and CFD decks and the exports all use the smoothed planform. It is not offered on swing wings. In the file:
`blend = 0.5` on the segment.

**Body fillet** on a wing is the radius (m) of the fillet where it meets the fuselage. Raymer (Sec. 7.11) puts a
good fillet at about 10 % of the root chord. It changes the wing-body interference factor Q in the drag buildup
(Raymer Sec. 12: about 1.0 for a high, mid or well-filleted low wing and 1.1 to 1.4 for a plain low wing; the builder
takes 1.25 for a plain low wing and falls linearly to 1.0 at a 10 % fillet). A wing counts as low when its root sits
more than a quarter of the local fuselage height below the fuselage axis. The fillet is not drawn in the 3D view
yet. In the file: `fillet = 0.12` on the wing.

## Airfoils

A wing's section is a NACA 4-digit shape from its thickness and camber until you give it an airfoil. Type a NACA
4- or 5-digit designation (`NACA 2412`, `23012`) in **Airfoil**, or press **File…** and pick the coordinates of any
airfoil as a Selig-style `.dat` file (a name line, then x and y in chord units from the trailing edge over the top
to the leading edge and back along the bottom). **Tip airfoil** is optional; the shape is blended point by point
between root and tip. The 3D view, the STL and smooth STEP exports and the 3-view show the real outline, and each
section's thickness and camber (which the wetted-area and volume analysis uses) follow it. In the file the airfoil is
stored as `airfoil = { name = "...", coords = "<the .dat text>" }` (or just `name`, for a designation).

The **Library** menu next to the airfoil field fills in one of ten bundled coordinate sets from the UIUC Airfoil
Coordinates Database (Clark Y, Eppler 387, SD7037, S1223, MH 32, NACA 64A010, RAE 2822, GOE 795, Wortmann FX 63-137,
NASA NLF(1)-1015), credited to the UIUC Airfoil Coordinates Database and listed in `THIRD_PARTY_NOTICES.md`; the name is stored, and typing one of these names in the field works too. Each segment of a wing
can have its own **Tip airfoil**: stations without one blend between the nearest stations that have, so a wing can run
from a thick root section through a mid-span section to a thin tip. The CPACS export writes the real section
coordinates and the report's airfoil plot draws them.

Limits: the designation field knows 4- and 5-digit sections only (6-series and others come from a file or the library); the vortex-lattice panels are flat, so camber enters as the section's zero-lift angle (thin-airfoil theory on the
camber line, an effective incidence of `-alpha_L0`), which gives the right CL at zero angle of attack and the lift
distribution; the pitching moment about the quarter chord is approximate. Thickness is not seen. The Analysis tab shows
**CL at alpha 0** and **Cm at alpha 0** from this.

## Control surfaces

Under a wing's segments, **Add aileron / flap / elevon** (on a horizontal tail **Add elevator**, on a fin **Add rudder**)
puts a hinged trailing-edge control on it. Each control has a span range (percent of the semi-span from the root), a
chord fraction behind the hinge line and a deflection (trailing edge down positive). It is drawn on the wing in the
3D view, turned about its hinge; an aileron moves the two halves in opposite senses. In the file it is a
`[[configuration.components.controls]]` entry with `kind`, `y0`, `y1`, `chord_frac` and `deflection_deg`.

The **Control surfaces** card in the Analysis tab gives each control's area, the thin-airfoil flap effectiveness `tau`
(Glauert: `1 - (theta - sin theta)/pi`, `theta = acos(2 cf - 1)`) and its effect per radian of deflection: roll power
`Cl` for an aileron (Nelson's strip integral with the Helmbold lift slope), the lift increment for a flap, pitch power
`Cm` for an elevator on the horizontal tail (tail volume coefficient, tail efficiency 0.9) and yaw power `Cn` for a
rudder on the fin. These are first estimates: no viscous loss, flap gap or hinge moments, and leading-edge devices are
not modelled. The wing mesh itself stays whole, so STL and STEP exports do not see the
gaps or the deflection. Flaps, elevators and elevons with a deflection enter the vortex-lattice as an effective
incidence step of `tau * deflection` over their span range (so **CL at alpha 0** and **Cm at alpha 0** move with them);
ailerons and rudders are antisymmetric and the symmetric lattice leaves them out with a note.

## Running AVL on the builder geometry

When the project has a `[configuration]`, the AVL tool (Tools tab, or `acd tools run avl project.toml`) no longer builds
its single-trapezoid wing with sized tails. The deck holds every lifting surface of your airframe with all of its
stations and their dihedral, sweep and twist, the real airfoil of each station (a NACA code, or a coordinate file written
next to the deck for library, file and blended sections) and a `CONTROL` for every hinged control surface (stations are
inserted at its span edges; flaps, elevators and rudders deflect both halves alike, ailerons oppositely). Yawed surfaces
cannot be expressed in AVL and are left out with a note in the result. The result notes say the deck came from the
builder. Projects without a configuration keep the old deck. The deck was run with AVL 3.40 here and its lift-curve slope
agrees with the built-in vortex lattice to a few percent.

### Running SU2 and OpenFOAM on the builder wing

When the project has a configuration, the SU2 and OpenFOAM decks loft the builder's reference wing through its own
sections (real airfoil coordinates, twist, sweep and dihedral, each section ruled to the next) instead of the NACA 00xx
root and tip trapezoid, and take span, area, chords, sweep and thickness ratio from the builder. The reference wing must
be symmetric, with no cant or yaw; otherwise the run stops with a message. Gmsh meshes the lofted wing (checked here);
SU2 and OpenFOAM themselves were not run on it.

## Examples and the command line

Every project in `examples/` ships with a `[configuration]` seeded from its automatic layout, so the
Configuration builder opens with editable parts instead of an empty list (tilt pivots and ranges are kept). To seed
your own project, run `acd oml project.toml --out out --write-configuration`: it appends the table to the
file and leaves a project that already has one alone.

## Assumptions

* Exposed wing area removes the part inside the centre-line fuselage at the wing root; wetted areas
  are the area of the lofted skin (the drawn sections, real airfoils included, from the fuselage side to the tip, plus
  the tip cap) for surfaces and the integrated section perimeter for bodies. Surface volumes are the integral of the
  section area along the span. Both follow the airfoil you choose; the earlier Raymer estimates (Eqs. 7.11, 7.12 and
  0.685 t c²) are no longer used in the builder.
* Interference factors in the drag buildup are typical values (1.0 wing and fuselage, 1.05 tails, 1.3
  nacelles, booms and pylons), not computed. Gear and stores are not added to the drag.
* The neutral point comes from the bundled vortex-lattice solver on the lifting surfaces, moved
  forward by the fuselage's destabilizing moment (Munk's slender-body estimate, the one the automatic
  layout uses). It still leaves out wing-body interference, propeller and inlet effects, so expect it
  to differ a few percent of MAC from the automatic layout's value.

## Stability derivatives and the drag in the sizing

The Analysis tab also shows the lift-curve slope and pitching-moment slope about your reference CG, and the sideslip derivatives Cn beta (weathercock stability) and Cl beta (dihedral effect), all from the vortex-lattice model of the lifting surfaces you built. The **Drag in the sizing** card shows the parasite drag the built geometry gives. **Use in the sizing** writes it to the project's `[aero_buildup]` table, so CD0 and K1 in the constraint analysis and the sizing come from the geometry you drew; the Overview re-solves at once. **Stop using it** removes the table again. The interference factors in the buildup are typical values, not computed.

## Variable-sweep (swing) wings

Tick **Variable sweep** on a wing with two or more segments to make it a swing wing. The panels outboard of the pivot (after *Fixed segments*) swing rigidly about the quarter-chord point of the pivot station, like a wing glove with a swinging outer panel. The drawn segments are the reference geometry. Each **sweep state** has a name, an absolute quarter-chord sweep for the swinging panel (0 to 85 degrees) and, optionally, the Mach number it flies at (used for the drag buildup).

Above the 3D view, **Sweep state** switches which state is shown and analysed; the choice is saved as `sweep_state` in `[configuration]`. A state that folds the panel back over itself is reported as an error. The **Sweep states** card in the Analysis tab compares every state at once: span, aspect ratio, neutral point and static margin about the *fixed* CG (the CG does not move with the wing), and CD0 and K1 at the state's Mach.

**Sweep schedule in the sizing.** *Use the schedule in the sizing* writes the active state's drag buildup as the sizing's CD0 and K1, and adds the other states' extra drag to the sizing constraints that fly in them: the constraint's own Mach picks the state with the nearest Mach, and take-off, landing and stall use the most forward-swept state. The extra drag is the zero-lift difference plus the induced-drag difference at the constraint's CL (`beta W/S / q`). It is stored as `[configuration.sweep_cdr]` so *Stop using it* takes it off again.

Limits: wing weight, the pivot mechanism and trim drag are not modelled, the swung panel blends at the pivot so its area changes by a few percent between states, and the CG shift with sweep is left to you. The *Start from a swing-wing jet* starter has take-off (18°), cruise (40°) and dash (68°) states.

:::{figure} /images/configuration-builder-swing.png
:alt: The Configuration builder showing the swing-wing jet in its dash state with the sweep-state editor
:class: screenshot

The swing-wing starter in its 68-degree dash state, with the sweep states in the Properties column.
:::

Click the schedule button again after the sizing changes (the extra drag depends on the wing loading and the constraint's dynamic pressure); it replaces what it added before.

## Mass items, fuel volume and gear checks

The **Mass items and CG** card in the Analysis tab lists the builder's own mass items (`masses` in
`[configuration]`: name, group, mass and x, y, z in the aircraft axes). **Copy from the automatic layout** gives you
the items the automatic layout placed (propulsion, fuel, payload, structure, gear) to move; **Add item** adds your own.
With items, the Layout / OML report uses their CG: the allowed CG range keeps the width the automatic layout found
and moves rigidly with the CG, so seeding from the automatic layout changes nothing until you move something.
Without items the automatic layout's masses stay where that layout put them and do not follow your parts.

Two more checks now follow your geometry:

* **Fuel volume.** The wing tank capacity is the part of the drawn section between 15 % and 65 % chord, 90 % sealed, from
  the fuselage side to 85 % of the semi-span of your reference wing, 85 % usable (Raymer ch. 10 rule of thumb, the same
  as the automatic layout). Fuel beyond that goes in the fuselage tank, whose capacity still comes from the automatic
  layout; the report says when it does not fit.
* **Landing gear.** The legs you placed are checked with the same clearance table as the automatic gear (nose and
  main load at both CG limits, tip-back, overturn, tail strike, wingtip, nacelle and pod clearance) but are never
  moved or resized: the nose gear is the foremost leg, the main gear the aftmost legs (at least 0.3 m behind). A
  taildragger or a configuration with fewer than two legs at different x keeps the automatic check.

## Patterns

Select a component and open **Pattern** in the component list. *Linear* repeats it `n` times in all (the original counts as the first) at a fixed step in x, y and z. *Circular* turns each copy a further `total angle / n` (a full 360 degrees) or `total angle / (n - 1)` (a partial arc) about the x, y or z axis through a centre point; the copy's own roll, pitch or yaw turns with it, so a ring of lift rotors can be made from one. The copies are ordinary components named "Name 2", "Name 3" and so on, kept on the same parent, and one Undo removes them all. Rotors keep their own thrust axis, so a circular array about x or y does not tilt the thrust direction.

## Drag inputs

The Analysis tab has a **Drag inputs** card for what the geometry cannot say: leakage and protuberance drag (default 3 % of the total), an extra drag area D/q for landing gear, stores and excrescences (added to CD0 as D/q divided by the reference area, flat with Mach), skin roughness (0 = smooth), and the interference factor Q and laminar fraction of each part. A blank edit keeps the computed value (Q 1.25 to 1.0 for a wing from the fillet, 1.05 tails, 1.3 nacelles and pylons, 1.0 fuselage). The values are saved in the project as `[configuration.drag]`, reach CD0 and K1 in the Analysis tab, and are written to `[aero_buildup]` by **Use in the sizing**. A manual form-factor value is not offered yet: the form factor still comes from the book equation for the part's shape.

## Engine inlet

A nacelle or fuselage can carry an **Engine inlet**: capture (highlight), throat and engine-face areas, saved as `inlet = { capture_m2, throat_m2, face_m2 }` on the body. The builder checks the areas: all positive, throat at about 70 to 80 % of the engine face (Raymer, *Aircraft Design: A Conceptual Approach*, ch. 10, external-compression inlets), capture not below the throat, and capture not larger than the body's own section. The lip and diffuser shape are not modelled, and the inlet does not yet change drag, installed thrust or the area rule; it is geometry data and checks only.

## Canopy

A fuselage can carry a **Canopy**: from `start` (measured from the nose) over `length`, the top line rises by up to `height` as a sin² bump while the bottom line stays put (`canopy = { start, length, height }` on the body). Because it is part of the fuselage's cross-sections it changes the area distribution, volume and wetted area, so it reaches the drag build-up and the area-rule check, and it shows in the 3D view and the three-view. It is not a separate drag category, and the bump shape is a simple one, not a measured canopy contour. "Edit stations" bakes the canopy into the station table and clears the canopy setting.

## Planform driver

Span, area and aspect ratio are tied together (AR = span² / area), so a wing can only hold two of them. In a wing's Properties, **Planform driver** lets you choose which two are independent: *span and area*, *span and aspect ratio*, or *area and aspect ratio*. The third is derived and shown but not editable, so a conflict cannot be typed in. Editing an independent number scales every panel's span and chord together (span and chord scale factors that keep the other independent number fixed); taper, and the sweep, dihedral and twist angles, stay as they are. Because the sweep angle is measured at a fixed chord fraction, the c/4 sweep shown in the read-out can move by a fraction of a degree when the chords change relative to the spans. Span is the projected span of the drawn panels (both halves when mirrored); area is the projected planform area.

## Mass from geometry

In **Mass items and CG**, choose an aircraft class and press **Structure from geometry**. The builder adds one item for each wing, tail and fuselage from the built areas, with Raymer's quick weights (*Aircraft Design: A Conceptual Approach*, 6th ed., Table 15.2, "Approximate Empty Weight Buildup"): wings and tails by exposed planform area, the fuselage by wetted area. For fighters these are 44, 20 (horizontal tail), 26 (vertical tail) and 23 kg/m²; for transports and bombers 49, 27, 27 and 24; for general aviation 12, 10, 10 and 7 (the table gives 9, 4, 5.3, 4.8; 10, 5.5, 5.5, 5; and 2.5, 2, 2, 1.4 lb/ft²). Surfaces sit at 40 % of their MAC and the fuselage at 45 % of its length, the table's locations. Canards and rear wings use the wing value, winglets the vertical-tail value. Nacelles, booms, pods, gear and rotors get no item because the table has none for them.

The items are a snapshot: press the button again after changing the geometry or the class and the earlier items made this way are replaced (other items stay). If the list already holds structure items from the automatic layout, remove those first or the weight is counted twice. These are rough class values for an early CG check, not a component weight estimate.
