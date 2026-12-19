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
| `rotor` | `kind`, `radius`, `blades`, `axis_hover_deg`, `axis_cruise_deg`, `tilt_deg`, `stowed_in_cruise`, `symmetric` |
| `gear` | `wheel_offset`, `tire_diameter`, `tire_width`, `wheels`, `symmetric` |

Every component also has `origin` (m), `roll_deg` (90 stands a wing up as a fin; other values cant it as a
V-tail), `pitch_deg` (incidence of a wing, thrust-axis pitch of a rotor) and `visible`. Yaw is not modelled.
Axes: x aft from the nose, y to starboard, z up.

When `[configuration]` is present it replaces the geometry of the automatic layout. Masses, fuel volume, gear
checks and the area rule still come from the automatic layout and are marked as such in the report notes.

## Assumptions

* Exposed wing area removes the part inside the centre-line fuselage at the wing root; wetted areas use
  Raymer Eqs. 7.11 and 7.12 for surfaces and the integrated section perimeter for bodies.
* Interference factors in the drag buildup are typical values (1.0 wing and fuselage, 1.05 tails, 1.3
  nacelles, booms and pylons), not computed. Gear and stores are not added to the drag.
* The neutral point comes from the bundled vortex-lattice solver on the lifting surfaces only, so
  fuselage effects on the neutral point are not included.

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
