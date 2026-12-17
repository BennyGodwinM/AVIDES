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
| [OpenFOAM](https://www.openfoam.com/) (ESI) + [Gmsh](https://gmsh.info/) | CFD (steady RANS, `simpleFoam`, k-omega SST); GPL-3, run as a separate program | Screening CFD drag polar (CD0, k1, CL-alpha) of the sized wing, same `[aero_cfd]` block as SU2 | {bdg-info}`partly verified` |
| [AVL](https://web.mit.edu/drela/Public/web/avl/) | Vortex lattice | Neutral point, static margin, CL-alpha, Cm-alpha, Cn-beta, Cl-beta and damping derivatives of wing and tails | {bdg-success}`verified` |
| [XFOIL](https://web.mit.edu/drela/Public/web/xfoil/) | Panel method with boundary layer | Section CL-max, lift slope, zero-lift angle, minimum drag, moment | {bdg-success}`verified` |
| [OpenVSP](https://openvsp.org/) | Parametric geometry (`vspscript`) | Wetted area per component, Swet/Sref, STEP and STL export of wing, tails and fuselage | {bdg-info}`partly verified` |
| [NASA Aviary](https://github.com/OpenMDAO/Aviary) | Mission and weight analysis (OpenMDAO/Dymos), Apache-2.0 | Cross-check of gross weight, empty weight, fuel burn and block time of a jet design, and of a turboprop design on Aviary's shipped turboprop freighter (`acd tools run aviary`) | {bdg-info}`partly verified` |
| [RCAIDE](https://github.com/leadsgroup/RCAIDE_LEADS) (formerly SUAVE) | Conceptual-design framework with FLOPS weight buildups, a vortex-lattice aerodynamic surrogate and a segment-based mission solver (Python, **AGPL-3.0**; SUAVE was MIT) | Cross-check of empty weight, fuel burn, range, cruise L/D and block time of a jet design (`acd tools run rcaide`) | {bdg-info}`partly verified` |
| [pyNastran](https://github.com/SteveDoyle2/pyNastran) | Nastran deck reader and writer (Python, BSD-3-Clause) | Independent check of the deck AVIDES writes for MYSTRAN, and a normalised re-write (`acd tools run pynastran`) | {bdg-info}`partly verified` |
| [Code_Aster](https://www.code-aster.org/) | General-purpose finite-element solver (GPL-3.0-or-later) | Template command file for the half-wing beam only; you complete and run it | {bdg-warning}`template only` |
| [CCBlade](https://github.com/WISDEM/WISDEM) (in `wisdem`) | Blade-element-momentum code (Ning 2014), Apache-2.0 | Independent check of the AVIDES propeller: thrust, torque, power, Ct, Cp, efficiency at each operating point (`acd tools run ccblade`) | {bdg-info}`partly verified` |
| [TiGL](https://github.com/DLR-SC/tigl) and [TiXI](https://github.com/DLR-SC/tixi) | DLR's CPACS geometry kernel (OpenCASCADE lofting) and XML reader, both Apache-2.0 | Exact STEP and IGES of the airframe AVIDES exports as CPACS, plus planform area, span, wetted area and volume compared with AVIDES (`acd tools run tigl`) | {bdg-info}`partly verified` |
| [CadQuery](https://github.com/CadQuery/cadquery) on OpenCASCADE | Python CAD scripting library (Apache-2.0) on the OpenCASCADE kernel (LGPL-2.1 with exception) | The airframe as proper B-rep solids (lofted wing, tails, fuselage, one fused solid) exported as STEP and STL, with volumes, surface areas, span and bounding box compared with AVIDES and TiGL (`acd tools run cadquery`) | {bdg-info}`partly verified` |
| [FLOWUnsteady](https://github.com/byuflowlab/FLOWUnsteady) | Julia package (MIT, version 3.4.0): unsteady vortex-lattice wing and rotor model with a vortex-particle wake | Rotor-on-wing interaction of tiltrotors and eVTOL: a Julia script skeleton you complete (`acd tools run flowunsteady --deck-only DIR`) | {bdg-warning}`template only` |
| [QBlade](https://qblade.org/) | Rotor design program with its own GUI, GPL | Detection only; AVIDES writes no input for it and never runs it | {bdg-warning}`detect only` |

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

## OpenFOAM RANS polar (screening)

The `openfoam` tool is a second CFD route next to SU2 Euler and feeds the same `[aero_cfd]` polar. It builds the same half wing as the SU2 tool (same Gmsh script, symmetry plane at the root, same `[tools.cfd]` options), meshes it with Gmsh to `wing.msh` (Gmsh 2.2 format), and then for each angle in `[tools.cfd] alphas_deg` writes one OpenFOAM case directory `case_a<angle>/`: `gmshToFoam` converts the mesh, `createPatch` turns the `symmetry` patch into a `symmetryPlane` and the `wing` patch into a `wall` patch (`wingWall`), and `simpleFoam` solves the steady incompressible RANS equations with the k-omega SST model. The case holds `system/controlDict` (with the `forceCoeffs` and `yPlus` function objects), `fvSchemes`, `fvSolution` (SIMPLEC), `createPatchDict`, `constant/transportProperties` (viscosity from the ISA flight condition), `constant/turbulenceProperties`, and the fields `0/U`, `p`, `k`, `omega`, `nut` (freestream velocity and pressure on the farfield, wall functions on the wing, freestream turbulence intensity 0.1 % and eddy-viscosity ratio 10). The last row of each `postProcessing/forceCoeffs1/0/coefficient.dat` gives CL, CD and CMy (read by column name, so both the ESI `coefficient.dat` and the older `forceCoeffs.dat` layouts work), the lift and drag directions follow the angle of attack, and the reference area is half the wing area. A polar CD = CD0 + k1 CL^2 is fitted exactly as for SU2, but no separate friction estimate is added because RANS contains the viscous drag.

```
acd tools run openfoam project.toml --deck-only DIR     # write the Gmsh script and one case per angle, run nothing
acd tools run openfoam project.toml                      # mesh, convert, solve every angle, fit the polar
```

**This is a screening tool, not a validated drag prediction.** A RANS wall-function solution needs a boundary layer mesh with a controlled first-cell height (y+ roughly 30 to 300 for wall functions, or about 1 for resolved walls). The Gmsh mesh is an unstructured tetrahedral mesh with **no prism layers and no first-cell height control**, so y+ is whatever the tetrahedra give. After each run the tool reads the `yPlus` output and states the wing y+ (min, max, average) in the result notes; on the coarse test below it was in the thousands, which means the wall functions are far outside their range and the drag level is not trustworthy. Use the polar to compare layouts at the same mesh, or to see CL-alpha and induced-drag trends, and refine (`chord_elements`, `iterations`) or build a proper boundary layer mesh outside AVIDES before relying on absolute CD0. The solver is incompressible: above Mach 0.3 the result carries a warning and SU2 is the better tool. Fuselage, tail and nacelles are not modelled, and `iterations` is the iteration limit of each angle (the default 400 is often not enough for tight convergence; the tool notes when the residual targets were not reached).

Licence: OpenFOAM is free software under the GNU General Public Licence v3 (the ESI/OpenCFD "OpenFOAM-vYYMM" releases and the OpenFOAM Foundation versions alike). AVIDES only starts it as a separate program and writes plain-text case files in its documented dictionary format; no OpenFOAM code is copied, linked or bundled, and it is not distributed with AVIDES.

Verification: partly verified. Run for real with ESI OpenFOAM v2512 (`openfoam2512 2512.0-2` from `dl.openfoam.com`, GPL-3+ per its `/usr/share/doc/openfoam2512-common/copyright`) on the `class_light` example: Gmsh 4.12.1, three angles (0, 3, 6 degrees), `chord_elements = 8`, `farfield_chords = 5` (about 16 000 tetrahedra), 300 iterations. It ran end to end in about 3.5 minutes on one core and produced CL-alpha 0.088 per degree (CL 0.52 at 6 degrees), but the residual targets were not reached, y+ was far too high (average about 7700) and the fitted CD0 (0.030) and k1 (0.148) are screening values only. The Ubuntu 24.04 `openfoam` package (v1912) cannot be used: its function objects (and so `forceCoeffs`) abort with an `OSHA1stream` error, so the tool prefers an ESI install under `/usr/lib/openfoam/openfoamYYMM/platforms/*/bin` over `PATH`. Unit tests use a fake solver that writes the same `forceCoeffs` file layout, and `crates/acd-tools/tests/real_tools.rs` runs the real program when an ESI package install and Gmsh are present.

Install on Ubuntu or Debian: add the ESI repository (`https://dl.openfoam.com/repos`, see openfoam.com/download/release-history) and `apt-get install openfoam2512`, plus `gmsh`. The tool starts `simpleFoam` itself with `WM_PROJECT_DIR` and `LD_LIBRARY_PATH` set, so you do not need to `source etc/bashrc`; on Windows or macOS OpenFOAM is not native (use WSL or a Linux machine). Settings:

```toml
[tools.openfoam]
path = "/usr/lib/openfoam/openfoam2512/platforms/linux64GccDPInt32Opt/bin"   # folder or simpleFoam itself; blank: auto
helper_path = "/usr/bin/gmsh"
timeout_s = 7200
[tools.cfd]
alphas_deg = [0.0, 3.0, 6.0]
iterations = 800
chord_elements = 16
```

After a run the Tools tab card offers **Apply the fitted polar to the project** exactly as for SU2 (source text "OpenFOAM RANS CFD polar"), and `acd tools run openfoam` prints the `[aero_cfd]` block.

## NASA Aviary cross-check

[Aviary](https://github.com/OpenMDAO/Aviary) is NASA's open-source aircraft analysis and optimization tool built on OpenMDAO and Dymos. Licence: Apache-2.0 (the `aviary` 1.0.1 wheel on PyPI declares `License-Expression: Apache-2.0`); it requires `dymos`, `openmdao>=3.43`, `pandas`, `panel`, `hvplot` and `matplotlib`. AVIDES does not bundle or redistribute it. Install it into any Python 3 you like with `pip install aviary`.

`acd tools detect` looks for a Python interpreter that can `import aviary`: the path in `[tools.aviary] path` (an interpreter, a folder that holds one, or the `aviary` command, whose neighbouring interpreter is used), then `ACD_PYTHON`, then the `aviary` command, `python3` and `python` on `PATH`. It prints the installed version. The `aviary` command itself is not run, because it needs `tkinter`, which many Python builds lack.

`acd tools run aviary project.toml` sizes the project, then writes `aviary_overrides.csv` and `run_aviary.py` and runs the script. The script overlays the project on the aircraft CSV that Aviary ships (`large_single_aisle_1_FLOPS.csv`, a 169-passenger twin-engine jet) and runs Aviary's own energy-state mission (`aviary.models.missions.energy_state_default`) for the project's range, cruise Mach and cruise altitude. `--deck-only DIR` writes the two input files without running anything. Propeller and turboprop projects use a different Aviary aircraft and mission, described under {ref}`Propeller and turboprop projects <aviary-propeller>` below.

| AVIDES value | Aviary variable (unit written) |
|---|---|
| takeoff mass | `aircraft:design:gross_mass` (lbm; start value, Aviary sizes the mass for the range) |
| sum of the `cruise` ranges | `aircraft:design:range` (NM) |
| Mach and altitude of the longest cruise segment | `aircraft:design:cruise_mach`, `aircraft:design:cruise_altitude` (ft) |
| wing area, aspect ratio, taper | `aircraft:wing:area` (ft**2), `aircraft:wing:aspect_ratio` and `..._reference`, `aircraft:wing:taper_ratio` |
| leading-edge sweep from `[tools.inputs]` | `aircraft:wing:sweep` (quarter-chord, deg; converted from the leading-edge sweep with the sizing aspect ratio and taper) |
| installed sea-level thrust, divided by two engines | `aircraft:engine:scaled_sls_thrust` (lbf); the script derives `aircraft:engine:scale_factor` from it |
| payload mass, at the example's 180 lbm per passenger | passenger counts (all economy) |
| 1.5 x the AVIDES fuel mass | `aircraft:fuel:total_capacity` (lbm), so the example's tank does not decide the comparison |

Results go to `aviary_comparison.csv` in the work directory (the path is printed): gross weight, empty weight, fuel burn, range and block time, AVIDES against Aviary, with the difference and whether Aviary's optimizer converged. The command prints the same table. Set a realistic `[tools.inputs] sweep_le_deg` (the default is 0, which gives a swept-forward quarter chord at jet Mach numbers) and `aspect_ratio`. The Tools tab lists Aviary like the other programs and runs the same code. The comparison is not part of the HTML report: the report does not read tool results.

How to read it: the fuselage, tails, systems and furnishings are the example's, so only the wing, thrust, payload count and tank change. Aviary's empty mass is therefore an order-of-magnitude and trend check, not a like-for-like weight statement, and its gross weight inherits that. AVIDES fuel includes its reserve factor, and the AVIDES block time counts cruise only (climb and descent are fixed fuel fractions without time in the sizing). Two engines are assumed. Aviary's optimizer is SLSQP with up to 300 iterations; it counts as converged only when SLSQP reports success and the flown range is within 1 percent of the design range (one trial run stopped "successfully" 18 percent short). Otherwise the table says so and its numbers are the last iterate.

Honest status for jets: *partly verified*. The command was run against Aviary 1.0.1 on the `class_transport` preset with `[tools.inputs]` aspect ratio 9, taper 0.28 and sweep 32 degrees, and converged. With the preset's default sweep of 0 the optimizer did not converge. Other aircraft sizes and the full range of the energy-state mission were not explored. Other energy-state or two-degree-of-freedom missions, off-design runs and Aviary's own plots and dashboard are not wrapped.

(aviary-propeller)=
### Propeller and turboprop projects

Aviary ships exactly one propeller aircraft, `large_turboprop_freighter` (GASP data: four 4465 hp turboshafts, a four-blade 13.5 ft propeller, 155 000 lbm, a 2020 nmi mission at 21 000 ft and Mach 0.475), with a turboshaft deck, a Hamilton Standard propeller map and a gearbox model (`TurbopropModel`). For a `kind = "propeller"` project `acd tools run aviary` overlays the project on that file and runs Aviary's own two-degree-of-freedom mission for it (`two_dof_phase_info`: ground roll, rotation, ascent, acceleration, two climbs, cruise, two descents). The propeller comes from the project's `[tools.propeller]` table (the keys of an `acd prop` file, as for the CCBlade tool; `examples/class_patrol_aviary.toml` has one), so the table is required for propeller projects.

| AVIDES value | Aviary variable (unit written) |
|---|---|
| takeoff mass (start value) | `aircraft:design:gross_mass` (lbm) |
| sum of the `cruise` ranges, Mach and altitude of the longest cruise segment | `aircraft:design:range` (NM), `aircraft:design:mach`, `aircraft:design:cruise_altitude` (ft) |
| design wing loading (takeoff weight over wing area) | `aircraft:design:wing_loading` (lbf/ft**2); Aviary computes the wing area from it and the gross mass |
| aspect ratio, taper, sweep from `[tools.inputs]` | `aircraft:wing:aspect_ratio`, `aircraft:wing:taper_ratio`, `aircraft:wing:sweep` (quarter chord) |
| installed sea-level shaft power divided by the engine count | `aircraft:engine:gearbox:shaft_power_design` (hp); the script derives `aircraft:engine:scale_factor` from it and the deck's own `sls_horsepower`, and scales `aircraft:engine:scaled_sls_thrust` the same way |
| engine count = installed power / power one propeller absorbs at its design point in `[tools.propeller]` | `aircraft:engine:num_engines`, `num_wing_engines` (1 engine goes on the fuselage; an odd number above 1 is refused, the example places engines in symmetric pairs), `aircraft:engine:wing_locations` |
| propeller blade count, diameter, design-point rpm | `aircraft:engine:propeller:num_blades`, `aircraft:engine:propeller:diameter` (ft), `aircraft:engine:propeller:tip_speed_max` (ft/s, the tip speed at that rpm), `aircraft:engine:gearbox:gear_ratio` (the deck's 13 820 rpm turbine speed over the propeller rpm) |
| payload mass | `aircraft:crew_and_payload:cargo_mass` (lbm), no passengers (the shipped aircraft is a freighter) |

The script also puts the cruise altitude, Mach number, range and masses into the shipped mission: the altitude and Mach number of the climb, cruise and descent phases, the target-range-dependent distance and time guesses of the cruise and descents, the lbm values (scaled by the gross mass over the shipped 155 000 lbm), and the equivalent airspeed of the climb and descent targets (the shipped 250 kn, or the cruise equivalent airspeed if lower).

**What Aviary keeps from its example** (nothing of this is mapped from the project): the turboshaft deck's shape (only scaled in size), the Hamilton Standard ten-blade propfan map (`PropFan.csv`; the blade count only changes mass and loading, not the map), the propeller activity factor and integrated lift coefficient, the gearbox efficiency and specific torque, the fuselage, tails, landing gear, systems and furnishings, the high-lift system and its flap and slat settings, the takeoff and landing rules and reserve fuel rule, the drag factors and the constraint settings of the mission, and the engine wing locations of the example (0.385 for every pair). Aviary's empty mass is therefore a trend check, not a like-for-like weight, and the engine and propeller sizes are scaled copies of one engine. AVIDES fuel includes its reserve factor and its block time counts cruise only; Aviary's time is the whole 2DOF mission.

**Install.** `pip install aviary` is not enough for a turboprop: the shipped mission does not start with SciPy's SLSQP or trust-constr (SLSQP stops at its first iteration with "Inequality constraints incompatible" even on the unmodified shipped freighter, and the energy-state variant of the example stops with "More equality constraints than independent variables"; Aviary's own benchmark for it uses SNOPT). The script therefore uses IPOPT through pyOptSparse, which needs a compiled IPOPT. `pyoptsparse` was not installable from PyPI here; this was built and run on Ubuntu with `apt-get install coinor-libipopt-dev liblapack-dev libblas-dev`, `pip install cyipopt` and `pip install git+https://github.com/mdolab/pyoptsparse` (version 2.17.3.dev3). Without it the run stops with the message "the turboprop mission needs pyOptSparse with IPOPT". The IPOPT run takes two to five minutes.

**Honest status for propeller projects: it runs, but the shipped mission converges only close to its own design point, and the example project did not converge.** Aviary's unmodified shipped freighter mission converged with IPOPT (gross 70 054 kg, 2020 nmi, 419 min block time), and the mapping script reproduces that when fed the shipped values (70 002 kg). In about 20 trial runs, changing one thing at a time on top of the shipped values: converged were a lighter takeoff mass with 61 lbf/ft2 wing loading (103 377 lbm), a 4730 hp engine with a 13.45 ft propeller, a lower and shorter cruise (20 000 ft, 2000 nmi), and the wing aspect ratio 10.078 and taper 0.52 at Mach 0.475 with the shipped 60 passengers and cargo; stopped at "local infeasibility", "restoration failed" or the iteration limit were a Mach number of 0.407, a 227 000 lbm start mass, an 8014 hp engine with a 15.75 ft propeller, and every payload other than the shipped 60 passengers plus 31 273 lbm cargo (13 000 lbm of cargo, 70 passengers, or 42 673 lbm of cargo alone). `examples/class_patrol_aviary.toml` (a 103 t turboprop transport sized by AVIDES with four 7 MW propellers, 42 770 lbm payload, Mach 0.47 at 21 000 ft, 2020 nmi) is a case that did **not** converge: IPOPT stopped with "Converged to a point of local infeasibility", the flown range met the target but the other numbers (gross 142 635 kg against AVIDES 102 968 kg, fuel 56 531 kg against 33 119 kg) are the last iterate, not a result, and the table and the CSV say so. Read the table only when the converged flag is true. The shipped Aviary mission was not re-tuned for other aircraft. A light aircraft was run as well (`acd tools run aviary examples/class_light_ccblade.toml`: two 120 kW engines, 400 kg payload, 500 nmi): Aviary's mass module returned NaN for the operating mass and fuel burn ("residuals contain 'inf' or 'NaN'"), so no table is written; the command stops with `AVIARY_FAILED: Aviary returned non-finite values for operating_mass_kg, fuel_burn_kg` and prints the last iterate. Light piston aircraft are therefore not supported in practice, and a turboprop of roughly the freighter's size and mission is the only thing that was run to a table.

## RCAIDE cross-check (formerly SUAVE)

[RCAIDE](https://github.com/leadsgroup/RCAIDE_LEADS) is the Research Community Aerospace Interdisciplinary Design Environment of the LEADS group at the University of Illinois Urbana-Champaign, the successor of SUAVE. **Licence: GNU Affero General Public License v3** (the repository `LICENSE` and the `RCAIDE_LEADS` 1.5.0 wheel on PyPI both carry the AGPL-3.0 text). SUAVE was MIT; RCAIDE is not. AVIDES (MIT) does not import, copy, link or bundle RCAIDE: it writes a Python script of its own and starts your interpreter as a separate program, as for the other Python tools. Install it into any Python 3.10 or newer with `pip install RCAIDE_LEADS` (the import name is `RCAIDE`; it pulls in numpy, scipy, matplotlib, pandas, vtk, pyvista, plotly and others, a few hundred MB).

`acd tools detect` looks for an interpreter that can `import RCAIDE`: the path in `[tools.rcaide] path` (an interpreter or a folder that holds one), then `ACD_PYTHON`, then `python3` and `python` on `PATH`, and prints `RCAIDE 1.5.0`.

`acd tools run rcaide project.toml` sizes the project, writes `rcaide_case.json` and `rcaide_run.py` and runs the script. `--deck-only DIR` writes the two files without running anything. The project needs a jet (not a propeller) with a `[[mission]]` cruise segment; set a realistic `[tools.inputs]` aspect ratio, taper and `sweep_le_deg` (the default sweep of 0 is not a jet wing; `examples/class_transport_rcaide.toml` has them). The script builds a minimal RCAIDE vehicle in the structure of RCAIDE's own shipped tutorial `Boeing_737_800.py` (every class name was read from it), lets RCAIDE's own FLOPS weight buildup and vortex-lattice surrogate work on it, and flies RCAIDE's own segments (climb to 8000 ft, climb to cruise, cruise, descent). It flies the cruise once at the full design range to measure the climb and descent ground distance and a second time with a shortened cruise, so that the total distance is the design range.

| AVIDES value | RCAIDE input |
|---|---|
| takeoff mass, payload, fuel | `mass_properties.max_takeoff`, `takeoff`, `payload`, `fuel` (RCAIDE does not size: the takeoff mass is an input) |
| wing area, aspect ratio, taper, quarter-chord sweep (from the leading-edge sweep), thickness ratio, airfoil | `Main_Wing` areas, spans, chords, `sweeps.quarter_chord`, root and tip segments with a NACA 4-series airfoil |
| horizontal and vertical tail area and aspect ratio (volume coefficients) | `Horizontal_Tail`, `Vertical_Tail` |
| sea-level thrust (half per engine) | `design_thrust` of two `Turbofan` propulsors at the cruise Mach and altitude; engine and nacelle diameter scale with the square root of the thrust from the tutorial's 35 kN engine |
| payload | passenger count at 81.65 kg (180 lbm) each, economy seats, six abreast |
| cruise Mach, altitude, range | the cruise segment speed, altitude and distance |

Results go to `rcaide_comparison.csv` in the work directory (the path is printed) and the command prints the same table: empty weight, fuel burn, fuel room at the AVIDES takeoff mass, range, cruise L/D and block time, AVIDES against RCAIDE, with the difference and whether every RCAIDE segment converged (`Segment.converged`). A run takes about six minutes (most of it RCAIDE building its aerodynamic surrogate, twice), so the tool timeout is raised in the example to 1800 s.

**What RCAIDE keeps from its tutorial** (nothing of this is mapped from the project): the fuselage outline (the 737-800's, 38.02 m long, 3.76 m wide, whatever the payload), the turbofan cycle (bypass ratio 5.4, fan, compressor and turbine pressure ratios and efficiencies, turbine inlet temperature 1600 K), the systems, furnishings, landing gear weights, control surface settings, the segment speeds and rates (150 m/s to 8000 ft, 1000 ft/min to cruise, 1800 ft/min descent) and the weight method (FLOPS). The wing and tail layouts are simple trapezoids with a 3 degree dihedral on the wing and no twist or high-lift devices, the horizontal and vertical tails use a NACA 0009 section, and the takeoff and landing are not flown. RCAIDE's empty weight is therefore a trend check, not a like-for-like weight: on a design whose AVIDES empty mass comes from a fraction, RCAIDE's FLOPS buildup on a 737-sized fuselage can disagree by tens of percent, and then the *Fuel at MTOW* row (takeoff mass minus RCAIDE's own empty weight minus payload) shows that the design does not close in RCAIDE's weights. The mission burns fuel from the takeoff mass regardless, so read fuel burn and L/D as RCAIDE's answer for this wing and these engines, not as a sized aircraft. AVIDES fuel includes its reserve factor and its block time counts cruise only; RCAIDE's time is climb, cruise and descent.

Honest status: *partly verified*. The command was run end to end against RCAIDE 1.5.0 (Python 3.13) on `examples/class_transport_rcaide.toml`; it took 310 s and every segment converged. On that example (a 71.7 t, 20 t payload, 2500 nmi, Mach 0.78 jet with 9.5 aspect ratio, 128 kN engines) RCAIDE's empty weight was 58.5 t against 32.7 t from AVIDES (+79 percent), so RCAIDE's own weights leave no fuel room at the AVIDES takeoff mass; its mission burned 17.6 t of fuel against 19.0 t including reserves (-7 percent), cruise L/D was 14.6 against 13.9, and block time 341 against 334 min (cruise only in AVIDES). Whether RCAIDE's FLOPS weight is right for this minimal vehicle (tutorial fuselage, scaled engines) was not checked against any independent weight source. Only one aircraft was run, only turbofan jets are mapped, propeller, turboprop and electric projects are refused, and RCAIDE's takeoff and landing segments, its optimisation and its noise, emissions and stability analyses are not wrapped.

## pyNastran: read and re-write the Nastran deck

[pyNastran](https://github.com/SteveDoyle2/pyNastran) is a Python package that reads, checks and writes Nastran bulk-data decks. Licence: BSD-3-Clause (the `pyNastran` 1.4.1 wheel's METADATA holds the three-clause BSD text, "Copyright (c) 2011-2024 Steven Doyle"). AVIDES does not bundle or redistribute it. Install it into any Python 3 with `pip install pyNastran` (it pulls in numpy below 2, scipy, matplotlib and cpylog).

`acd tools detect` looks for a Python interpreter that can import it, in the same order as for Aviary: `[tools.pynastran] path` (an interpreter, a folder that holds one, or the `pyNastran` command), then `ACD_PYTHON`, then `python3` and `python` on `PATH`, and prints the version.

`acd tools run pynastran project.toml` sizes the project, writes the same `wing.dat` the MYSTRAN tool writes plus `pynastran_check.py`, and runs the script. pyNastran's reader is a separate parser from anything in AVIDES, so it is an independent check that the deck is well formed and means what AVIDES intended. The command prints and writes `pynastran_report.csv` (and `pynastran_report.json`) with one line per check:

* the number of `GRID`, `CBAR`, `PBAR`, `MAT1`, `SPC1` and `FORCE` cards against what the model should produce (one GRID per beam station, one CBAR and PBAR per element, one MAT1, one root SPC1, one FORCE per station except the root);
* the total `FORCE` in z against the sum of the AVIDES nodal lift, the root and tip y coordinates against the semi-span, and the `SPC1` components at the root (123456);
* whether pyNastran could cross-reference the deck (every CBAR finds its PBAR and GRIDs, every PBAR its MAT1; a dangling reference makes this check fail and prints pyNastran's message);
* the reader's warnings (any is listed and fails the check).

The script then writes the deck back through pyNastran as `pynastran_rewrite_8.bdf` (normalised fixed field, 8-character fields) and reads that file again to confirm the card counts are unchanged. Use `[tools.pynastran] extra_args = ["--rewrite", "16"]` for 16-character fields or `["--rewrite", "none"]` to skip it. pyNastran's writer produces fixed field only, so free-field output is not offered. `--deck-only DIR` writes `wing.dat` and the script without running anything.

Honest status: *partly verified*. It was run against pyNastran 1.4.1 on the deck of the `class_transport` preset (11 grids, 10 beam elements): all 12 checks passed, with no reader warnings. A deck with a CBAR pointing at a missing PBAR was also read, and the cross-reference check reported it. This confirms that pyNastran accepts and understands the deck. It does not confirm that MYSTRAN accepts it, and nothing is solved.

## Code_Aster: template command file only

[Code_Aster](https://www.code-aster.org/) is EDF's open-source finite-element solver. Licence: GNU General Public License, version 3 or later (the `LICENSE` file in its public source repository at gitlab.com/codeaster/src is the GPL v3, and its source file headers say "either version 3 of the License, or (at your option) any later version"). AVIDES neither links nor bundles it; it would only ever be started as a separate program, and you install it yourself (a Salome-Meca container, a Docker image or a source build; it is a heavy install).

`acd tools detect` finds `run_aster` (or `as_run`) from `[tools.code_aster] path` or `PATH`. `acd tools run code_aster project.toml --deck-only DIR` writes `wing.comm`, a **skeleton** command file for a linear static analysis of the same half-wing cantilever beam as the MYSTRAN deck: the station table (x, y), the material (E including the stiffness factor, nu, rho), a rectangular section per element, the root clamp and the nodal lift as `FORCE_NODALE`, then `MECA_STATIQUE`. Everything AVIDES knows is filled in. The mesh file, the choice of beam modelisation, the section axis keywords (which of `HY` and `HZ` is the vertical depth), the local-axis orientation and the post-processing are marked `@@FILL@@` for you.

It is a template only: AVIDES did not run it against Code_Aster, the command syntax was written from the documentation as far as it is known and may need correcting, and AVIDES reads no Code_Aster results. A plain `acd tools run code_aster` is refused until every `@@FILL@@` has been replaced. Complete the file, write your own `.export` file, and either run `run_aster` yourself or point `[tools.code_aster] template = "my.comm"` at the finished command file (the `{{placeholders}}` described for the other templates are substituted) and run it through the app.

## CCBlade: blade-element cross-check of the propeller

[CCBlade](https://github.com/WISDEM/WISDEM) is NREL's blade-element-momentum code (S. A. Ning, "A simple solution method for the blade element momentum equations with guaranteed convergence", *Wind Energy* 17(10), 2014). It ships inside the `wisdem` package as `wisdem.ccblade`. Licence: Apache-2.0 (the `wisdem` 4.3.0 wheel's METADATA says `License: Apache-2.0`, its `LICENSE` file is the Apache License 2.0, and the header of `ccblade.py` says "Licensed under the Apache License, Version 2.0", Copyright NREL). AVIDES does not bundle or redistribute it.

There is no standalone `ccblade` package on PyPI (`pip download ccblade` finds no distribution). Install `wisdem` instead: `pip install wisdem`. The 4.3.0 wheel carries the compiled BEM extension for CPython 3.11 to 3.13 on Linux, so no Fortran or meson build was needed; the install is large (about 1 GB with OpenMDAO, pandas, statsmodels and others), so a virtual environment is advisable. `acd tools detect` looks for an interpreter that can `import wisdem.ccblade.ccblade`, in the same order as for Aviary (`[tools.ccblade] path` as an interpreter, a folder holding one or the `wisdem` command, then `ACD_PYTHON`, then `python3` and `python` on `PATH`), and prints the version.

**Input.** The propeller is not part of the sizing project, so it is given in a `[tools.propeller]` table with the keys of an `acd prop` file (`[design]`, `[[points]]`, `[airfoil]`, `constant_speed`); `examples/class_light_ccblade.toml` is `class_light` plus the propeller of `examples/propeller/light_single.toml`. AVIDES designs it exactly as `acd prop` does and solves it at the design point and every `[[points]]` entry.

`acd tools run ccblade examples/class_light_ccblade.toml` writes `ccblade_case.json` (blade stations: radius, chord, blade angle including any pitch offset; rpm, speed, density, viscosity per point) and `ccblade_run.py`, runs CCBlade on the same blade and points, and prints and writes `ccblade_comparison.csv`: thrust, torque, power, Ct, Cp and efficiency, AVIDES against CCBlade, with the difference in percent. `--deck-only DIR` writes the case file and the script without running anything.

**Airfoil polar.** CCBlade reads tabulated polars only. AVIDES's section polar (the parametric default, or the tables the project supplies in `[airfoil]`) is evaluated on an angle-of-attack grid (5 degree steps far from the working range, 1 degree steps from -40 to 40 degrees) at three Reynolds numbers per station (0.5, 1 and 2 times the Reynolds number of that station in the AVIDES solution) and at that station's Mach number, and handed to CCBlade as a table. CCBlade runs the same lift and drag as AVIDES, then interpolates in angle and Reynolds number through its own spline.

**Propeller convention.** CCBlade is a wind-turbine code. The script analyses the same blade as a propeller by passing the blade angle as CCBlade's twist (which makes CCBlade's angle of attack the negative of the AVIDES one), mirroring the polar (`cl_ccblade(a) = -cl(-a)`, `cd_ccblade(a) = cd(-a)`) and reading thrust, torque and power with the sign reversed. This was checked on the example: forward-flight thrust, power and efficiency agree with AVIDES to a few percent, which would not happen with a wrong sign.

**How to read it.** Both codes solve the same single-variable residual of Ning (2014) with Prandtl tip and hub loss, so forward-flight points should agree closely. Differences that remain:

* AVIDES applies Du-Selig rotational augmentation (it raises the lift of the inboard stalled sections, where its element lift coefficients reach 2.3 against the polar's maximum of 1.35); CCBlade does not.
* CCBlade smooths the polar with a spline and integrates the radial loads with its own end points at the hub and tip.
* CCBlade returns no loads at exactly zero airspeed, so a static point (speed 0) is run at 0.5 m/s, and the run says so. Efficiency is not listed for a static point.
* AVIDES takes the 40 element mid-points it uses itself as CCBlade's stations.

Honest status: *partly verified*. The command was run against `wisdem` 4.3.0 on the `class_light_ccblade` example (2 blades, 1.93 m, 2400 rpm, parametric polar). Design point 60 m/s at 2000 m: thrust 1680 N (AVIDES) against 1734 N (CCBlade, +3.2 percent), power 120.0 against 122.9 kW (+2.4 percent), efficiency 0.840 against 0.847. Take-off (35 m/s) and climb (48 m/s) agree to within 3.2 percent in thrust and power. The static point differs by -26 percent in thrust and -19 percent in power (CCBlade lower); the likely cause is the rotational augmentation, but AVIDES has no switch to turn it off, so this was not confirmed by removing it. Only one propeller and the parametric polar were run; XFOIL tables, constant-speed pitch trimming, several blades and supersonic tip speeds were not explored, and a table polar passes through the same sampling but was not run against CCBlade.

## FLOWUnsteady: rotor-on-wing script skeleton (template only)

[FLOWUnsteady](https://github.com/byuflowlab/FLOWUnsteady) (BYU FlowLab, E. J. Alvarez) is a Julia package for interactional aerodynamics of multirotor aircraft: an unsteady vortex-lattice wing, blade-element rotors and a vortex-particle wake, so the rotor slipstream acting on the wing and the wing acting back on the rotors are both computed. It is the rotor-on-wing tool for tiltrotors and eVTOL that DUST (above) is not set up for here.

**Licence and version** (read from the public repository, commit 66d9866 of `master`, dated 2026-09-22): the `LICENSE` file is the **MIT License** (Copyright 2017 BYU FLOW Lab), and the example headers say `License : MIT`. `Project.toml` says **version 3.4.0**, Julia 1.6 or newer, FLOWVPM 4.0. MIT is permissive, but AVIDES still never links or bundles it: it is run as the separate program `julia script.jl`. The package is **not in the Julia General registry** (its UUID is absent from the registry's `Registry.toml`); its installation page installs it and its dependencies (AirfoilPrep, FLOWVLM, FLOWNoise, BPM, FLOWVPM) with `Pkg.add(Pkg.PackageSpec(; url=...))` from `github.com/byuflowlab`, and it needs PyPlot (a Python with matplotlib). Julia and the package are a heavy install; they are not bundled with AVIDES.

**Detect.** `acd tools detect` looks for `julia` (configured path, then `PATH`) and runs one short `julia -e` (3 s limit) that prints the Julia version and whether `Base.find_package("FLOWUnsteady")` finds the package, with its version from its `Project.toml`, for example `Julia 1.10.4, FLOWUnsteady 3.4.0` or `Julia 1.10.4, FLOWUnsteady not installed`. It does not load the package (the first `using` precompiles for minutes); the first line of the script does.

**Skeleton.** `acd tools run flowunsteady project.toml --deck-only DIR` writes `flowunsteady_case.jl`. It needs a project with `[oml.rotorcraft]` data and a tilt group (try `examples/oml_rotorcraft_tiltrotor.toml`). The airframe is laid out like `acd oml`; the wing span, tip and root chord, leading-edge sweep, dihedral, incidence and twist, each wing-mounted tilt rotor's radius, blade count, rpm (hover tip speed over radius) and hub position (`spanpos` = 2y/b, `xpos` and `zpos` in tip chords from the leading edge), the flight speed and the ISA density, viscosity and speed of sound at the project altitude go into the script. The calls (`uns.generate_rotor`, `vlm.simpleWing`, `vlm.setcoordsystem`, `uns.UVLMVehicle`, `uns.KinematicManeuver`, `uns.Simulation`, `uns.generate_monitor_wing`, `uns.generate_monitor_rotors`, `uns.run_simulation` and their keywords) are copied from FLOWUnsteady's `examples/blownwing/blownwing.jl`, a swept wing with two propellers blowing on it. The solver settings are that example's mid-low fidelity values. Hover-to-cruise tilting is a separate feature (see its `examples/vahana`) and is not written.

**What you must complete.** The blade geometry file, the collective pitch and the wing airfoil polar are `@@FILL@@` (AVIDES has none in the database format FLOWUnsteady reads); so is the rpm when the project gives no tip speed. The clockwise flags are a placeholder (left false, right true, as in the example). Like DUST and MBDyn the run is **refused** while any `@@FILL@@` remains, nothing is run here, and **no result is claimed**. The script parses in Julia 1.10, and the weekly `FLOWUnsteady smoke` workflow (`.github/workflows/flowunsteady-smoke.yml`) installs FLOWUnsteady 3.4.0 on Linux, fills the markers with the rotor database's `apc10x7_blade.csv`, pitch 5 degrees and the `blownwing` wing polar, shrinks the solver settings (2 revolutions, 24 steps per revolution) and runs the generated tiltrotor case to the last step; that proves the script runs, not that its numbers are right. It has not been run on Windows.

## QBlade: detection only

[QBlade](https://qblade.org/) is a rotor design program with its own graphical interface. Its Community Edition is listed on SourceForge under the GNU General Public License version 2.0. AVIDES neither links nor bundles it and writes no input for it: `acd tools detect` reports whether `QBlade` is on `PATH` (or at `[tools.qblade] path`), and `acd tools run qblade` is refused with an explanation. Use `acd prop FILE --out DIR` for the blade table (`blade.csv`) to enter into QBlade yourself, or the CCBlade cross-check above for a permissively licensed blade-element code AVIDES can drive.

## TiGL and TiXI: exact STEP and IGES of the CPACS airframe

[TiGL](https://github.com/DLR-SC/tigl) is DLR's geometry kernel for CPACS files: it lofts the wings and fuselages of a CPACS description with OpenCASCADE and exports them as STEP and IGES; [TiXI](https://github.com/DLR-SC/tixi) is the XML reader it uses. Licence: both **Apache-2.0**. This was checked on the `dlr-sc` conda channel packages tigl3 3.5.0 and tixi3 3.3.2 (their package metadata says `Apache 2.0`) and on the repositories, whose `LICENSE.txt` (TiGL) and `LICENSE` (TiXI) are the Apache License 2.0 text. TiXI is therefore not BSD, as issue 200 supposed. AVIDES does not bundle or redistribute either.

**Install.** There are no `tigl3` or `tixi3` packages on PyPI (`pip install tigl3` finds nothing). The Python bindings come from conda: `micromamba create -p tigl-env -c dlr-sc -c conda-forge tigl3 tixi3 python=3.11` (conda or mamba work the same; this is what was run). That brings OpenCASCADE and pythonocc-core with it (several hundred megabytes). `acd tools detect` looks for a Python interpreter that can import `tigl3.tigl3wrapper` and `tixi3.tixi3wrapper`, in the same order as for Aviary: `[tools.tigl] path` (the environment's `python`, or its `bin` folder), then `ACD_PYTHON`, then `python3` and `python` on `PATH`; it prints both versions. Activate the environment, or set `[tools.tigl] path = "/path/to/tigl-env/bin/python"`.

**Run.** `acd tools run tigl examples/class_light.toml` sizes the project, lays out the airframe exactly as `acd oml` does (the project's `[oml]` table applies) and writes its CPACS file as `airframe.cpacs.xml`. It then runs `tigl_run.py`, which opens the file with TiXI and TiGL, exports the whole configuration as `tigl_oml.step` and `tigl_oml.igs` (with TiGL's `ApplySymmetries` option, otherwise a symmetric wing is exported as one half only) and writes `tigl_results.json`. AVIDES prints and writes `tigl_comparison.csv`. `--deck-only DIR` writes the CPACS file, the case file and the script without running anything. The Tools tab has the same card.

**What is compared.** For each wing and tail: planform area (the area projected on the x-y plane, as AVIDES defines it; for a fin or a canted V-tail the true planform area) and span, AVIDES against TiGL. For each fuselage and pod: length (TiGL's centre-line length) and volume. TiGL also gives wetted area for every surface and body and the volume of every wing; AVIDES has no such number, so those rows show TiGL only. TiGL returns the one-sided loft of a symmetric wing, so areas and volumes of a mirrored wing are doubled.

**Result on the example.** Run against TiGL 3.5.0 and TiXI 3.3.2 on `class_light`: wing area 23.140 against 23.141 m2, span 13.174 against 13.174 m, horizontal tail 6.567 and 6.567 m2, vertical tail 2.686 and 2.686 m2, fuselage length 9.926 against 9.950 m and fuselage volume 11.804 against 11.814 m3 (+0.09 percent). TiGL adds a wing wetted area of 49.4 m2 and volume of 4.08 m3. The exported STEP and IGES hold 82 faces each and span x 0 to 9.926 m, y -6.587 to 6.587 m, z -0.790 to 2.378 m (read back with OpenCASCADE), which is the AVIDES airframe without rotors and landing gear.

**What the cross-check found.** The first run showed the fuselage lying along the y axis in TiGL: the AVIDES CPACS writer had given the fuselage positionings a sweep of 0 degrees, and CPACS measures the sweep of every positioning from the y axis, so a step along +x is 90 degrees. The writer and the CPACS importer now use that convention (`acd oml --formats cpacs` files written before this change place the fuselage wrongly in other CPACS tools). The positionings also lacked the `name` element TiGL requires; they have it now.

**Limits.** The geometry is what the CPACS file describes: wings, tails, fuselage, nacelles, booms and pods. Rotors, propeller blades, landing gear and internal items are not in the AVIDES CPACS file and so not in the STEP. TiGL prints warnings that the NACA profile points of the AVIDES file are not in mathematically positive order and that the CPACS header has no `versionInfos`; the loft and exports still work, and these were not changed. Only `class_light` was run; the other layouts (box wing, tilt-rotor, blended wing body) were not run through TiGL. The exported STEP is a set of faces (shells), not solids; AVIDES's own `acd oml` `step-united` post-process remains the way to get solids.

## CadQuery and OpenCASCADE: B-rep solids and STEP

[CadQuery](https://github.com/CadQuery/cadquery) is a Python CAD scripting library on top of the OpenCASCADE Technology (OCCT) kernel. The hook builds the AVIDES airframe as real solids and exports STEP that opens as a solid in any CAD tool.

**Licences** (read from the installed packages and the repositories, not assumed): CadQuery 2.8.0 is **Apache-2.0** (package metadata `Apache Public License 2.0`; the repository `LICENSE` is the Apache License 2.0). Its OCCT bindings `cadquery-ocp` 7.9.3.1.1 (OpenCASCADE 7.9.3) are tagged Apache-2.0 as a package; OpenCASCADE itself is **LGPL-2.1 with the "Open CASCADE exception"** (`LICENSE_LGPL_21.txt` and `OCCT_LGPL_EXCEPTION.txt` in the OCCT repository; the README states it). The exception lets object code that uses OCCT headers be distributed under terms of your choice. AVIDES never bundles or redistributes any of this; it runs the Python you installed.

**Install.** `pip install cadquery` in a virtual environment (wheels for the OpenCASCADE bindings exist for CPython 3.9 to 3.13; this was run on 3.13; the venv was 1.7 GB with all dependencies). `acd tools detect` looks for a Python interpreter that can `import cadquery`: `[tools.cadquery] path` (a `python`, or its `bin` folder), then `ACD_PYTHON`, then `python3` and `python` on `PATH`; it prints `CadQuery 2.8.0, OCP 7.9.3.1.1`.

**Run.** `acd tools run cadquery examples/class_light.toml` sizes the project, lays out the airframe as `acd oml` does and passes the airfoil outlines (already placed with chord, sweep, dihedral, twist and incidence, by the same function the mesh and the smooth STEP use) and the fuselage stations to `cadquery_run.py`. It lofts every lifting surface (ruled between the planform stations, closed trailing edge; a mirrored wing is one loft from tip to tip, so there is no seam at the root) and every body (smooth through the superellipse stations), fuses all parts, and writes `cadquery_oml.step` (millimetres, like the AVIDES STEP), `cadquery_oml.stl`, `cadquery_parts.step` (an assembly with one named solid per component), `cadquery_results.json` and `cadquery_comparison.csv`. It then re-opens the STEP it wrote and reports validity and volume. If the union is not one valid solid, `cadquery_oml.step` holds the compound of the components and the output says so. `--deck-only DIR` writes the case and the script only. The Tools tab has the same card.

**What is compared.** Per component: planform area and span (measured by slicing the solid at 41 stations, against the AVIDES trapezoid area and span), fuselage and pod length and volume against AVIDES, and surface area and volume (CadQuery only: AVIDES has no such number for wings). For the airframe: the sum of component volumes, the number of solids in the union, whether it is valid, its volume, surface area and bounding box (against the extents of the AVIDES sections). When a TiGL run of the same airframe is in the same work directory root (matched by the AVIDES planform areas), a TiGL column and the CadQuery-against-TiGL difference are added; TiGL is not required.

**Result on the examples.** Run live against CadQuery 2.8.0 with OCP 7.9.3.1.1. On `class_light`: wing planform 23.146 against 23.140 m2 (+0.03 percent), span 13.174 m, horizontal tail 6.568 against 6.567 m2, fin 2.686 m2, fuselage volume 11.816 against 11.804 m3 (+0.10 percent) and length 9.926 m. The union is one valid solid of 16.082 m3 (the parts sum to 16.960 m3; they overlap), 93.2 m2, bounding box x 0 to 9.926, y -6.587 to 6.587, z -0.793 to 2.378 m, 18 faces, a single `MANIFOLD_SOLID_BREP`; re-opened with CadQuery it is valid with the same volume. Against the TiGL run of the same airframe: wing volume 4.081 against 4.080 m3, fuselage volume 11.816 against 11.814 m3, wing surface area 48.2 against TiGL's 49.4 m2 (TiGL's value is its one-sided loft doubled, which probably counts the root section twice; not checked). `layout_twin_boom` (twin fins, booms, canopy, inlet) and `layout_box_wing` (two wings and tip connectors) also give one valid fused solid with planform areas within 0.01 percent. Canopy and inlet volumes differ from AVIDES by 1.3 to 1.5 percent, the difference between a smooth loft and AVIDES's linear integral.

**What the check found.** A smooth loft through all 61 fuselage stations is valid in memory but comes back from STEP as an invalid solid with 0.2 percent less volume (OpenCASCADE writes a very dense B-spline). The hook therefore tests every body with a STEP round trip, lofts through every second station when needed, falls back to a ruled loft, and notes which it used. On the three airframes run the every-second-station loft was used for the fuselage.

**Limits.** The solids are the lifting surfaces, fuselage, nacelles, booms and pods; rotors, propeller blades, landing gear and internal items are not in them. Wing tips are flat caps, not rounded. OpenCASCADE booleans can fail on other layouts: the output then holds the component compound. The surface-area and slicing numbers are only as good as the loft (41 slices, 48 points per fuselage ring, 30 points per airfoil side). A canted V-tail is not compared on span and planform area, because AVIDES measures them along the surface. Only `class_light`, `layout_twin_boom` and `layout_box_wing` were run; the tiltrotor, blended wing body and joined wing were not.
