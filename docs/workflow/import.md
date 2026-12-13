# Import an existing model

`acd import` reads a model you already have and writes a starter project from it, so you begin with the geometry
instead of a blank file.

```
acd import my_plane.avl --out my_plane.toml
acd import my_plane.vsp3 --out my_plane.toml
acd import my_plane.xml --out my_plane.toml     # XFLR5 plane exported as XML
acd import model_in_feet.avl --scale 0.3048     # lengths x scale = metres
```

Without `--out` the project is printed to stdout. The import summary and a note for everything that was ignored or
assumed go to stderr and into comments at the top of the project file.

## What you get

* The sizing part (`[aero]`, `[masses]`, mission, constraints, sweep) is copied from the light-aircraft class
  preset (`examples/class_light.toml`). Every value in it is a PLACEHOLDER: an imported geometry says nothing about
  your requirements, so edit them. The file runs as it is.
* `[tools.inputs]`: `aspect_ratio`, `taper`, `sweep_le_deg`, `dihedral_deg`, `htail_volume`, `vtail_volume`,
  `tail_arm_span_frac`, tail aspect ratios, `airfoil_naca` (when the root section is a four-digit NACA) and
  `cg_frac_mac` (when the file gives a CG). The tail volumes are `S_h l_h / (S c)` and `S_v l_v / (S b)` from the
  imported tail areas and the arm from the wing quarter-MAC to the tail quarter-MAC.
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
| AVL `.avl` | Documented | AVL user guide keyword grammar; the geometry written by the AVL tool hook of this program round-trips through the parser (test) |
| OpenVSP `.vsp3` | **Experimental** | documented OpenVSP parameter names; not checked against a file written by OpenVSP |
| XFLR5 plane `.xml` | **Experimental** | the tag names of XFLR5's plane export; not checked against a file written by XFLR5 |

**AVL.** Reads the header (`Sref Cref Bref`, `Xref` as the CG, the Y-symmetry flag), `SURFACE`, `SECTION`
(`Xle Yle Zle Chord`), `NACA`, `AFILE`, `YDUPLICATE`, `SCALE`, `TRANSLATE`. Ignored and listed in the notes: bodies,
`CONTROL`, `DESIGN`, `CLAF`, `CDCL`, `ANGLE`, section `Ainc`, airfoil coordinate sections, `NOWAKE` and the like.
AVL files carry no units: lengths are taken as metres.

**OpenVSP.** Wing geometries are found by parameter name (`Root_Chord`, `Tip_Chord`, `Span`, `Sweep`,
`Sweep_Location`, `Dihedral`, `Sym_Planar_Flag`, `X_Rel_Location`, `X_Rel_Rotation`, `LenUnit`), whatever the nesting.
A wing rotated about 90 degrees about X is a vertical tail. The length unit is applied when the file stores it,
otherwise metres are assumed. Airfoil shapes, fuselages and everything else are ignored. If your file does not
import, send it as a bug report: the parser is written defensively but has not seen a real file.

**XFLR5.** Reads `explane/Plane/wing` entries with `Sections/Section/{y_position, Chord, xOffset, Dihedral,
Left_Side_FoilName}`, the wing `Position`, `Type` (`MAINWING`, `ELEVATOR`, `FIN`) and the plane-level point masses
for the CG. `length_unit_to_meter` is applied. In XFLR5 a section's dihedral applies to the panel outboard of it.
The binary `.xfl` project format is not read: in XFLR5 export the plane as XML first.

## After the import

Run `acd run my_plane.toml` to see the sizing and the stability report, then replace the placeholders. The AVL and
OpenVSP tool hooks ([External tools](../external-tools/index.md)) take their geometry from `[tools.inputs]`, which
the import fills; they rebuild the wing as a single trapezoid, so a multi-panel or twisted imported wing is
simplified.

## In the app

On the Diagram tab's Project panel, **Import model…** (file dialog) or the path box plus **Import** loads the same starter project that `acd import` writes. The status bar says whether the importer is experimental. Sizing values are placeholders: edit them before trusting the result.
