# Weight and balance

Add a `[balance]` table (see [project file](../reference/project-file.md)) and the report gains a weight and balance section with the CG envelope. It never feeds the sizing.

## What is computed

1. **CG of a loading state**: x_cg = sum(W_i x_i) / sum(W_i) (Roskam Part II Table 10.1b; Raymer Sec. 15.3). Empty weight is split into groups by fraction of the sized empty weight; crew and payload are fractions of `masses.payload` or absolute masses; fuel is split over tanks that burn in the listed order. Each item sits at a fuselage `station` or at a `mac_frac` of the MAC.
2. **Loading sequence**: empty weight, operating weight empty (crew), each payload item, full fuel (takeoff), fuel burned to landing, and the ferry case.
3. **Envelope**: every state with the crew on, any subset of payload items and fuel at full, 75, 50, 25 and 0 percent of usable fuel burned, the reserve, and dry tanks, plus the bare empty weight. The shaded polygon in the HTML report is the convex hull of these states in the (CG, weight) plane, the weight-c.g. excursion diagram of Roskam Part II Fig. 10.2 and Raymer Fig. 15.1.
4. **Aft limit**: x_np minus the class minimum static margin from `[stability]` (Raymer Eqs. 16.9 to 16.11).
5. **Forward limit**: longitudinal trim at the approach lift coefficient with the tail at its most negative lift (Raymer Sec. 16.3, Eq. 16.7): x_cg = x_acw + (-Cm_w + eta_h (S_h/S) CL_h (x_ach - x_acw)) / CL. `cm_wing` and `tail_cl_min` are placeholders you should replace. `forward_limit_mac` and `aft_limit_mac` override either limit.

## Checks

The most forward and most aft CG are compared with the limits (a violation is a failure), the usable range must be positive, and the total CG travel is flagged above 0.32 MAC (largest range in Roskam Part II Table 10.3, jet transports).

## Limits

Pitch plane only. No vertical or lateral CG, no gear tip-over or nosewheel-load check, no CG shift from gear retraction, sweep or stores release. Raymer also lists nosewheel rotation, pull-up, trim drag and slapdown loads as forward limits and directional stability or spin recovery as aft limits: these are not modelled. Without `[stability]` you must give the MAC and the limits yourself.

Example: `examples/balance_light.toml`. Output: `balance.csv` with the loading sequence, extremes, limits, envelope polygon and checks.
