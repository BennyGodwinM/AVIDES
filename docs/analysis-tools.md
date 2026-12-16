# OpenMDAO analysis tools

Higher-fidelity analyses built on OpenMDAO packages. They run on the sized design point (wing area and
masses from the optimizer) and take their planform from `[tools.inputs]`, the same table the external tools
(SU2, ASWING, CalculiX) use, so one set of numbers drives every tool.

```
python -m acd_mdo --tools                       # which tools are installed
python -m acd_mdo --tool oas project.toml       # run one, print a summary (--json for everything)
```

The same tools are available from the main program and the desktop app, driven by the engine's own listing, so a tool registered
in `acd_mdo.analysis` appears without further Rust changes:

```
acd analyze --list                              # name, availability (missing packages), description
acd analyze oas project.toml [--json] [--python PATH]
```

In the desktop app, the Tools tab has an "OpenMDAO analysis tools" group at the top: each tool shows whether its package is
installed, **Run** executes it on a background thread, and the result is shown as sections of key numbers (lengths, masses and
speeds follow the unit switch; units are taken from the key suffix `_m`, `_kg`, `_ms`, `_pa`, `_deg`), tables for grids (equal-length
number arrays, or a list of objects) and warnings. If the result has a `suggest` block (for example `aero.k1`,
`masses.wing_mass_per_area`), **Copy suggested values into the project** writes those that exist in the project model and
that still validate, and lists the rest as skipped. The Python field overrides the interpreter (default: `ACD_PYTHON`, the bundled
runtime, then `PATH`).

Available tools: `oas` (OpenAeroStruct, tube beam or `structure = "wingbox"`), `pycycle` (turbojet, or turbofan for high-bypass projects),
`dymos` (mission trajectory optimization) and `openconcept` (electric and series-hybrid screening, propeller projects only).

The Windows bundle ships the packages; elsewhere install `python/requirements-analysis.txt`. pyCycle is installed from the
`om-pycycle` GitHub archive pinned in that file's header (the PyPI package named `pycycle` is an unrelated tool); use
`pip install --no-deps` on the archive. When Python or OpenMDAO is missing, the Analysis tools panel says so in one line with the fix (the full Python traceback is behind a Details fold). IPOPT and SNOPT through pyOptSparse are not shipped (see the optimizer row of the MDO table).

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

### Wing-box structure

`structure = "wingbox"` (default `"tube"`) swaps the tube for OpenAeroStruct's thin-walled wing box: spar and skin
thickness are the structural design variables (three spline control points each, minimum `min_thickness`, default
2 mm), and the failure constraint uses the box section properties. The section is an analytic symmetric NACA 4-digit-style
airfoil of `[tools.inputs] thickness_ratio` between 10 % and 60 % chord, and the material comes from the usual options.
`wing_weight_ratio` defaults to 1.25 here (the box already carries the skins). The result has the same shape as the tube
result (`structural_mass_kg`, `ratio_to_sized`, `suggest`, `converged`) and adds `spar_thickness_cp_m`, `skin_thickness_cp_m`
and the per-element `spar_thickness_m`, `skin_thickness_m` instead of `thickness_cp_m`.

Limits: no ribs, buckling, fuel volume or point masses, and the airfoil is symmetric. Both example aircraft end up at
the minimum gauge nearly everywhere (the loads are light), so the mass is set by that gauge and is a lower bound. Expect
roughly 8-10 kg/m2 of wing, still well under the 32 kg/m2 of the fighter example: the sizing figure includes flaps, controls,
ribs and attachments that the box does not model. Use it as a structural-only lower bound, not as a replacement.

Limits to know: the tube beam is a lower bound on wing mass (no ribs, spars or buckling), so the OAS mass is
usually well below a statistical estimate. Span efficiency above 1 on a coarse mesh is a vortex-lattice
discretisation effect; raise `num_y` to see it approach 1. The viscous drag is OAS's own flat-plate
estimate, and the rest of the aircraft's drag defaults to 70 % of the sizing CD0 (`cd0_other`).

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


## Dymos (`dymos`)

A fuel-optimal mission on the sized design, solved with Dymos collocation (Radau or Gauss-Lobatto, SLSQP).
It is a performance tool only: no flight dynamics, stability or control. The aircraft is a quasi-steady point
mass (lift equals weight, thrust minus drag sets the flight-path angle, kinetic-energy changes are neglected);
the controls in every phase are Mach and throttle, and altitude, range and mass are states.

