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
`crates/acd-airfoil/tests/airfoil.rs`. XFOIL is not installed here, so no XFOIL comparison was run.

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

## Not included (first slice)

Wave drag and transonic design, the pressure-target machinery above, glove and local-thickness
constraints, reflexed NACA 5-digit and 6-series sections, laminar-bucket and transition prediction,
post-stall behaviour, and a UI tab or in-app help topic. These are follow-ups for issue 188.
