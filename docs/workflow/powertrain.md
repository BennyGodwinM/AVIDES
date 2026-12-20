# Electric and hybrid powertrain

Add a `[powertrain]` table (see [project file](../reference/project-file.md)) and the report re-sizes the aircraft three ways at the baseline wing loading and power loading: **all-electric**, **series hybrid** and **parallel hybrid**. It is report only: it never feeds the sizing or the optimizer. It needs a propeller project with a `[[mission]]`.

## What is computed

1. **Power on every leg.** Level flight with the polar of `[aero]`: thrust power P = D V = W V / (L/D) (Raymer 6th ed. Eq. 20.2), shaft power P / eta_p. Cruise legs use their speed and altitude, loiter flies the minimum-power point at sea level (CL^1.5/CD maximum, L/D = 0.866 of the maximum for a parabolic polar, Raymer 6th ed. p. 41), as the propeller loiter weight fraction does. Fixed, climb, combat and hover legs have no power model, so their shaft energy is the baseline fuel burned in that leg times the fuel heating value and the engine thermal efficiency (placeholders), scaled with mass.
2. **Battery.** Energy follows Raymer Eq. 20.1 (E = m_b E_sb eta_b2s / (1000 P_used)): battery mass = reserve times energy drawn from the pack over specific energy times usable fraction, or the power-limited mass if larger. eta_b2s is inverter times motor times gearbox efficiency (Raymer Ch. 20.10 quotes about 98 %, 95 % and 98 %). The fuel reserve factor of `[masses]` is applied to battery and fuel energy.
3. **Machines.** Motor, inverter and generator mass from specific power at the peak shaft power (baseline installed power per weight, or the highest leg power); cooling mass from the machine loss at peak. Hybrid engines keep the baseline engine mass per installed watt.
4. **Architectures.** All-electric: the battery supplies everything and the aircraft does not lose weight in flight (Raymer Ch. 20.11: no Breguet integration). Series hybrid: one electric drive, the battery supplies `battery_energy_fraction` of the energy and `battery_power_fraction` of the peak power, an engine and generator supply the rest (Raymer: the shaft to electric to shaft conversion loses 10 to 15 %). Parallel hybrid: the engine drives the propeller through the gearbox and the motor adds the battery share. Hybrids burn fuel, so their mass falls during the mission.
5. **Takeoff mass.** W0 = payload + f_s W0 + battery + motor + inverter + cooling + engine + generator + fuel, where f_s is the baseline empty mass without the engine over W0, iterated to a fixed point (the sizing logic of Raymer Eq. 20.11: batteries take the place of fuel). The change against the baseline fuel design is reported in kg and percent.
6. **All-electric swap.** The baseline airframe at its own takeoff mass with fuel and engine replaced by a battery and machines: Raymer Eq. 20.4, R = E_sb eta_b2s eta_p (L/D) (m_b / m) / g in SI (3.6 E_sb ... / g in km), with the usable fraction applied, at the first cruise leg's speed and altitude; endurance from Eq. 20.3 at cruise and at the minimum-power speed at sea level. Range counts cruise energy only (no climb allowance).

## Checks

Takeoff mass over baseline for each architecture, battery mass fraction at most 0.5 (a placeholder limit), hybrid engine load (largest average leg power over the engine rating) at most 1, and swap range over the mission cruise range at least 1. All are warnings: a heavier electric aircraft is information, not an error.

## Checking a known aircraft

Set `battery_mass` to fit the real pack in the swap case; the report then gives its range and endurance. `crates/acd-validation/tests/velis_electro.rs` does this for the Pipistrel Velis Electro (140 kg pack, 20 kWh, 170 km/h): the cruise endurance comes out at about 45 minutes against the published 50 minutes, which include climb and circuits. The drag polar, propeller efficiency and motor mass are assumptions because Pipistrel does not publish them; sources are in the test header.

## Sources and limits

Raymer Ch. 20 equations and typical drive efficiencies are from the project library; Hepperle's electric-aircraft range equation is not, so nothing is cited to it (Eq. 20.4 is the same level-flight form). Every other number is a placeholder: edit it. Limits: steady level legs, no state-of-charge control or cell limits, no cycle life, no thermal model beyond a cooling mass per kW, no propulsion-airframe integration or distributed-propulsion gains, no drag change from the larger fuselage volume.

Example: `examples/powertrain_trainer.toml`. Output: `powertrain.csv` with the baseline, each architecture, the legs of the all-electric case, the swap and the checks.
