# Carrier and austere-field operations

Add a `[carrier]` table (see [project file](../reference/project-file.md)) and the report gains a carrier section. It is report only and never feeds the sizing. It uses the sized takeoff mass, wing area and thrust (or power), `[aero]`, and the [`[landing_gear]`](landing-gear.md) report when there is one. Raymer's carrier and soft-field data are mostly charts, so the chart values are inputs and the example values are PLACEHOLDERS.

## What is computed

1. **Catapult takeoff** (Raymer Sec. 5.3 (Catapult Takeoff), Eq. 5.10): the airspeed leaving the catapult is the end speed plus the wind over deck plus the speed gained from thrust (3 to 10 kt) and must exceed the takeoff stall speed by 10 %. The maximum wing loading is 0.5 rho (V_end + V_wod + dV)^2 CLmax / 1.21 with rho = 1.13 kg/m3. The report also gives the end speed needed at your wind over deck and the minimum wind over deck at your end speed (negative means none needed; Navy specifications often ask for zero or less). A lift-coefficient margin of 15 % (1.18) corresponds to `launch_speed_margin = 1.0863`. The end speed against weight is Raymer Fig. 5.5, a chart: read it and set `catapult_end_speed`.
2. **Wind over deck**: `ship_speed + headwind`, or `wind_over_deck` directly (20 to 40 kt with the carrier turned into the wind).
3. **Arrested landing** (Raymer Sec. 5.3 (Arrested Landing, p. 134)): approach speed is 1.2 times the landing stall speed and equals touchdown speed. The engaging speed is the approach speed minus the wind over deck. Raymer Fig. 5.6 limits the landing weight of the standard arresting gears; enter one point of it as `arresting_limit_mass` and `arresting_limit_speed`.
4. **Sink rate and stroke** (Raymer Sec. 11.4 (Shock Absorbers)): the approach sink rate is V_app sin(glideslope) and is checked against the gear capability (default 20 ft/s, the carrier requirement; others 10 ft/s). The vertical energy 0.5 m V_v^2 (Eq. 11.8) is reported, the stroke rule of thumb (inches about the sink speed in ft/s) is compared with the `[landing_gear]` `strut_stroke`, and the overturn angle with the 54 deg limit for carrier aircraft (Raymer Sec. 11.3).
5. **Deck-run takeoff and soft-field ground roll** (Raymer Sec. 17.8, Eqs. 17.100 to 17.104): the distance is the integral of V dV / a with a = g [T/W - mu - rho V^2/(2 W/S) (CD - mu CL)], evaluated numerically, with the thrust at 70 % of the liftoff speed. Liftoff is at 1.1 times the stall speed and the rotation distance is `rotation_time_s` times the liftoff speed. A deck run starts at the wind over deck and is measured over the deck, with mu = 0.03 (hard runway, Raymer). The unprepared surface uses your `rolling_friction`; Table 17.1 lists hard turf 0.05, firm dirt 0.04, soft turf 0.07 and wet grass 0.08 (the scan is garbled: check). The hard-runway roll is shown for comparison. If thrust cannot overcome mu W plus drag the roll is reported as n/a and the check fails.
6. **Flotation**: the tire inflation pressure (from `[landing_gear]` or `tire_pressure_kpa`) is compared with an allowable pressure `psi_per_cbr` x CBR, and the CBR needed is reported. The factor is a PLACEHOLDER because no book here gives the CBR chart. Roskam Part V quotes design CBR values of 3 to 5 for fighters and 12 for transports. Roskam Part IV Table 2.3 surface pressures stay in `[landing_gear]`.

## Limits

Not modelled: catapult force and bridle, arresting-gear energy and cable dynamics, deck motion, burble, ramp strike, bolter (go-around) with one engine out, thrust reverse, and ESWL or ACN/PCN. Placeholders: `psi_per_cbr`, `glideslope_deg`, `landing_mass_fraction`, `thrust_speed_gain` and all chart values.

Example: `examples/carrier_trainer.toml`. Output: `carrier.csv` with speeds, distances, flotation numbers and checks.

In the desktop and web app the **Design studies** tab (`acd-ui studies`) shows this report and adds a starter `[carrier]` table with one click; see [the UI reference](../reference/ui.md#design-studies-tab).

In the app, every `[carrier]` input is editable in place: open **Inputs** on the carrier card of the Design studies tab and the report re-solves as you type.
