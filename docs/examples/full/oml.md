# Layout and OML of the fighter and the airlifter

{bdg-info}`partial` This page runs the layout engine of [`acd-oml`](../../theory/oml.md) on two of the
long examples, [the lightweight fighter](fighter.md) and [the tactical airlifter](airlifter.md), with no
overrides. The numbers are printed by the crate's tests (`cargo test -p acd-oml --test doc_report -- --nocapture`;
`docs/tools/oml_report.py` stores them under `docs/_generated/oml/`), not typed in. The `acd oml` command
([PR 151](https://github.com/BennyGodwinM/Constraint-Optimization/pull/151)) will print the same parameters
in `oml-report.md`.

:::{note}
The two aircraft are examples with plausible textbook-flavoured inputs, not real aircraft. What the page shows
is how the stages of the layout turn the sizing result into dimensions, and which checks flag a problem.
:::

## The fighter

The sizing result (see [the fighter example](fighter.md)) is a 4,427 kg aircraft with a 12.71 m² wing and a
38.4 kN installed afterburning low-bypass turbofan. The layout reads these inputs:

```{literalinclude} /_generated/oml/fighter-facts.txt
:language: text
```

The report, as the layout produces it:

```{literalinclude} /_generated/oml/fighter.txt
:language: text
:caption: docs/_generated/oml/fighter.txt
```

How each stage got there:

* **Class and Mach numbers.** A jet whose highest constraint Mach number is 1.2 is inferred as a *jet
  fighter*. The cruise Mach is 0.85 (mission), the dash 1.2.
* **Wing.** Because $M_\text{max} \ge 1.2$ the supersonic rule applies: the Mach angle is
  $\mu = \arcsin(1/1.2) = 56.4^\circ$, the leading-edge sweep $0.75\,(90 - 56.4) = 25.2^\circ$, which with
  aspect ratio 3.5 and taper 0.337 gives $18.2^\circ$ at the quarter chord. Thickness is 5 % for
  $M_\text{max} \ge 1.2$. The section is symmetric, `NACA 0405`. The span is
  $\sqrt{3.5 \times 12.714} = 6.67$ m. The Korn $M_{DD} = 0.83$ in the report is formed from this 5 % thickness and
  does not apply to the supersonic wing; it is listed for completeness.
* **Fuselage.** Table 6.3 gives $L = 0.389 \times 4427^{0.39} = 10.28$ m for a jet fighter, the engine is buried, and the section
  is the larger of the fineness-ratio diameter and 1.15 engine diameters (the 0.65 m engine, from $0.0033\sqrt{T}$).
* **Tail.** With $C_\text{HT} = 0.40$ and the tail arm of 2.854 m, $S_\text{HT} = 0.40 \times 2.062 \times 12.714 / 2.854 = 3.67$ m²
  (Eq. 6.28). The vertical tail is sized with the same arm, so its recomputed coefficient is 0.085, below the
  Table 6.4 value of 0.09, because the fin's own arm is a little shorter than the horizontal tail's.
* **Fuel.** 757 kg at 800 kg/m³ plus 3 % is 0.975 m³; the wing tank holds only 0.326 m³ of it (a 5 % thick, low-aspect-ratio wing), so
  0.649 m³ is in a fuselage tank.
* **Balance.** The wing root leading edge lands at 5.06 m (49 % of the length). The neutral point is at 6.10 m, the aft CG at
  5.98 m: the static margin is 5.8 % of the 2.06 m MAC. The target was 5 %. The wing was placed for 5 %, and the final
  figure is evaluated again after the area rule narrowed the fuselage (which moves the neutral point), so the two differ by 0.8 points.
  The forward CG (empty with crew and with fuel) is 16.8 % margin, so the CG range is only 0.23 m.
* **Area rule.** Applied because the dash Mach is 1.2: the fuselage is waisted to the 80 % limit of the section area
  (the minimum scale is 0.800, the clamp), and the rms deviation from the Sears-Haack body is still 15 % of the peak
  area. The waist limit is reached and the match is still loose: the layout is a first-look contour, not a tuned area distribution.
* **Gear.** The nose gear takes 9 % of the weight at the aft CG and 13.5 % at the forward CG; the tipback margin is 23.9 deg
  against 15 deg needed, the overturn angle 57 deg against the 63 deg limit, so no gear note is raised.

## The airlifter

The sizing result ([the tactical airlifter](airlifter.md)) is 56,334 kg with an 88.6 m² wing, 219 kN installed thrust
and a 20 t payload.

```{literalinclude} /_generated/oml/airlifter-facts.txt
:language: text
```

```{literalinclude} /_generated/oml/airlifter.txt
:language: text
:caption: docs/_generated/oml/airlifter.txt
```

* **Class.** There is no class in the project, so a jet above 20 t becomes a *jet transport* (the inferred class has the payload
  density of passenger transports, 115 kg/m³, not the 170 kg/m³ of a military cargo aircraft; set `class = "mil_cargo_bomber"`
  to change it).
* **Wing.** The cruise Mach is 0.72 and the cruise lift coefficient 0.67. The layout steps the sweep until Korn's
  $M_{DD}$ reaches $0.72 + 0.02$: $\Lambda_{c/4} = 26.5^\circ$ gives 0.741, at 11 % thickness. (The $C_L$ comes from a fixed
  cruise density of 0.4 kg/m³, not from the mission altitude, so treat it and the sweep as rough.) Raymer Table 4.2 gives a low-wing dihedral of 5 deg; the section is
  `NACA 6411` for a section lift coefficient of 0.84.
* **Fuselage length.** Table 6.3 would give $0.287 \times 56334^{0.43} = 31.7$ m. The report says **46.7 m**: the
  compartments need more. 20 t of cargo at 115 kg/m³ is 172 m³ of payload bay, which at 62 % of the
  cross-section area needs more length than the fit offers. The compartment sum sets the length, not the table.
* **Engines.** The example is a four-engine aircraft, but the layout does not read the engine count from the
  project: it infers two engines from the 219 kN total (jet transports default to two). The report therefore shows two
  high-bypass engines of 110 kN each, fan diameter $0.0048\sqrt{109\,700} = 1.59$ m, under the wing. Set `n_engines = 4` in `[oml]` for
  four 55 kN engines (fan 1.12 m); the wing, fuselage and gear notes stay the same (the aft margin is again 10.0 %, the
  forward-CG margin 82 %, and the nose gear again carries more than 20 %, 23 %).
* **Tail.** $C_\text{HT} = 1.0$ and an arm of 21.1 m give 14.4 m²; the vertical coefficient comes out at 0.089 against
  the 0.09 table value.
* **Fuel.** 10.5 t needs 13.5 m³; the wing tank holds 9.6 m³ and 3.9 m³ goes in the fuselage.
* **Balance and a flagged problem.** The aft CG (empty plus fuel) has the target 10 % margin, but the forward cases are far forward:
  the payload is carried well forward of the wing's mean chord, so the margin at the forward CG is 79 % of MAC. The CG range is
  2.4 m, 0.7 of the MAC: much wider than an aircraft can trim. The report prints the cases but does not fix them. To fix it, move the
  payload bay (a longer aft fuselage), or accept it as a result that shows the aircraft needs a different arrangement.
* **Gear.** The check fails: the nose gear carries 22 % at the forward CG (the check threshold is 20 %), so the report has
  `ok = false` and a note ("main gear too far aft"). It is a consequence of the wide CG range above.
* **Area rule.** Not applied (dash Mach 0.72 is below 0.95); the analysis is in the report but the fuselage is not waisted.

Setting `class = "mil_cargo_bomber"` in `[oml]` (aspect ratio 8, tail volumes 1.0 and 0.08, payload density 170 kg/m³)
changes the span to 26.6 m, the fuselage to 47.0 m and the static margins at the forward CG to 68 %, but does not remove
the nose-gear note or the wide CG range: those come from the payload position, not the class.

## What to learn from it

* The fighter shows a layout in which every check passes; the 0.8-point static-margin difference and the area-rule
  clamp are what a "pass" looks like at this fidelity.
* The airlifter shows the layout doing its job as a check: the sizing result is fine, the geometry that comes out of
  it has a CG problem that the sizing could not see.
* Both are first guesses. Use `[oml]` overrides ([reference](../../reference/oml-table.md)) to explore a different wing
  position, tail or class, and the STL, STEP or OpenVSP export to take the geometry to a CAD or CFD tool.
