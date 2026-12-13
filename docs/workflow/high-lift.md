# High-lift system and CLmax buildup

Instead of typing `cl_max_takeoff` and `cl_max_landing`, add a `[high_lift]` table and the tool builds them up from the flap and slat geometry. It also gives the flap drag that goes into `delta_cd0_takeoff`. The method is the conceptual-design one in Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed., Chapter 12; calibrate it against test data for a similar flap geometry when you have any.

```toml
[high_lift]
from_high_lift = true       # false (default): report only, the [aero] values are used
flap_type = "double_slotted"  # none, plain, split, slotted, fowler, double_slotted, triple_slotted
flap_chord_ratio = 0.30     # cf/c
flap_span_fraction = 0.65   # flapped wing area over reference area defaults to this
deflection_takeoff_deg = 20
deflection_landing_deg = 45
extended_chord_ratio = 1.25 # c'/c for Fowler, multi-slotted flaps and slats
le_device = "slat"          # none, fixed_slot, le_flap, kruger, slat
sweep_deg = 25              # quarter-chord sweep
cl_max_section = 1.7        # optional airfoil clmax
```

Optional keys: `flapped_area_fraction`, `le_span_fraction`, `hinge_sweep_deg` (default the quarter-chord sweep) and `cl_max_section`. See `examples/high_lift_transport.toml`.

## What is computed

| Item | Equation |
|---|---|
| Clean wing CLmax (only with `cl_max_section`; otherwise `aero.cl_max_clean`) | 0.9 clmax cos(sweep c/4), Raymer Eq. 12.15 |
| Flap and LE-device increment | dCLmax = 0.9 dclmax (Sflapped/Sref) cos(sweep hinge), Eq. 12.21 with Table 12.2 |
| Zero-lift angle shift (report only) | Eq. 12.22, with -15 deg (landing) and -10 deg (takeoff) section values |
| Flap profile drag | dCD0 = F_flap (cf/c) (Sflapped/Sref) (delta - 10), Eq. 12.61; F_flap 0.0144 plain and split, 0.0074 slotted types |
| Flap induced drag (report only) | dCDi = k_f^2 dCL^2 cos(sweep c/4), Eq. 12.62; k_f 0.14 full span, 0.28 half span |

Table 12.2 section increments: plain and split 0.9, slotted 1.3, Fowler 1.3 c'/c, double slotted 1.6 c'/c, triple slotted 1.9 c'/c; leading edge: fixed slot 0.2, LE flap 0.3, Kruger 0.3, slat 0.4 c'/c. Raymer says takeoff settings give 60 to 80 % of the landing increment; the tool scales the landing increment by sqrt(delta/delta_opt) (capped at 1), with delta_opt 60 deg for plain and split flaps, 40 deg for slotted and Fowler and 50 deg for double and triple slotted. That scaling rule, the optimum deflections and the default c'/c = 1.2 are placeholders, not book values.

## How it feeds the sizing

With `from_high_lift = true` the buildup replaces `aero.cl_max_takeoff` and `aero.cl_max_landing` (and `cl_max_clean` when `cl_max_section` is given) and adds the takeoff flap drag to `aero.delta_cd0_takeoff`, so keep that value for gear and other drag only. The layout factors and the optimizer's geometry scaling then apply on top, exactly as for typed values. With `from_high_lift = false` (default) nothing changes in the sizing; the buildup is still shown in the full report under Aerodynamics. The flap induced drag and the landing flap drag are reported but not used by the constraints, which carry only a takeoff CD0 increment.

## Limits

Subsonic, power-off. Blown and powered lift is modelled through the layout lift system. The flapped area fraction is taken as the span fraction unless given. Eqs. 12.61 and 12.62 are image-only in the library's text copy of the book, so their forms were not checked against a rendered page; the constants and deflection ranges quoted in the surrounding text match.
