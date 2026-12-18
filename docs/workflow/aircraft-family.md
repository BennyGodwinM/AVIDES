# Aircraft families

A family shares a wing, an engine and systems across a stretch or shortened fuselage. Add a `[family]` table with `[[family.variant]]` entries and the solve evaluates every variant against the sized base design.

## What is computed

For each variant:

1. Payload = `masses.payload` + `payload_delta` + `seats_delta` x `payload_per_seat`.
2. A fuselage `stretch` adds structure mass `f_fus x M_empty x (((L + dL) / L)^n - 1)` (placeholder `f_fus = 0.25`, `n = 1`). It is carried like payload in the weight closure.
3. The variant is closed with the project weight model and mission (the Raymer Ch. 6 and Roskam Part I Ch. 2 fuel-fraction sizing used for the base).
4. The **dedicated** reference keeps the base W/S and T/W, so wing area and thrust scale with the variant weight.
5. With `shared_wing = true` the wing area (and span, so the aspect ratio and polar) stays that of the base. W/S becomes `W0 g / S_base`, the closure is iterated to a fixed point, and the required T/W is read from the constraint diagram at that W/S. The report flags a W/S above the stall or landing limit.
6. With `thrust_scale = k` the installed thrust or power is `k` times the base value (a fixed-size engine; Raymer Ch. 3 "rubber" vs "fixed-size" engines). The available T/W `k T / (W0 g)` is compared with the required one.
7. Commonality fraction = shared-parts mass over variant empty mass. Shared parts: the base wing mass for a shared wing, the base engine mass when `thrust_scale = 1`, and `common_systems_fraction` of the base fixed mass.
8. The performance penalty is the takeoff-weight and fuel change of the variant relative to its dedicated design.

Output: a table in `acd run`, the HTML report, `solution.json` (`family`) and `family.csv` (with `--out`). Example: `examples/family_utility.toml`.

## Inputs

```toml
[family]
fuselage_length = "9.5 m"
common_systems_fraction = 0.5   # placeholder

[[family.variant]]
name = "Stretch, shared wing"
stretch = "1.5 m"
seats_delta = 3
shared_wing = true
thrust_scale = 1.15
```

## Limits

Report only: the design point and `solution.design` are the base's. The stretch mass law, the systems sharing and the payload per seat are PLACEHOLDER values to calibrate; no book gives them. Raymer Ch. 23 (Derivative Aircraft Design) discusses derivative families qualitatively, without equations. The wing loads and structure of a stretched shared wing are not re-checked, and landing-gear and tail-down angle limits on a stretch are not modelled. Not in the Python OpenMDAO engine (the key is accepted and ignored there).

In the table, `W0 pen %` and `fuel pen %` are the penalty of each variant against the same variant designed dedicated (its own wing and engine at the base wing loading and thrust-to-weight); `common %` is the share of the variant's empty mass shared with the base.
