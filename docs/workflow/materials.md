# Materials trade

Add a `[materials]` table (see [project file](../reference/project-file.md)) and the report gains a materials trade. It is report only and never feeds the sizing or the constraint diagram. It takes the sized takeoff mass and wing area, then runs the first-pass structural sizing of [`[structures]`](../reference/project-file.md) once per material: the wing box (spar-cap bending material times the non-optimum factor, webs and torsion skin if enabled) and the fuselage shell. Without a `[structures]` table its defaults are used, and the limit load factor comes from `[loads]` or `[structures] n_limit`.

## Material table

Aluminum 2024 and 7075, Ti-6Al-4V, steel (4130), CFRP quasi-isotropic, CFRP unidirectional and GFRP E-glass. Each has a density, tension ultimate and yield allowable, modulus and relative cost (aluminum 2024 is 1.0). Composites have no yield: the yield allowable is taken as Ftu divided by the ultimate factor, so the ultimate case governs, and their allowable is a design allowable (notches, moisture and temperature knock-downs included).

Sources: metals from Raymer 6th ed. Table 14.3 (density, Ftu, Fty and E); composite density and unidirectional modulus from Raymer Table 14.5. Those values were read from the OCR text of the books, not from a rendered page, so check them against the printed tables. **Every relative cost, the composite allowables and the whole quasi-isotropic laminate row are PLACEHOLDERs.** Niu's airframe books are cited by Torenbeek but are not in the project library, so nothing is taken from them. Raymer Chapter 18 (cost) has no per-material prices.

## What is reported

For every material: wing box, fuselage shell and structure mass, the structure as a fraction of takeoff mass, the change against the baseline, the takeoff-mass change, and the cost index (mass times relative cost over the baseline's). With `baseline_cost_per_kg` the cost delta is also given in currency units.

The takeoff-mass change treats the structural mass change as dead weight (Raymer Ch. 19 growth-sensitivity trade studies): with the other fractions fixed the sizing closure gives dW0 = dM W0 / W_payload. That growth factor is printed and can be overridden with `growth_factor`. It is a first-order value; the statistical regressions are not re-closed.

## Limits

Strength and stiffness first look only: no fatigue, damage tolerance, joints and fittings, lightning protection, corrosion, temperature limits or manufacturing cost model (tooling, autoclave, learning curve). The laminate layup is not designed, and the `[structures]` non-optimum factors and buckling stress cap are applied unchanged to every material.

Example: `examples/materials_light.toml`. Output: `materials.csv` with the properties, masses, takeoff-mass changes and costs.
