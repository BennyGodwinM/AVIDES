# Airfoil sections and constrained design

`acd airfoil` generates airfoil coordinates, gives a first-pass aerodynamic estimate, and designs a
section to constraints. It is a stand-alone tool (flags and a small TOML file, no project section):
the constraint diagram and sizing still take `cl_max` and `cd0` as inputs, and this gives numbers to
start from. This is the first slice of issue 188; see "Not included" below.

```{admonition} Screening model, not a substitute for XFOIL
The aerodynamic numbers come from an incompressible panel method plus empirical corrections. They are
good enough to rank shapes and to drive the design step, and no better. It is not validated. It is
compared with two NACA sections read by eye from plots (see "Checked values"), within about 0.5 degrees
on zero-lift angle, 0.015 on `cm_ac`, 20 % on `cd0` and 15 % on `cl_max`. The correlation constants were
tuned on similar sections, so that is a calibration check rather than independent validation.
```

## Generate

```console
$ acd airfoil generate --naca 2412 --out out          # out/naca_2412.dat
$ acd airfoil generate --naca 23012 --points 120
$ acd airfoil generate --cst "0.18,0.21,0.2,0.2;-0.14,-0.12,-0.07,-0.11" --out out
$ acd airfoil generate --naca 2412 --fit-cst 5 --out out   # also writes the CST coefficients
```

- **NACA 4-digit**: camber line of two parabolas plus the standard half-thickness polynomial laid
  on the normals (Sobester and Forrester, *Aircraft Aerodynamic Design*, Sec. 6.1, Eq. 6.4 to 6.8).
  The trailing edge is closed with the -0.1036 coefficient unless you pass `--open-te`.
- **NACA 5-digit**: the standard (non-reflexed) camber lines 210 to 250, design lift 0.3 (Abbott and
  von Doenhoff, *Theory of Wing Sections*, Sec. 6.3; Sobester and Forrester Sec. 6.2). Reflexed
  lines (third digit 1) are rejected rather than guessed.
- **CST** (Kulfan 2008; Sobester and Forrester Sec. 7.3): `y = sqrt(x)(1-x) * sum A_r B_r,n(x)` per
  surface, with Bernstein basis `B`. The coefficients are listed upper then lower, leading edge first.
  `A0` sets the nose radius (`A0^2 / 2`).

Output is Selig order: upper surface from the trailing edge to the leading edge, then the lower
surface, chord 1.

## Analyse

```console
$ acd airfoil analyse --naca 2412 --re 6e6 --out out    # out/polar.csv
$ acd airfoil analyse --dat my_section.dat --re 1e6 --x-tr 0.1
```

| Output | How it is estimated |
|---|---|
| `alpha_L0`, `cl_alpha`, `cm_ac` | Hess-Smith panel method (source panels plus one vortex strength, Kutta condition at the trailing edge), times a viscous lift-slope factor of 0.91 (placeholder, calibrated on NACA 0012 at Re 6e6). `cm_ac` is the quarter-chord moment at zero lift. |
| `cd0` | `2 Cf FF`: flat-plate friction with a laminar run to `--x-tr` (laminar `1.328/sqrt(Re)`, turbulent `0.455/(log10 Re)^2.58`) and the form factor `1 + 0.6 (t/c)/(x/c)_m + 100 (t/c)^4` (Raymer, *Aircraft Design: A Conceptual Approach*, Eq. 12.26, 12.27, 12.30; the Raymer text was read as OCR and not checked against a rendered page). Thickness enters here. |
| `cd(cl)` | `cd0 + 0.008 (cl - cl0)^2` (placeholder), polar only. |
| `cl_max` | Placeholder correlation: peaks near t/c 0.15, +0.4 times the zero-alpha lift for camber, weak Reynolds scaling. The least accurate output. |

The polar is linear in lift up to `cl_max` and then clipped; there is no post-stall model.
Incompressible: do not use above Mach 0.3. Use `--x-tr 0` for a rough or fully turbulent surface
(NACA 0012 at Re 6e6 gives `cd0` 0.0082 against 0.0058 with `--x-tr 0.35`).

### Checked values

