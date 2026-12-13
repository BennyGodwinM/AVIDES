# OpenMDAO analysis tools

Higher-fidelity analyses built on OpenMDAO packages. They run on the sized design point (wing area and
masses from the optimizer) and take their planform from `[tools.inputs]`, the same table the external tools
(SU2, ASWING, CalculiX) use, so one set of numbers drives every tool.

```
python -m acd_mdo --tools                       # which tools are installed
python -m acd_mdo --tool oas project.toml       # run one, print a summary (--json for everything)
```

The Windows bundle ships the packages; elsewhere install `python/requirements-analysis.txt`.

## OpenAeroStruct (`oas`)

Coupled vortex-lattice aerodynamics and a tube-beam wing structure, two load cases: 1 g cruise at the first
cruise segment's Mach and altitude, and a manoeuvre at `max_load_factor` with the yield limit divided by
`safety_factor`. Unless `optimize = false` it optimizes twist and structural thickness for minimum fuel burn
(jets) or structural mass, with lift equal to weight at both points.

It reports the cruise polar split into induced, viscous and wave drag, the span efficiency and the induced
factor k1 (to compare with `aero.k1`), the aeroelastic deflection, and a wing mass per unit area to compare
with `masses.wing_mass_per_area`. The values under `suggest` can be pasted into the project.

```toml
[tools.inputs]
aspect_ratio = 8.0
taper = 0.35
sweep_le_deg = 30.0
thickness_ratio = 0.12

[tools.oas]
material = "aluminum"     # aluminum | steel | titanium | cfrp, or E, G, yield_stress, density
num_y = 15                # spanwise panels per half wing (odd)
max_load_factor = 2.5
safety_factor = 1.5
objective = "fuel_burn"   # or structural_mass
```

Limits to know: the tube beam is a lower bound on wing mass (no ribs, spars or buckling), so the OAS mass is
usually well below a statistical estimate. Span efficiency above 1 on a coarse mesh is a vortex-lattice
discretisation effect; raise `num_y` to see it approach 1. The viscous drag is OAS's own flat-plate
estimate, and the rest of the aircraft's drag defaults to 70 % of the sizing CD0 (`cd0_other`).

<<<<<<< HEAD
## OpenConcept (`openconcept`): electric and hybrid-electric propulsion

**Screening estimate.** It answers "could a battery-electric or series-hybrid powertrain fly this mission, and
roughly what does it do to the takeoff mass?", not "here is the electric aircraft". Propeller projects only.

The project is sized with its own engine first. The tool then replaces the powertrain with a battery, an
electric motor (and, for a hybrid, a generator and engine) and flies the mission with OpenConcept's
`BasicMission` (climb, cruise and descent as steady flight, with throttle solved from the force balance and the
motor and state-of-charge battery components from `openconcept.propulsion` / `openconcept.energy_storage`).
Drag is the project polar (`cd0`, `k1`, `k2`); propeller efficiency is `propulsion.eta`.

It reports, at the project's takeoff mass (`at_project_tow`): the bus and battery energy, the battery mass
(energy-limited or power-limited), the motor shaft power and mass, and whether the mass freed by removing the
fuel and engine is enough (a "drop-in" check). With `resize = true` (default) it also closes the weight loop
(`resized`): payload, the wing and fixed mass fractions and the wing loading stay at the project's values, the
battery, motor (and generator, engine, fuel) are re-sized at each takeoff mass, and the result is the
takeoff mass, its delta against the fuel-burning sizing, or "does not close" when the battery mass grows faster
than the aircraft can carry it. For a hybrid (`degree_of_hybridization` below 1) it adds the fuel burn, compared with
the fuel the project needs for the same cruise and loiter segments.

```toml
[tools.openconcept]
battery_specific_energy_wh_kg = 300   # pack level, including losses
battery_specific_power_kw_kg = 5
battery_reserve_soc = 0.1             # unusable fraction of the pack
motor_efficiency = 0.97
motor_specific_power_kw_kg = 5        # on shaft power
degree_of_hybridization = 1.0         # 1 = all-electric; share of the electrical energy that comes from the battery
generator_efficiency = 0.95           # hybrid only
generator_specific_power_kw_kg = 5
# engine_bsfc_kg_kwh = 0.25           # default derived from the first cruise segment's sfc
# engine_specific_power_kw_kg = 4.4   # default masses.engine_specific
climb_rate_ft_min = 500
descent_rate_ft_min = 500
climb_speed_ratio = 0.8               # climb equivalent airspeed / cruise equivalent airspeed (and at least 1.3 Vs)
fixed_segment_energy = false          # also charge the project's fixed takeoff/landing fractions as energy
resize = true
```

Unknown keys are an error. Approximations to keep in mind:

- All cruise segments are merged into one cruise at the first cruise segment's altitude and speed (a note is
  printed when a later one differs). OpenConcept's climb and descent distances come out of the cruise range.
- Loiter segments are not OpenConcept phases: their energy is added analytically at the minimum-power speed, at
  the cruise altitude and the mean mission weight.
- The project's `fixed` segments (taxi, takeoff, landing allowances) are not flown unless `fixed_segment_energy`
  is set; they are weight allowances of the fuel-burning sizing and are large for small aircraft. The motor is
  at least as powerful as the project's installed power (so the takeoff and climb constraints stay met).
- No thermal management, inverter, wiring, battery ageing or cold-day derating, and motor, generator and
  battery masses are simple specific-power and specific-energy figures. A hybrid shares the electrical power in
  a constant ratio over the whole mission. The fuel burn uses a constant engine consumption (no part-load penalty).
- The weight loop assumes the wing and fixed masses scale with takeoff mass as in the project's simple weight
  model, so the takeoff-mass delta is only meaningful for projects that use it (or the statistical models,
  where it is a rough guide).
- Battery specific energy is the weak point: 300 Wh/kg at pack level is near today's best, and most
  aircraft in the examples need far more; sweep `battery_specific_energy_wh_kg` to see where the mission closes.

=======
## pyCycle (`pycycle`)

NASA's pyCycle thermodynamic engine cycle, as a single-spool turbojet matched to the project's sea-level
static thrust. It is run off-design over an altitude and Mach grid at maximum power (turbine inlet
temperature held at its design value, reduced where the corrected shaft speed would exceed `nmech_limit`
times design) and compared with the project's own thrust lapse model and mission sfc. The table is
uninstalled thrust: inlet and nozzle installation losses are not included.

```toml
[tools.pycycle]
opr = 13.5          # overall pressure ratio
t4_k = 1317         # turbine inlet total temperature, K
comp_eff = 0.83
turb_eff = 0.86
altitudes_m = [0, 3000, 6000, 9000]
machs = [0.0, 0.3, 0.6, 0.85]
```

`suggest` carries the TSFC at the grid point nearest the mission cruise. Points that fail to converge are
reported as "outside the maps" (typically very high altitude at low Mach, where the bundled compressor and
turbine maps run out); the other points are unaffected. Turbofan and turboshaft decks are not included yet,
and the component maps are pyCycle's generic ones, so the numbers are cycle-level estimates for a
representative engine, not a specific one. Install: `pip install --no-deps` the om-pycycle archive named in
`python/requirements-analysis.txt` (the PyPI package called `pycycle` is an unrelated tool).
>>>>>>> origin/main
