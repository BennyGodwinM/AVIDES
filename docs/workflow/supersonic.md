# Supersonic first look

Add a `[supersonic]` table (see [project file](../reference/project-file.md)) and the report gains a supersonic section. By default it is report only: the wing area comes from the sized design (or `ref_area`). Set `feed_constraints = true` to feed the wave drag into the constraint diagram (below).

## What is computed

1. **Sears-Haack body** (Raymer Sec. 12.5.9, Eqs. 12.42 to 12.44): the minimum-wave-drag closed body of a given length and volume has area A_max [1 - (2x/l)^2]^1.5 and volume 3 pi A_max l / 16. Its wave drag is (D/q) = (9 pi / 2) (A_max / l)^2.
2. **Aircraft wave drag** (Eq. 12.45): (D/q)_wave = E_WD [1 - 0.386 (M - 1.2)^0.57 (1 - pi Lambda_LE^0.77 / 100)] (D/q)_Sears-Haack, with the inlet capture area taken out of A_max and the length l reduced by any constant-area portion. If the maximum cross-section is far behind the midpoint (more than 60 % of the length here, a placeholder: the book gives no number), l is twice the nose-to-maximum distance. E_WD is 1.0 for a perfect Sears-Haack body, 1.8 to 2.2 for a typical supersonic fighter, bomber or SST and 2.5 to 3.0 for a bumpy distribution. Raymer notes the 0.386 seems optimistic and 0.2 gives better results (`decay_coeff`).
3. **Area-rule check**: your cross-section table is compared with a Sears-Haack body of the same length and volume: RMS and largest area deviation, the number of bumps, where the maximum sits and how much larger A_max is than the ideal body's. Smooth the distribution and, above all, lower A_max (the term is squared); the usual way is to pinch the fuselage at the wing, "coke-bottling".
4. **Mach drag-rise table**: wave drag coefficient and CD0 against Mach. The points follow Raymer Fig. 12.32: Eq. 12.45 at Mach 1.2, the same at 1.05, half of it at Mach 1.0, a rise of 0.002 at the drag-divergence Mach `mach_dd`, and the start of the rise 0.08 below it. The curve between those anchors is a simple fairing (placeholder shape). The ideal Sears-Haack body of the same volume is listed alongside.
5. **CD0 buildup** (Eq. 12.41): CD0 = sum(Cf Swet)/Sref + CD_misc + CD_L&P + CD_wave, with no form or interference factors (the pressure drags are in the wave drag). The first three terms are inputs.

## Area-rule optimization

Add `[supersonic.optimize]` and mark in each section row how much of the area is `wing` (wing, tails, nacelles: fixed) and the smallest `min_body` area the body may take (cockpit, duct, engine, fuel). AVIDES then reshapes the body area, at the same length, the same total volume and the same wing, to minimize the zero-lift wave drag, and prints the baseline and optimized `(D/q)`, the same-volume Sears-Haack value (the lower bound), the equivalent `E_WD` of each (paste it into `ewd`), and the optimized body area per station (the coke-bottle).

The drag is the slender-body (von Karman) integral `D/q = -(1/2 pi) Int Int S''(x) S''(xi) ln|x - xi| dx dxi` of the Fourier-fitted area `S(t) = sum A_n sin(n t)`, `x = (l/2)(1 - cos t)`, evaluated exactly as a quadratic form in the `A_n`; the optimum is a small quadratic program with the volume, closed nose and tail and the `min_body` limits as constraints. Validation: the Sears-Haack body gives Raymer's Eq. 12.44 exactly; the form was also checked against a direct numerical double integral (unit tests in `crates/acd-vehicle/src/wavedrag.rs`). The fit residual is reported; a blunt base (area not zero at the tail) is smoothed by the fit.

## Feeding the constraint diagram

With `feed_constraints = true`, the Mach drag table adds its wave-drag coefficient to the drag of every cruise, turn, climb and specific-excess-power constraint, at that constraint's own Mach number (takeoff, landing and stall conditions are untouched). The coefficient is `D/q` over the wing area, and the wing area is what the sizing returns, so AVIDES solves, adds the drag, and solves again until the wing area settles (a note in the results lists the constraints and the added `CD`). Your `[aero]` CD0 should therefore be the subsonic value without wave drag, since the table's rise is added on top, and `cd_friction`, `cd_misc` and `cd_leaks_protuberances` are not added (they belong to the supersonic CD0 buildup, not the wave term). With `feed_optimized = true` the optimized body's E_WD replaces `ewd`, so you can see in the diagram what the area-rule optimization buys. In the example the Mach 1.2 condition goes from 0.34 to 0.84 thrust loading and the optimized body brings it back down. The Python/OpenMDAO optimizer does not read this yet; the constraint diagram and `acd run` do.

## Limits

Placeholders are marked: `ewd`, `mach_dd`, the friction and miscellaneous terms and the geometry of the example. `mach_dd` comes from Raymer Eq. 12.46 and Figs. 12.29 and 12.30, which are not digitised here. One normal-cut area table is the Mach 1 view; at higher Mach the cuts are Mach planes at different roll angles and the Harris wave drag code averages them (Raymer Fig. 12.28). Linear theory is not valid transonically, so the Mach 0.8 to 1.2 range is a rule-of-thumb sketch. Wave drag due to lift, base drag and inlet spillage are not modelled. The constraint diagram uses it only with `feed_constraints`; the Python MDO engine does not use it yet.

The full design report (`acd run --full`, chapter 8 Aerodynamics) carries the same results as section 8.1 with the Mach drag and area-distribution plots.

Example: `examples/supersonic_fighter.toml`. Output: `supersonic.csv` with the geometry, area-rule table, Sears-Haack drag, Mach table and checks.