The reference is NACA Report No. 824, Abbott, von Doenhoff and Stivers, *Summary of Airfoil Data* (1945,
NASA NTRS 19930090976, public domain): measured sections of 24-inch chord at Re 3 to 9 million. The values
below were read by eye from its plots (NACA 2412 on report p. 136, NACA 23012 on p. 146), so each is good
to the reading accuracy only. Model results are at Re 6e6 (`acd airfoil analyse --naca 2412 --re 6e6`).

| NACA 2412 | model | Report 824 (read from plot) |
|---|---|---|
| `alpha_L0` | -2.15 deg | about -2 deg |
| `cm_ac` | -0.052 | about -0.04 to -0.05 |
| `cd0` | 0.0058 | about 0.006 |
| `cl_max` | 1.69 | about 1.65 to 1.7 |

NACA 23012: `alpha_L0` -1.17 deg against about -1 deg, `cm_ac` -0.009 against about -0.01. Lift-curve
slope is not compared, because it cannot be read from the plots to better than the model's own error.
The inviscid panel result for NACA 0012, 6.86 per radian, matches the rule of thumb
`2 pi (1 + 0.77 t/c)`, which is a self-consistency check, not a cited value. These checks are in
`crates/acd-airfoil/tests/airfoil.rs`.

### Comparison with XFOIL (another model, not an experiment)

```console
$ acd airfoil compare --out out        # NACA 0012, 2412, 23012 at Re 3e6 and 6e6 -> out/comparison.csv
$ acd airfoil compare --naca 4412 --re 1e6 --xfoil-path /opt/xfoil/xfoil
```

`compare` runs the same section and Reynolds number through the XFOIL hook of `acd-tools` (the one behind
`acd tools run xfoil`) and prints the screening model next to it: `alpha_L0`, `cl_alpha`, `cm_ac`, `cd` at
`cl` 0.2 and 0.5 (XFOIL's by linear interpolation of its polar), and `cl_max`. XFOIL is run as a separate
program only (it is GPL-2+; nothing of it is copied or linked). The raw XFOIL polars are kept in
`out/xfoil_runs/`.

Run here with XFOIL 6.99 (Drela and Youngren, built from the source on the MIT XFOIL page; the Debian
`xfoil` 6.99 package crashes with a floating-point exception in the viscous solve on this machine),
inviscid-limit Mach 0, e^N 9, alpha -4 to 20 deg in 1 deg steps. The screening model used its default
laminar run `x_tr` 0.35. An asterisk marks an XFOIL sweep that ended before the lift peaked, so its `cl_max`
is a lower bound.

| NACA | Re | | alpha_L0 (deg) | cl_alpha (/deg) | cm_ac | cd at cl 0.2 | cd at cl 0.5 | cl_max |
|---|---|---|---|---|---|---|---|---|
| 0012 | 3e6 | screening | 0.00 | 0.1100 | 0.0000 | 0.00700 | 0.00868 | 1.50 |
| 0012 | 3e6 | XFOIL | 0.00 | 0.1112 | 0.0000 | 0.00531 | 0.00651 | 1.65 |
| 0012 | 6e6 | screening | 0.00 | 0.1100 | 0.0000 | 0.00614 | 0.00782 | 1.60 |
| 0012 | 6e6 | XFOIL | 0.00 | 0.1113 | 0.0000 | 0.00526 | 0.00611 | 1.80* |
| 2412 | 3e6 | screening | -2.15 | 0.1099 | -0.0520 | 0.00670 | 0.00725 | 1.59 |
| 2412 | 3e6 | XFOIL | -2.20 | 0.1091 | -0.0525 | 0.00553 | 0.00510 | 1.76 |
| 2412 | 6e6 | screening | -2.15 | 0.1099 | -0.0520 | 0.00584 | 0.00639 | 1.69 |
| 2412 | 6e6 | XFOIL | -2.18 | 0.1102 | -0.0523 | 0.00532 | 0.00515 | 1.88 |
| 23012 | 3e6 | screening | -1.17 | 0.1100 | -0.0087 | 0.00673 | 0.00779 | 1.55 |
| 23012 | 3e6 | XFOIL | -1.17 | 0.1127 | -0.0111 | 0.00593 | 0.00593 | 1.74 |
| 23012 | 6e6 | screening | -1.17 | 0.1100 | -0.0087 | 0.00587 | 0.00693 | 1.65 |
| 23012 | 6e6 | XFOIL | -1.18 | 0.1123 | -0.0109 | 0.00606 | 0.00537 | 1.83 |

This is a comparison of two models, and XFOIL is itself not exact (it is known to over-predict `cl_max` and
to give a laminar bucket on cambered sections, which the screening model has none of), so agreement or
disagreement here is not validation against experiment. What it shows: the zero-lift angle and `cm_ac` of the
two models agree to about 0.1 deg and 0.003 on these sections; `cl_alpha` is within 3 %; the screening `cd` is
between 3 % below and 32 % above XFOIL's at `cl` 0.2 and 24 to 42 % above at `cl` 0.5 (it has no drag bucket and
charges `cd0 + 0.008 (cl - cl0)^2`); and the screening `cl_max` is 9 to 11 % below XFOIL's.
The `cd` and `cl_max` correlations are the weakest part of the model, as stated above.

