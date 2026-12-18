# IR signature first look

Add an `[ir_signature]` table (see [project file](../reference/project-file.md)) and the report gains an IR signature section. It is report only and never feeds the sizing. The flight condition (altitude, Mach) defaults to the first cruise segment of the mission, the engine count to `[installation] engines`, and the sea-level static thrust and T/W of the sized design are shown for context. Everything else is an input, and every default marked PLACEHOLDER is an assumption to edit.

## What is computed

1. **Planck band intensity.** The blackbody exitance M(T) in a band [l1, l2] um is the integral of c1 / (l^5 (exp(c2/(l T)) - 1)) with c1 = 3.7418e8 W um^4/m2 and c2 = 14387.8 um K (Simpson in ln l). A grey source of emissivity e and projected area A radiates the net band intensity e A (M(T) - M(T_bg)) / pi in W/sr, against a background at the ambient (or given) temperature. The tests check the integral against the Wien displacement law (l_max T = 2897.8 um K) and the Stefan-Boltzmann total sigma T^4.
2. **Hot-metal tailpipe**: the nozzle exit area seen at the aspect angle, A cos(theta), at the tailpipe temperature (a fraction of the exhaust temperature).
3. **Exhaust plume**: a cylinder of the nozzle diameter and a length in diameters, projected area A cos(theta) + D L sin(theta), at a mean plume temperature with one effective grey emissivity. A real plume radiates in the CO2 and H2O gas bands (4.3 um CO2 in the 3 to 5 um band), so this is an order-of-magnitude estimate.
4. **Aerodynamic skin heating**: stagnation temperature Tt = T (1 + (gamma-1)/2 M^2) (Mattingly Eq. 1.1) and adiabatic wall temperature T_aw = T (1 + r (gamma-1)/2 M^2) with recovery factor r (0.89 turbulent, 0.85 laminar; PLACEHOLDER, not in the books). The heated skin area seen by the sensor is an input; omit `skin_area` for no skin term.
5. **Detection range.** The irradiance at range R is I exp(-beta R) / R^2, with beta the band extinction coefficient in 1/km. The detector needs it at least `snr` times the noise-equivalent irradiance `nei_w_m2`. The range is solved by bisection and shown with and without the atmosphere. `max_detection_range_km` adds a warning check per band.

Raymer Sec. 8.5 (Infrared detectability) and Mattingly Sec. 10.3.2.4 discuss the signature qualitatively (skin heating, plume mixing, hidden nozzles); neither gives the radiometry, which is standard physics.

## Limits

No reflected sun or earthshine, no sky or ground background model beyond a single temperature, no plume band model (grey emissivity only), no sensor optics or false-alarm statistics, one aspect angle. Replace the extinction coefficients with values from an atmospheric model (for example MODTRAN) for the actual path.

Example: `examples/ir_signature_fighter.toml`. Output: `ir_signature.csv` with the temperatures, band intensities, detection ranges and checks.

In the desktop and web app the **Design studies** tab (`acd-ui studies`) shows this report and adds a starter `[ir_signature]` table with one click; see [the UI reference](../reference/ui.md#design-studies-tab).

In the app, every `[ir_signature]` input, including the detector bands, is editable in place: open **Inputs** on the infrared card of the Design studies tab and the report re-solves as you type.
