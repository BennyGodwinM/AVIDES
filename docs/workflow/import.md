# Import an existing model

`acd import` reads a model you already have and writes a starter project from it, so you begin with the geometry
instead of a blank file. It can also write the imported surfaces and bodies as an airframe (`--airframe`) and lays the
imported planform into the project's `[oml]` table, so `acd oml` designs around it.

```
acd import my_plane.avl --out my_plane.toml
acd import my_plane.vsp3 --out my_plane.toml --airframe my_plane.airframe.json
acd import my_plane.xml --out my_plane.toml     # XFLR5 plane exported as XML
acd import model_in_feet.avl --scale 0.3048     # lengths x scale = metres
acd import my_plane.cpacs.xml --out my_plane.toml --airframe my_plane.airframe.json
```

Without `--out` the project is printed to stdout. The import summary and a note for everything that was ignored or
assumed go to stderr and into comments at the top of the project file.

## What you get

* The sizing part (`[aero]`, `[masses]`, mission, constraints, sweep) is copied from the aircraft-class preset that
  fits the planform: transport (wing area 90 m2 or more and 18 degrees of leading-edge sweep or more), fighter or bomber
  (sweep 24 degrees or more with aspect ratio 4.5 or less), trainer, patrol, UAS (aspect ratio 11 or more), otherwise
  light aircraft (`examples/class_light.toml`). The choice is a rule of thumb and the file's header says which class was
  taken; change it with `acd new --class`. The payload is scaled so the sized wing area matches the imported one (or, for a CPACS file with mass items, so the takeoff mass matches theirs), which
  gives a takeoff weight of the right size. Every value in it is a PLACEHOLDER: an imported geometry says nothing about
  your requirements, so edit them. The file runs as it is.
* `[tools.inputs]`: `aspect_ratio`, `taper`, `sweep_le_deg`, `dihedral_deg`, `htail_volume`, `vtail_volume`,
  `tail_arm_span_frac`, tail aspect ratios, `airfoil_naca` (when the root section is a four-digit NACA) and
  `cg_frac_mac` (when the file gives a CG). The tail volumes are `S_h l_h / (S c)` and `S_v l_v / (S b)` from the
  imported tail areas and the arm from the wing quarter-MAC to the tail quarter-MAC.