Phases follow the project's mission: a dynamic climb from sea level, each cruise (its range is met exactly)
and loiter (its endurance) in order, and a descent to sea level. Fixed-fraction segments named climb or
descent are replaced by those phases; other fixed segments (start, taxi, takeoff) stay as a fixed fuel
allowance at the start (a replaced segment that also names takeoff or taxi keeps `ground_fraction`).
Inputs come from the sizing engine: wing area, takeoff mass and installed thrust (power for a propeller) from the
sized design, the polar from `physics.effective_aero` (including wave drag when the project has geometry), the
lapse from `physics.alpha_atm`, and the sfc of each segment (climb and descent use the first and last cruise sfc).
Fuel flow is `sfc x thrust`, the convention of the sizing engine's Breguet segments. For a propeller the
project's sfc is the thrust-equivalent `c = cbhp V / eta` at the design speed, so the tool burns power-based
(`c V / V_design`); that is what lets a slower loiter use less fuel than the sizing fraction assumes.

The report gives fuel per phase, total mission fuel against `design.fuel / reserve_factor` (the
fixed-fraction answer), time, range, the altitude and Mach of each phase (full profiles with `--json`), and a
`suggest` block with the implied fuel fraction (reserve factor applied, like `sizing`) and the climb and
descent fractions.

```toml
[tools.dymos]
cruise = "optimize"       # or "fixed": hold each cruise at the project's altitude and Mach
mach_window = [0.7, 1.1]  # cruise Mach window as multipliers of the project value
segments = 3              # collocation segments per phase (order 3); ~5 to 20 s
objective = "fuel"        # or fuel_and_time with time_weight (kg of fuel per flight hour)
```

Other keys: `altitude_max_factor` (1.3), `altitude_max`, `transcription`, `order`, `cl_fraction` (CL limit as a
fraction of `cl_max_clean`, 0.8), `idle_throttle`, `max_gamma_deg`, `cruise_gamma_deg` (3, limits altitude
trading inside cruise and loiter), `ground_fraction`, `max_iter`, `tol`. Unknown keys are errors.

Limits to know: with `cruise = "fixed"` the fuel is a check on the Breguet fractions (examples: fighter within
1 %, trainer 11 % lower because the loiter flies slower than the equivalent-sfc speed). With `cruise =
"optimize"` the answer often sits on a window edge (altitude cap, lowest Mach) because speed is not valued; the
tool warns when it does, and `fuel_and_time` gives speed a price. Climb fuel for an afterburning engine uses
maximum thrust at the cruise sfc and is approximate. SLSQP is a local optimizer; check `converged`.
## pyCycle (`pycycle`)

NASA's pyCycle thermodynamic engine cycle, as a single-spool turbojet (default) or a two-spool high-bypass
turbofan (`architecture = "turbofan"`, chosen automatically when `propulsion.kind = "high_bypass"`), matched to
the project's sea-level static thrust. It is run off-design over an altitude and Mach grid at maximum power (turbine inlet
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
turbine maps run out); the other points are unaffected. Turboshaft decks are not included yet,
and the component maps are pyCycle's generic ones, so the numbers are cycle-level estimates for a
representative engine, not a specific one. Install: `pip install --no-deps` the om-pycycle archive named in
`python/requirements-analysis.txt` (the PyPI package called `pycycle` is an unrelated tool).

### Turbofan architecture

```toml
[tools.pycycle]
architecture = "turbofan"   # automatic for propulsion.kind = "high_bypass"
bpr = 5.0                   # design bypass ratio
fan_pr = 1.6                # fan pressure ratio
opr = 30                    # overall pressure ratio (fan times high-pressure compressor)
t4_k = 1600                 # turbine inlet total temperature, K
comp_eff = 0.87             # high-pressure compressor (fan: +0.02)
turb_eff = 0.89             # high-pressure turbine (low-pressure turbine: +0.01)
```

The deck follows pyCycle's `high_bypass_turbofan` example reduced to fan, high-pressure compressor, burner, high- and
low-pressure turbines and separate core and bypass nozzles (no booster, cooling bleeds or power extraction, tabular
thermodynamics). The design point is sea-level static at the sized thrust; off-design at each grid point is at maximum
T4, solving airflow, bypass ratio and both spool speeds, so the table also shows how the bypass ratio drifts. The
corrected-speed limit (`nmech_limit`) applies to the faster of the two spools. Turbofan defaults differ from the
turbojet ones (`opr`, `t4_k`, `comp_eff`, `turb_eff`, `burner_dp`); `bpr` and `fan_pr` are errors with the turbojet.
The output is the same lapse and TSFC table, compared with `physics.alpha_atm` and the mission cruise sfc; points that
do not converge are listed as "outside the maps" rather than dropped. A full default grid takes about 3 to 4 minutes (the turbojet about one); on the class_transport example the
lapse is within 0.03 of `physics.alpha_atm` on average (0.11 worst, static and low-Mach sea level) and cruise TSFC is
0.66 1/h against the mission sfc of 0.50. The numbers are uninstalled and use generic maps,
so expect TSFC within perhaps 10 to 15 % of a real engine of that class, not exact agreement.
