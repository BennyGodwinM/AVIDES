# External analysis tools

```{toctree}
:maxdepth: 1

../external-tools
plan
```

ACD is built in fidelity tiers. The current tier is closed-form: textbook constraint equations and
parametric weights. Higher tiers keep the same project and the same optimizer but replace parts of the
model with specialised analysis programs:

| Tool | What it adds | Used for | Status |
|---|---|---|---|
| [ASWING](https://web.mit.edu/drela/Public/web/aswing/) | Aeroelastic analysis of flexible high-aspect-ratio wings and whole aircraft | Flutter and divergence speeds of the sized wing (`acd aeroelastics --aswing`); loads, trim | {bdg-info}`partly verified` |
| [DUST](https://www.dust.polimi.it/) | Mid-fidelity aerodynamics (vortex particles, panels, lifting lines) | Drag polars and lift for unconventional layouts | {bdg-warning}`template only` |
| [MBDyn](https://www.mbdyn.org/) | General multibody dynamics | Flexible-aircraft dynamics, control | {bdg-warning}`template only` |
| [MYSTRAN](https://www.mystran.com/) | General-purpose finite-element solver | Airframe structural sizing | {bdg-info}`partly verified` |
| [CalculiX](http://www.calculix.de/) | Finite elements | Detailed structures | {bdg-info}`partly verified` |
| [SU2](https://su2code.github.io/) + [Gmsh](https://gmsh.info/) | CFD (Euler) | CFD drag polar (CD0, k1, CL-alpha) of the sized wing | {bdg-info}`partly verified` |
| [AVL](https://web.mit.edu/drela/Public/web/avl/) | Vortex lattice | Neutral point, static margin, CL-alpha, Cm-alpha, Cn-beta, Cl-beta and damping derivatives of wing and tails | {bdg-success}`verified` |
| [XFOIL](https://web.mit.edu/drela/Public/web/xfoil/) | Panel method with boundary layer | Section CL-max, lift slope, zero-lift angle, minimum drag, moment | {bdg-success}`verified` |
| [OpenVSP](https://openvsp.org/) | Parametric geometry (`vspscript`) | Wetted area per component, Swet/Sref, STEP and STL export of wing, tails and fuselage | {bdg-info}`partly verified` |

The hooks exist: `acd tools detect` finds installed programs, `acd tools run` sizes the project, writes the tool's input
deck and runs it, and the **Tools** tab does the same from the window. What is *verified* differs by tool. For CalculiX and MYSTRAN the app writes a
half-wing beam model and reads the results back (partly verified format). For DUST and MBDyn it writes a **template deck**
with `@@FILL@@` markers: a skeleton you complete and check yourself before running, because those input formats could not be
verified without the programs. Nothing ever runs automatically.
The Windows installer and zip bundle SU2, Gmsh, AVL and XFOIL under `tools\` (the app finds them without configuration; an optional feature in the MSI). AVL and XFOIL are GPL and ship as separate executables built from the unmodified MIT sources (only the X11 window layer is stubbed out, since the app runs them headless), with their licence text and source links in `tools\THIRD-PARTY-AVL-XFOIL.txt`; the app only runs them and is MIT licensed independently. For every other tool, and for non-Windows builds, you install the programs you want and point the app to them (a path in `[tools.<tool>]`, or the Tools tab).
Their licences differ; check each. The commands, settings and limits are in [Using the tools](../external-tools.md).

```{literalinclude} /_generated/short/tools-detect.txt
:language: text
```

See [the plan](plan.md) for the intended design.


## ASWING flutter and divergence deck

`acd tools run aswing project.toml --deck-only out/` writes `wing.asw`: the global blocks (`Name`, `Unit`, `Constant`, `Reference`, `Ground`) and one half-wing `Beam` whose `t x y z`, `t chord alpha Xax`, `t EIcc EInn GJ EA` and `t mg mgcc mgnn` distributions come from the sized wing (planform, box section stiffness with `[tools.inputs]` material, wing weight spread in proportion to chord); ASWING mirrors the half wing about `t = 0`. `wing.commands.txt` suggests a command sequence, commented out. The keywords and variable names are from the ASWING Extended User Manual; the sub-block terminator, axis and stiffness-direction conventions, the full MODE sweep and the eigenvalue file layout are **not** verified (see [Using the tools](../external-tools.md)), so the run needs your `[tools.aswing] commands` and `[[tools.aswing.scan]]` rules (`flutter_speed_ms`, `divergence_speed_ms`, m/s EAS). `acd aeroelastics project.toml --aswing` then runs it (when `aswing` is found) with `{{vd_eas}}` set to VD and compares those speeds with 1.15 x VD next to the closed-form estimate.

## AVL stability and XFOIL section polar

`acd tools run avl project.toml` builds a wing (NACA section, taper, sweep, dihedral), a horizontal tail and a fin sized from the volume coefficients in `[tools.inputs]` (`htail_volume` 0.7, `vtail_volume` 0.05, `tail_arm_span_frac` 0.5, tail aspect ratios and taper), trims to the cruise lift coefficient and reads AVL's stability derivatives: `neutral_point_x_m`, `static_margin` (about `cg_frac_mac`, default 0.25 of the MAC), `cl_alpha_per_rad`, `cm_alpha_per_rad`, `cn_beta_per_rad`, `cl_beta_per_rad`, `cl_p`, `cm_q`, `cn_r`. The model has no fuselage, so the neutral point sits further aft than on the real aircraft; treat the margin as an upper bound.

`acd tools run xfoil project.toml` runs the section (`airfoil_naca = "2412"`, or 00tt from the thickness) viscously at the Reynolds number of the cruise condition over `[tools.airfoil] alpha_start_deg .. alpha_end_deg` and reports `cl_max`, `cl_alpha_per_deg`, `alpha_zero_lift_deg`, `cd_min`, `cm_zero_lift`, `section_l_over_d_max`.

Both are GPL programs from MIT, run as separate executables (nothing is linked). Put `avl` and `xfoil` on PATH or set `[tools.avl] path` and `[tools.xfoil] path`. Both formats were verified by running AVL 3.40 and XFOIL 6.99 built from the MIT sources.

## OpenVSP geometry and wetted area

`acd tools run openvsp project.toml` writes `model.vspscript` (wing from span, chords, leading-edge sweep, dihedral; horizontal tail and fin from the tail volume coefficients in `[tools.inputs]`, the fin rotated 90 degrees about X; a simple fuselage sized from the tail arm) and runs `vspscript -script model.vspscript`. The script calls `ComputeCompGeom`, prints `ACD_WETTED <name> <area>` and `ACD_VOLUME <name> <volume>` lines, writes `model.vsp3` and exports `model.stp` and `model.stl`. Results: `wetted_area_wing_m2`, `wetted_area_htail_m2`, `wetted_area_vtail_m2`, `wetted_area_fuselage_m2`, `wetted_area_total_m2`, `volume_total_m3` and `wetted_area_ratio` (S_wet / S_ref). You can copy `wetted_area_ratio` into `[aero_buildup]` by hand; the sizing does not read it automatically. Add flags with `[tools.openvsp] extra_args`, or replace the generated script with `[tools.openvsp] template` (the usual `{{placeholders}}`).

Honest status: *partly verified*. OpenVSP could not be installed where this hook was written, so the script was checked against the published API documentation (`AddGeom`, `SetParmVal`, `SetDriverGroup`, `Update`, `ComputeCompGeom`, `GetDoubleResults`, `WriteVSPFile`, `ExportFile`) but never executed. A few names come only from public example scripts and are guarded or unconfirmed: `SPAN_WSECT_DRIVER`, `Comp_Name`, `Wet_Vol`, `COMP_GEOM_CSV_TYPE`, the `XForm` and `Sym_Planar_Flag` parameter names. If a name is wrong, `vspscript` reports it in `acd-run.log`; fix it in the template. The VSPAERO sweep is not included because its API names could not be confirmed from the documentation. OpenVSP is open source (NASA Open Source Agreement) and is run only as a separate program. Put `vspscript` on PATH or set `[tools.openvsp] path`.

## SU2 CFD polar

The `su2` tool turns the sizing result into a half wing (taper, sweep and thickness from `[tools.inputs]`, NACA 00xx section, symmetry plane at the root), meshes it with Gmsh into `wing.su2`, runs `SU2_CFD` once per angle in `[tools.cfd] alphas_deg` and reads the last row of each `history_*.csv`. With three or more angles it fits CD = CD0 + k1 CL^2 and reports `cd0_pressure`, `k1`, `cl_alpha_per_deg`, `oswald_e` and, with `add_friction = true`, an estimated skin friction so that `cd0` is a total. Mach number defaults to the model's speed and altitude.

The Windows installer and zip already include SU2 and Gmsh (`tools\su2`, `tools\gmsh`) and the app finds them without configuration. On macOS the app bundle carries both under `AVIDES.app/Contents/Resources/tools/{su2,gmsh}/bin` (the bundled SU2 is the official x86_64 build and runs under Rosetta 2 on Apple silicon), and `/opt/homebrew/bin` and `/usr/local/bin` are searched too (`brew install gmsh`). For your own builds, install them (both are separate programs; SU2 is LGPL and is only ever run as an executable) and point `[tools.su2] path` at `SU2_CFD` and `[tools.su2] helper_path` at `gmsh` (or put both on PATH). If either is missing the run stops with a message naming it.

```toml
[tools.su2]
path = "C:/SU2/bin/SU2_CFD.exe"
helper_path = "C:/gmsh/gmsh.exe"
timeout_s = 3600
[tools.cfd]
alphas_deg = [-2.0, 0.0, 2.0, 4.0]
iterations = 400
chord_elements = 24
# macOS: path = "/opt/homebrew/bin/SU2_CFD", helper_path = "/opt/homebrew/bin/gmsh"
```

Limits: wing only (no fuselage, tail, nacelles), inviscid Euler (no boundary layer, so friction is estimated), and the first version has not been run against a real SU2 build in the project's test environment.

### Using the CFD polar for sizing

After a run, `acd tools run su2` prints an `[aero_cfd]` block (`cd0`, `k1`, `cl_alpha_per_deg`). Paste it into the project file: it replaces `aero.cd0` and `aero.k1` (and wins over `[aero_buildup]`), in the constraint diagram, the Pareto sweep and the OpenMDAO optimizer alike, with the Python engine mirroring it. Lift limits and the takeoff flap drag still come from `[aero]`. With MDO geometry variables the CFD values are scaled from the baseline geometry like any `[aero]` polar, so re-run the CFD after large geometry changes. See `examples/aero_cfd_fighter.toml`.

In the window, the Tools tab does this for you: with **Apply the fitted polar to the project when a run finishes** ticked (the default), pressing Run on SU2 stores the polar in the project when the run ends, and the **CFD drag polar** card in the Editor tab shows and edits it (or removes it again).

### CFD surrogate for the optimizer

One CFD polar describes one wing. When the optimizer changes aspect ratio, sweep or thickness, run

```
acd tools su2-doe project.toml --points 20 --ar 6:12 --sweep 0:30 --tc 0.08:0.14 --out cfd.toml
```

It meshes and solves the polar at 20 Latin-hypercube geometries (minutes to hours in total, one point at a time), fits a quadratic response surface of CD0 and K1 (at least 10 points; the fit error is printed) and writes an `[aero_cfd]` block with `[aero_cfd.surrogate]` to paste into the project. With `[mdo.geometry]` variables the optimizer then reads CD0 and K1 from the surface instead of the analytic scaling, and drops its own wave-drag term because the Euler solution already contains compressibility drag. The ranges must cover the optimizer's bounds: outside them the quadratic extrapolates and should not be trusted. `sweep` is the leading-edge sweep. See `examples/aero_cfd_surrogate_fighter.toml`.