## Design

```console
$ acd airfoil design examples/airfoil/trainer_root.toml --out out
$ acd airfoil design --cl 0.6 --t-c-min 0.12 --t-c-max 0.14 --cm-min -0.06 --scr 4
```

The shape is a CST vector (default Bernstein order 5, 12 variables) started from a NACA section
(`start`). The angle of attack is solved so that the lift constraint holds exactly, and the
optimizer (the native SLSQP in `acd-opt`, finite-difference gradients) minimises

`cd~ = cd + c1 |cm|`   (Campbell, NASA TP-3260, Eq. 18, p. 16; `c1` is about 0.01)

subject to

- `t_c_min <= t/c <= t_c_max` (the structural depth, Campbell's maximum-thickness constraint),
- `cm >= cm_min` about the quarter chord (Campbell's one-sided "no more negative than" moment constraint),
- non-crossing surfaces, maximum camber `camber_max`, thickness position `x_t_max`, and optionally
  an estimated `cl_max >= cl_max_min`.

The camber and thickness-position limits are not in the paper. They stand in for Campbell's local
thickness and leading-edge radius constraints; without them this model, which charges nothing for
adverse pressure gradients, produces unrealistic reflexed shapes. `--scr N` runs the successive
constraint release strategy of the paper (pp. 15 to 17): the moment constraint starts at 0 and is
released in `N` steps toward `cm_min`, stopping at the first feasible minimum of `cd~`. Both the
equation and the SCR description were checked against rendered pages of the report. The command exits
non-zero, and says so, when the constraints cannot all be met.

Outputs in `--out`: `designed.dat` (coordinates), `design.csv` (metrics and CST coefficients) and
`polar.csv`. A design takes a few seconds.

### What this is and is not

Campbell's method is inverse: it builds a target pressure distribution from control points (his
Eq. 4 to 15), adjusts the control point levels to meet lift, wave-drag and moment constraints, and
drives an Euler solver with the DISC surface-curvature update (Eq. 1, 2) to the target. That needs a
transonic flow solver and is not reproduced here. What is implemented is his constraint set and
composite objective, and the SCR release strategy, applied as a direct optimisation over CST
parameters with the screening model as the analysis. Expect the resulting shape to be a sensible
starting point for XFOIL or CFD, not a finished airfoil. In the shipped example the optimizer drives
the pitching moment to about zero (a reflexed trailing edge) because `c1 |cm|` is the only price the
model puts on it, and the SCR sweep then stops after the first release step.

## In the app

Open **Project > Airfoil design** (also the **Airfoil design** button on the Propeller tab, which uses section
polars, and the command palette: Ctrl/Cmd+K, "airfoil"). It is a window like the Sync page rather than a
tab: it does not depend on the open project, and the tab bar is already full. Choose a NACA 4- or 5-digit
starting shape or paste CST coefficients (upper ; lower, leading edge first), set the design `cl`, the `t/c`
range, the `cm` floor and the Reynolds number (more limits are under "More limits"), and press **Run design**.
The design runs on a background thread (a few seconds). The window shows the start and designed shapes, the
start and design numbers, a table of every constraint with its limit and whether the start and the design
meet it (a violated start is amber, a violated design is red), the stated accuracy of the model, and
**Export .dat** (Selig coordinates; desktop: a file path field, Windows and macOS a save dialog; browser: a
download). The **Successive constraint release** switch (steps 3, 5, 8 or 12; the command line's `--scr`) sweeps the moment floor from 0 toward the chosen floor and adds a table of every floor tried; the sweep stops when `cd~` stops falling, so the design can end with a floor above the one you typed. The **Method** switch at the top changes to **Inverse (target Cp)**: paste a target (rows of `x/c, Cp upper, Cp lower`) or press **Fill** to make one from a NACA section at the angle of attack below it, optionally fit the angle of attack too, and press **Run inverse design**. The window draws the fitted section, the design Cp as thin lines on the wider target curves (-Cp up), the rms and largest mismatch, and **Export .dat**. The in-app help topic is
"Airfoil design (screening model)".

## Inverse design from a target pressure distribution

`acd airfoil inverse TARGET.csv --alpha 2 --out DIR` finds the section whose inviscid pressure distribution
matches a target. The file has one `x, cp_upper, cp_lower` row per line (CSV, `#` comments and a header line
allowed; at least 6 stations per surface, x/c from 0 to 1). `--fit-alpha` fits the angle of attack as well, `--order`
and `--start` set the CST order and the NACA starting shape, and `--demo-naca 4412` makes the target from a known
section so you can see it recovered. It writes `designed.dat` and `inverse_cp.csv` (target against design) and prints
the rms and largest Cp mismatch.

This keeps Campbell's idea (a target pressure distribution) but not his machinery: the shape is a CST vector, the
analysis is the incompressible panel method, and the fit is damped least squares (Levenberg-Marquardt) on the Cp
mismatch. It is not DISC, and it is incompressible and inviscid (no transonic or viscous targets). A target that no
section can produce, for example one that does not close or has the wrong circulation, is fitted as closely as
possible and the mismatch tells you how well.

Checked against the exact flow past a Joukowski airfoil (conformal map of the flow past a circle, Kutta condition at the
cusp; the numbers come from the map, nothing is tabulated). Run from the NACA 0012 start with the exact Cp at 2 degrees
as the target (`cargo test -p acd-airfoil inverse -- --nocapture`): the Cp mismatch falls from 0.26 rms to 0.006 rms,
the recovered surface heights agree with the exact section to 0.002 chord, and with the angle of attack fitted from a
start 2.5 degrees off at a true 3 degrees it returned 2.74. The panel method alone on the exact outline differs from
the exact Cp by about 0.03 to 0.05 rms, a nearly uniform offset, because the exact section has a zero-angle cusp
that a panel outline can only approximate. The target in that check is the same model's own kind of flow, so it shows
that the inversion works and how far the panel method is from an exact solution, not that a design performs in a
wind tunnel.

## Checking against real XFOIL in CI

The `tool smoke` workflow builds XFOIL 6.99 from the MIT-licensed source (`packaging/windows/build-avl-xfoil.sh`) and
runs the screening-model-against-XFOIL comparison above (NACA 0012, 2412, 23012 at Re 3e6 and 6e6) as a test. It fails
if `alpha_L0` or `cm_ac` differ by more than 0.3 deg or 0.01, `cl_alpha` by more than 6 percent, `cl_max` is not within
about 20 percent below to 5 percent above XFOIL, or `cd` leaves 0.85 to 1.6 times XFOIL: bounds looser than the numbers
reported above, so a regression fails and run-to-run drift does not. It runs weekly, on changes to the airfoil or tool
code, and on demand; it is not a required check because it downloads the XFOIL source from web.mit.edu. The test skips
when `xfoil` is not on the path.

## Not included (first slice)

Wave drag and transonic design, DISC and the Euler/boundary-layer pressure-target machinery above (the inverse above is an incompressible panel-method least-squares fit), glove and local-thickness
constraints, reflexed NACA 5-digit and 6-series sections, laminar-bucket and transition prediction,
post-stall behaviour, and wiring the designed section into a project or a propeller file (export the `.dat` and use `acd prop-polars --dat`). These are follow-ups for issue 188.