* `[oml]`: the imported planform as designer overrides for [`acd oml`](layout-and-oml.md): `aspect_ratio`, `taper`,
  `sweep_deg` (quarter chord), `dihedral_deg`, `tc` (mean thickness of the wing airfoils, when known), `twist_deg` (tip
  relative to root, when not zero), `horizontal_tail_volume`, `vertical_tail_volume` and `fuselage_length` (the longest
  body, when the file has one). See [Designing around the imported geometry](#designing-around-the-imported-geometry).
* `[configuration]` (in the app): every imported surface with all of its sections, and every body, as editable
  components of the [Configuration builder](configuration-builder.md), so a multi-section wing keeps its sections
  and the Layout / OML tab, its exports and the builder's analysis use the imported geometry rather than the
  single-trapezoid `[oml]` summary. A CPACS file brings every wing and fuselage it holds, with all their sections and
  any mass items, straight from the file's own airframe (not through the reference-wing summary). Remove the
  configuration in the builder to go back to the automatic layout.
* `[stability]` ([static stability](stability.md)) with the same geometry, the quarter-chord sweep derived from the
  leading-edge sweep, and the tail arm expressed as a fraction of the default fuselage length. The class
  (`ga_single`) is a placeholder: set the class of your aircraft.

Wing, horizontal tail and fin are found from the geometry: the wing is the largest horizontal surface, the fin a
surface with more extent in z than in y, the horizontal tail the largest other horizontal surface that is behind the
wing (a surface ahead of the wing is treated as a canard and ignored, with a note). Taper, sweep and dihedral are
those of the equivalent single trapezoid from root to tip; the area, MAC and aspect ratio are integrated from all
sections.

## Formats and how far they are verified

| Format | Status | Based on |
|---|---|---|
| AVL `.avl` | Documented | AVL user guide keyword grammar; the geometry written by the AVL tool hook of this program round-trips through the parser (test); the header of a real AVL 3.40 output was compared with the reference quantities (test) |
| OpenVSP `.vsp3` | **Experimental** | documented OpenVSP parameter names, and the `.vsp3` written by `acd oml --formats vsp3` (round-trip test on six designs); **not checked against a file written by OpenVSP** |
| XFLR5 plane `.xml` | **Experimental** | the tag names of XFLR5's plane export as remembered; **not checked against a file written by XFLR5** |

All three readers are tested on small files written for this program from the format descriptions (in
`crates/acd-tools/tests/data`), not on third-party models. Report a file that does not import.

**AVL.** Reads the header (`Sref Cref Bref`, `Xref` as the CG, the Y-symmetry flag), `SURFACE`, `SECTION`
(`Xle Yle Zle Chord Ainc`: the incidence is the section twist), `NACA`, `AFILE`, `AIRFOIL` coordinates, `YDUPLICATE`,
`SCALE`, `TRANSLATE`, `ANGLE` (surface incidence) and `BODY` with `BFILE`. An `AFILE` or `AIRFOIL` section gives the
thickness, camber and camber position from its coordinates; a `BFILE` gives the body's diameter along x from its
outline (the vertical extent of the outline, or twice the height of a one-sided profile). Files named in the model are
read from the model's own folder; if one is missing the airfoil is noted and a default thickness used, and a body
without its outline is left out. Ignored and listed in the notes: `CONTROL`, `DESIGN`, `CLAF`, `CDCL`, `NOWAKE` and
the like. AVL files carry no units: lengths are taken as metres. The exact rotation centre of `Ainc` is not modelled.

**OpenVSP.** `Geom` entries of type `Wing` and `Fuselage` are found by parameter name, whatever the nesting
(`<Name Value=".."/>` elements and `<Parm Name=".." Value=".."/>` are both read):

* Wing: per panel `Span` (length in the panel's plane; `ProjectedSpan` is used when present, else `Span cos(dihedral)`),
  `Root_Chord`, `Tip_Chord`, `Sweep` at `Sweep_Location`, `Dihedral`, `Twist` (at the panel's outer section); airfoils
  from the `XSecCurve` elements (`ThickChord`, `Camber`, `CamberLoc`, the four-series shape); `Sym_Planar_Flag`
  (XZ symmetry), `X/Y/Z_Rel_Location`, `Y_Rel_Rotation` (incidence), `X_Rel_Rotation` (about 90 degrees: a vertical
  tail; smaller values are added to the dihedral).
* Fuselage: `Length`, per station `XLocPercent`, `ZLocPercent` and the profile (`Ellipse_Width/Height`,
  `Super_Width/Height/M`, `RoundedRect_Width/Height`, `Circle_Diameter`; a profile without sizes is a point).
* Settings: `LenUnit` is applied (metres if absent); the VSPAERO reference values `Sref`, `bref`, `cref` and `Xcg` are
  used when `RefFlag` is 0 (manual reference).
* Everything else (pods, propellers, other airfoil shapes, subsurfaces) is ignored and noted. The twist of the root
  section and wing sweep measured at a chord fraction other than the leading edge follow the documented meanings
  but are unverified.

**XFLR5.** Reads `explane/Plane/wing` entries with `Sections/Section/{y_position, Chord, xOffset, Dihedral, Twist,
Left_Side_FoilName}`, the wing `Position`, `Tilt_angle` (incidence), `Type` (`MAINWING`, `ELEVATOR`, `FIN`),
`Symetric`, the plane-level point masses for the CG, and the `body` frames (`frame/Position`, `Point` contour points)
for the fuselage. `length_unit_to_meter` is applied. In XFLR5 a section's dihedral applies to the panel outboard of
it. Foil names that are NACA four-digit codes give thickness and camber; others use the default thickness. The
binary `.xfl` project format is not read: in XFLR5 export the plane as XML first. The body frame layout is the
least certain part.

## After the import

Run `acd run my_plane.toml` to see the sizing and the stability report, then replace the placeholders. The AVL and
OpenVSP tool hooks ([External tools](../external-tools/index.md)) take their geometry from `[tools.inputs]`, which
the import fills; they rebuild the wing as a single trapezoid, so a multi-panel or twisted imported wing is
simplified.

## The airframe file

`--airframe FILE` writes an `acd_oml::Airframe` as JSON: the lifting surfaces with their roles (the wing is the largest
horizontal surface, the forward one when two are equal; a horizontal surface behind it is the tail, one ahead a canard;
a vertical surface the fin, further ones winglets), sections (span station, chord, leading-edge offset, out-of-plane
offset, twist, thickness, camber) and incidence, and the bodies (the longest centred one is the fuselage) as
superellipse stations. A mirrored surface holds one half; a surface given across the whole span that is symmetric is
folded to one half; an unsymmetric one stays one piece. There are no masses, rotors or gear. The same type is what
`acd oml` designs, so the file goes through the library's writers (`acd_oml::export`: STL, STEP, IGES, OpenVSP, CPACS
and the rest) and is the geometry the next section refers to. The CPACS importer writes the same file.

## Designing around the imported geometry

The starter project's `[oml]` table carries the imported planform. `acd oml my_plane.toml --out out --class ga_single`
sizes the project (the placeholder sizing, then yours), lays out the airframe with the imported aspect ratio, taper,
quarter-chord sweep, dihedral, twist, thickness, tail volumes and fuselage length in place of the class-table values
(see the [`[oml]` reference](../reference/oml-table.md)), and writes the exports and a report.

What is fixed and what is not: the wing **area** comes from the sizing, not from the import (the imported area is in the
file's comment header), so an imported 16 m2 wing is only reproduced when the sizing also lands on 16 m2; set the
constraints or the wing loading accordingly. The imported sections, airfoils and body shape are not applied by
`acd oml`, which builds a single trapezoid wing from the overrides; compare against the `--airframe` file, or export it
with the library to carry the exact geometry to other tools. Setting the class (`class` in `[oml]` or `--class`) is
left to you.

## In the app

On the Diagram tab's Project panel, **Import model…** (file dialog) or the path box plus **Import** loads the same starter project that `acd import` writes, for AVL, OpenVSP, XFLR5 and CPACS files. The web build has the same **Import model…** button (it reads the file from your device; AVL airfoil files next to the model are not available there). The status bar says whether the importer is experimental. Sizing values are placeholders: edit them before trusting the result.
