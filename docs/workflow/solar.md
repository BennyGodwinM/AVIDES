# Solar and HALE energy balance

Add a `[solar]` table (see [project file](../reference/project-file.md)) and the report gains a day and night energy balance of the sized aircraft at cruise power. It is report only: it never feeds the sizing or the optimizer.

## What is computed

1. **Sun**: extraterrestrial normal irradiance G_on = 1367 (1 + 0.033 cos(360 n / 365)) W/m2, Cooper's declination delta = 23.45 sin(360 (284 + n) / 365), zenith angle cos(theta_z) = sin(phi) sin(delta) + cos(phi) cos(delta) cos(omega) with omega = 15 deg per hour from noon, and day length N = (2/15) acos(-tan(phi) tan(delta)) (Duffie and Beckman, *Solar Engineering of Thermal Processes*, Ch. 1, Eqs. 1.4.1b, 1.6.1a, 1.6.5, 1.6.10, 1.6.11; that book is not in the project library, so check the equation numbers against your copy).
2. **Irradiance on the wing**: direct beam on a horizontal wing, G = G_on tau^(m p/p0) cos(theta_z), with the Kasten and Young (1989) air mass m, the ISA pressure ratio at the flight altitude and a placeholder clear-sky transmittance tau. Raymer 6th ed. Sec. 20.8 gives the qualitative rules this follows: output peaks at solar noon and falls off sinusoidally, latitude and season matter, altitude helps, and the projected area toward the sun counts.
3. **Cruise power**: level flight at the sized takeoff mass and wing area (or the overrides) with the polar of `[aero]`: P_thrust = W V / (L/D), P_elec = P_thrust / eta_drive + payload power + avionics power.
4. **24 h balance** in one-minute steps: the array (area = cell coverage times wing area, times cell and array efficiency) carries the load whenever it can, the surplus charges the battery, and every shortfall (the night and the dawn and dusk hours) is drawn from the battery. The energy margin is surplus times the round-trip efficiency over the discharge; the design closes when it is at least `required_margin`.
5. **Battery**: mass = discharge energy / (specific energy times usable fraction), the battery energy bookkeeping of Raymer Eq. 20.1. It is conservative because all shortfall hours are counted as one stretch. A fitted `battery_mass` is checked against that, and the night endurance it gives is reported.
6. **Array to close**: the array area, cell coverage and rated power (at 1000 W/m2) that just give the required margin, found by bisection.
7. **Season**: the same balance for twelve mid-month days, with the cell coverage each one needs, so the worst day of the year is visible.

## Mass budget

The array (`array_mass_per_area` times area) and the battery are compared with the **sized fuel mass**. Size the aircraft as a propeller design with one `fixed` mission segment that stands for the energy system (see `examples/solar_hale_uav.toml`); the fuel mass the sizing returns is then the budget. The takeoff mass is not re-sized from the result.

## Checks

Energy margin over 24 h, night endurance against the night length, required cell coverage at most 1, energy-system mass at most the sized fuel, cruise CL at most 0.9 CLmax, and the worst-day margin of the year (a warning only).

## Night speed and validation

Set `night_speed` to fly slower after sunset, as Solar Impulse 2 did (90 km/h by day, 60 km/h at night); the night load and the battery shrink with the power needed at the lower speed. `crates/acd-validation/tests/solar_impulse2.rs` checks the model against the published Solar Impulse 2 hardware (66 kW array, 633 kg and 154 kWh battery, four 13 kW motors; sources in the test header). The array rating matches to 2 percent. The model's night battery comes out 1.0 to 1.5 times the real pack, because it counts every deficit hour and has no glide descent; the drag polar is an assumption, since none is published.

`night_descent` adds the glide: gravity supplies `m g dh` of the night thrust energy over the dark hours, and the climb costs the same thrust energy from the array by day (it is added to the daytime load). Solar Impulse 1 flew from 28,500 ft down to 4,500 ft overnight (AvWeb, "Solar Powered Aircraft's Night Flight"). With 7,000 m of assumed descent the Solar Impulse 2 test needs 0.99 times the real pack (without it, 1.0 to 1.5). The climb is energy only: no climb-rate or power limit is checked.

## Limits

Steady level cruise at constant mass, altitude and speed. Horizontal array, direct beam only: no diffuse light, albedo, clouds or cell temperature derate, and no array ageing (Raymer: more than 1 percent efficiency per year). The battery is sized for energy, not for power or cycle life. No climb to altitude, no station-keeping wind margin, no fuel-cell option. All defaults are placeholders; Raymer warns that the Sec. 20.8 and Table 20.1 values are 2018 numbers.

Example: `examples/solar_hale_uav.toml`. Output: `solar.csv` with the balance, seasonal rows and checks.
