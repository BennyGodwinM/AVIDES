# The project file

A project is a [TOML](https://toml.io) file. Save it with the **`.avides`** extension: the installer registers it with its own icon and double-clicking one opens it in the app (the Mac and iPad apps declare the same type). The content is plain TOML, so `.toml` files still open everywhere, and the command line accepts any extension. Every dimensional quantity may be a **number in SI**
or a **string with a unit** (`"5000 ft"`, `"250 kt"`, `"100 psf"`); see [Units](units.md).
An unknown **top-level** key is an error that lists the accepted names. Inside a table, `acd` ignores keys it does not know in some sections, so a misspelled optional key may silently fall back to its default: check spelling against this page when a number seems to have no effect.

Saving is deterministic: opening and saving a project twice gives byte-identical files (checked in CI over every bundled example).

The bundled projects (`examples\fighter.toml`, `turboprop_trainer.toml`, `tactical_airlifter.toml`,
`male_uav.toml`) are complete, commented templates.

## Top level

| Key | Type | Default | Meaning |
|---|---|---|---|
| `schema_version` | whole number | `1` | Project file format version, written first on save. A file without it is read as version 1. A file with a newer version than your AVIDES reads is refused with a message asking you to update. |
| `name` | string | required | Shown in reports and the app |
| `units` | `"si"` or `"imperial"` | `"si"` | Display units |
| `objective` | `"takeoff_weight"`, `"empty_weight"`, `"fuel_weight"` | `"takeoff_weight"` | What the Rust solver minimizes. (`acd-mdo` has more; see `[mdo]`.) |
| `method` | `"mattingly"`, `"torenbeek"`, `"loftin"` | `"mattingly"` | Constraint formulation for takeoff and landing; see [Methods](../theory/methods.md) |
| `layout` | `"conventional"`, `"canard"`, `"three_surface"`, `"tandem_wing"`, `"flying_wing"`, `"blended_wing_body"`, `"twin_boom"`, or a `[layout]` table | `"conventional"` | Airframe arrangement; see [Layouts](../theory/layouts.md) |

## `[aero]`

| Key | Default | Meaning |
|---|---|---|
| `cd0` | required | Zero-lift drag coefficient |
| `k1` | required | Induced-drag factor, $C_D = C_{D0} + K_1C_L^2 + K_2C_L$ |
| `k2` | 0 | Linear lift term |
| `cl_max_clean` | required | Clean maximum lift coefficient |
| `cl_max_takeoff` | required | Takeoff configuration |
| `cl_max_landing` | required | Landing configuration |
| `delta_cd0_takeoff` | 0 | Extra $C_{D0}$ in the takeoff configuration |
| `ground_effect_h_over_b` | none | Wing height over span, 0.033 to 0.25. Reduces $K_1$ in the takeoff ground roll and the Mattingly landing braking roll (not the Torenbeek takeoff estimate) by Nicolai and Carichner's ground-influence coefficient $\sigma=(1-1.32h/b)/(1.05+7.4h/b)$; absent means free air |

## `[propulsion]`

| `kind` | Extra keys (defaults) |
|---|---|
| `high_bypass` | `throttle_ratio` (1.07) |
| `low_bypass_dry` | `throttle_ratio` (1.0) |
| `low_bypass_max` | `throttle_ratio` (1.0) |
| `turbojet` | `throttle_ratio` (1.0), `military` (false) |
| `propeller` | `eta` (0.8), `lapse` (`"piston"` or `"pressure_ratio"`; default `"piston"`), `eta_curve` (optional `[[speed m/s, eta], ...]`, increasing speeds; efficiency at each constraint speed is interpolated linearly, constant outside, and replaces `eta`; the Propeller tab fills it from its operating points) |

Every kind also accepts an optional `engine = "<id>"` from the bundled engine catalog (`acd engines`). It must suit the kind (a turbofan for `high_bypass` and the low-bypass kinds, a turbojet for `turbojet`, a turboprop or piston engine for `propeller`). Report only: the report shows the engine and its scale factor and never changes the sizing. The engine count comes from `[installation] engines` (default 1). See [Engine catalog](../workflow/engine-catalog.md).

## `[masses]`

| Key | Default | Meaning |
|---|---|---|
| `payload` | required | Mass (`"1800 kg"`, `"4000 lb"`, or SI number) |
| `fixed_fraction` | 0.25 | $f_\text{fixed}$ |
| `wing_mass_per_area` | 35.0 | kg/m² |
| `engine_specific` | 7.0 | Engine thrust-to-weight (W/N for propellers) |
| `fuel_reserve_factor` | 1.06 | Multiplies burned fuel |

## `[[mission]]` (repeat, in flight order)

| `type` | Keys |
|---|---|
| `fixed` | `name`, `fraction` |
| `cruise` | `name`, `range`, `altitude`, `mach` or `speed`, `sfc` |
| `loiter` | `name`, `endurance`, `sfc`, optional `propeller` (true/false; default: true when `[propulsion]` is a propeller). A propeller loiter flies at 0.866 of the maximum L/D (Raymer p. 41), a jet at the maximum. |
| `climb` | `name`, `mach` |
| `combat` | `name`, `duration`, `thrust_ratio`, `sfc` |
| `hover` | `name`, `duration`, `thrust_ratio` (default 1), `sfc` |

`sfc` is thrust-specific fuel consumption in 1/h (or `"lb/lbf/h"`, equivalent); see
[Mission and fuel](../theory/mission.md). The mission may be empty; then the fuel fraction is zero.

## `[[constraints]]` (repeat; at least one)

Common keys: `name` (string), `type`, `beta` (default 1.0), `cdr` (default 0). The type-specific keys:

| `type` | Keys | Defaults |
|---|---|---|
| `cruise` | `altitude`, `mach` or `speed` | |
| `turn` | `altitude`, `mach` or `speed`, `n` | |
| `climb` | `altitude`, `mach` or `speed`, `rate` | |
| `specific_excess_power` | `altitude`, `mach` or `speed`, `n`, `ps` | |
| `takeoff_roll` | `altitude`, `distance`, `mu`, `liftoff_speed_factor`, `rotation_time` | 0.04, 1.2, 3 s |
| `landing_roll` | `altitude`, `distance`, `decel_g`, `touchdown_speed_factor` | 0.4, 1.15 |
| `stall` | `altitude`, `speed` | |
| `climb_gradient` | `altitude`, `gradient`, `speed_factor`, `configuration` (`clean`, `takeoff`, `landing`), optional `stall_rate_coefficient` | |
| `balanced_field` | `altitude`, `distance`, `engines` (2 or more), `v2_speed_factor`, `run_factor` | 1.2, 0.85 |

Keys available on every type: `thrust_factor` (part-throttle fraction of the thrust, for example military against
maximum power) and `engines_total` (one engine inoperative: the surviving engines give (n-1)/n of the thrust).

`climb_gradient` is the FAR/CS 25 climb family (second segment, en-route, approach and landing climb): the gradient is
flown at `speed_factor` times the stall speed of the chosen configuration, and `engines_total` gives the one-engine-out
cases. Setting `stall_rate_coefficient` (0.027 for the light twin) switches to FAR 23.67, where the rate of climb is
`coefficient * Vso^2` and `gradient` is ignored. `balanced_field` is the FAR/CS 25 balanced field length by Torenbeek's
quasi-analytical expression ([Constraints](../theory/constraints.md)); it already includes the engine failure, so do not
also set `engines_total` on it.

`rate` and `ps` are speeds (`"3000 ft/min"`, `"500 ft/s"`, or m/s).

## `[sweep]`

| Key | Default | Meaning |
|---|---|---|
| `ws_min`, `ws_max` | required | Wing-loading range (`"40 psf"`, N/m²) |
| `n_ws` | 400 | Grid points along W/S (at least 5) |
| `n_loading` | 120 | Grid points along T/W for the surface (at least 5) |
| `loading_max` | 1.4 × the largest requirement | Top of the surface's T/W axis |

## `[layout]` (optional)

A table form of `layout` that also selects a lift system and overrides individual factors:

| Key | Meaning |
|---|---|
| `kind` | The layout names above |
| `lift_system` | `"none"`, `"stol"`, `"lift_plus_cruise"`, `"tiltrotor"`, `"vectored_thrust"` |
| `cd0_factor`, `k1_factor`, `cl_max_clean_factor`, `cl_max_takeoff_factor`, `cl_max_landing_factor`, `delta_cd0`, `fixed_fraction_factor`, `wing_mass_factor`, `empty_weight_factor`, `lift_system_fraction` | Overrides of the layout's multipliers (each defaults to the layout's own value; factors multiply your conventional baseline) |
| `stol_distance`, `hover_margin`, `disk_loading`, `figure_of_merit`, `lift_power_specific` | Lift-system parameters |

See [Layouts and lift systems](../theory/layouts.md) and `examples/layout_*.toml`.

## `[weight_model]` (optional)

| Key | Meaning |
|---|---|
| `kind` | `"simple"` (default), `"raymer"`, `"roskam"`, `"raymer_custom"`, `"roskam_custom"`, `"fitted"`, `"torenbeek_transport"` |
| `class` | Class name of the book table (for `raymer` and `roskam`) or of the fitted row (for `fitted`) |
| `reference_loading`, `reference_wing_loading` | Optional adjustments that tie a statistical regression to the design point |

`torenbeek_transport` takes the configuration keys `aspect_ratio`, `taper`, `thickness_ratio`, `sweep_deg`, `fuselage_length_m`, `fuselage_diameter_m` and `seats` (optional: `engines`, `decks`, `operator_items_n_per_seat`).

See [Weight models](../theory/weights.md) and `examples/weights_*.toml`. The custom kinds take your own regression constants.

## `[loads]` (optional)

Flight loads: the V-n (maneuver and gust) envelope at the sized design point, from `acd loads project.toml [--json f]`. Never changes the sizing.

| Key | Meaning |
|---|---|
| `vc_eas_ms` | Design cruise speed VC, equivalent airspeed in m/s (required) |
| `category` | `ga_normal`, `ga_utility`, `ga_aerobatic`, `transport` (default), `strategic_bomber`, `tactical_bomber`, `fighter`: default limit load factors (Raymer Table 14.2) |
| `n_max`, `n_min` | Limit load factors, overriding the category (n_min is negative) |
| `vd_eas_ms` | Dive speed VD (default 1.4 VC) |
| `cl_alpha_per_rad`, `aspect_ratio` | Lift-curve slope (default 5.0) and aspect ratio (default 8), for the gust alleviation factor Kg |
| `gust`, `gust_altitude_m` | `far` (66/50/25 ft/s at VB/VC/VD, FAR 23.333(c), reduced above 20,000 ft), `raymer` (30 ft/s falling to 15 at VD) or `far25` (14 CFR 25.341(a) discrete gust, below), `far25_continuous` (25.341(b) continuous turbulence) or `far25_envelope` (the larger of the two at each speed); gust altitude |
| `mlw_ratio`, `mzfw_ratio`, `max_operating_altitude_m` | `far25`, `far25_continuous` and `far25_envelope`: R1 = MLW/MTOW, R2 = MZFW/MTOW (both in (0, 1]) and the maximum operating altitude Zmo. All three give the flight profile alleviation factor F_g; if any is missing F_g = 1 (no alleviation) |
| `negative_clmax_ratio` | Negative CLmax over positive (default 0.8) |

`gust = "far25"` follows 14 CFR 25.341(a) (text checked against eCFR/Cornell LII): design gust velocity `U_ds = U_ref F_g (H/350 ft)^(1/6)`, with `U_ref` 56 ft/s EAS (17.07 m/s) at sea level falling linearly to 44 ft/s (13.41 m/s) at 15,000 ft and 20.86 ft/s (6.36 m/s) at 60,000 ft between VB and VC, half that at VD (straight line from VC to VD), `F_g = 0.5 (F_gz + F_gm)` at sea level with `F_gz = 1 - Zmo/250000` (ft) and `F_gm = sqrt(R2 tan(pi R1/4))`, rising linearly to 1.0 at Zmo. The gust is the (1 - cos) shape `U = U_ds/2 (1 - cos(pi s/H))`, whose peak is `U_ds`; the gradient `H` is swept from 30 to 350 ft (32 values) and the critical one is reported in the V-n notes. The response is the same rigid quasi-steady increment with the Kg alleviation as the other profiles (Kg is the older FAR 25 / FAR 23 empirical factor, not part of the current 25.341 text, which requires a dynamic analysis), so `U_ds` and the load grow with `H` and the largest gradient (350 ft) is critical; a dynamic response would move the critical gradient inward. MIL-A-8861 gust velocities are not implemented (the numbers could not be verified from a public source). Default is unchanged (`far`).

`gust = "far25_continuous"` follows 14 CFR 25.341(b) (text checked against eCFR/Cornell LII): limit load factor `n = 1 +- A U_sigma` (25.341(b)(1)), `U_sigma = U_sigma_ref F_g` between VB and VC with `U_sigma_ref` 90 ft/s TAS at sea level falling linearly to 79 ft/s at 24,000 ft and constant to 60,000 ft, half of that at VD and linear between VC and VD, and `A = sqrt(int_0^inf |H(Omega)|^2 Phi(Omega) dOmega)` (25.341(b)(2)) with the normalized von Karman spectrum of scale L = 2500 ft, `Phi(Omega) = (L/pi) (1 + 8/3 (1.339 L Omega)^2) / (1 + (1.339 L Omega)^2)^(11/6)`. The regulation prints `Phi` as an image; this closed form is the MIL-F-8785C vertical von Karman spectrum, and the integral of `Phi` over 0 to infinity is 1 to about 1e-5 with the printed constant 1.339 (unit test). The integral is evaluated numerically on a log-spaced grid (1400 intervals, `1.339 L Omega` from 1e-6 to 1e8) plus the analytic high-frequency tail. `H` is the load factor response of a rigid airplane in heave only, `m z'' = (rho V S a / 2)(w_g - z')`, so `Delta n / w_g = i w / (g (1 + i w tau))` with `tau = 2 (W/S) / (g rho V a)` and `w = V Omega`: a first-order lag derived from Newton's law (not a Kussner or Wagner function, and no Kg, which is a discrete-gust factor). Because `tau V` does not depend on speed, `A` is proportional to the true airspeed, and the quasi-steady value `rho V a / (2 W/S)` is its upper bound (heavy wing loading). The regulation asks for unsteady aerodynamics, all significant structural degrees of freedom and rigid-body motion, so this is a first look: no pitch, no flexibility. `far25_envelope` takes the larger of the discrete and continuous increments at each speed, as 25.341 requires both (a) and (b) to be met; `far25` alone is unchanged. Worked number: W/S = 1200 N/m2, a = 5, sea level, V = 60 m/s TAS, `U_sigma` 90 ft/s: `A = 0.0553` per m/s and `Delta n = 1.52`. The design values are limit loads; the non-linear airplane factor of (b)(5) is not modeled.

Outputs: VS, VA, VB, VC, VD, Kg, gust load factor increments, limit and ultimate (1.5 x limit) load factors and which case drives. Rigid, quasi-steady, one lift-curve slope: a first look, not a certification loads analysis. See `examples/loads_light.toml`.

## `[installation]` (optional)

Propulsion integration first look, report only (jets); read by `acd install`. Keys: `engines`, `bleed_fraction`, `c_bleed`, `power_extraction_fraction`, an `[installation.inlet]` and `[installation.nozzle]` table, an optional `[installation.engine]` reference engine to scale, and `[[installation.conditions]]` flight conditions (default: sea-level static and Mach 0.8 at 11 km). It never affects sizing. Example: `crates/acd-core/tests/data/installation_fighter.toml`.

## `[subsystems]` (optional)

Subsystems first look, report only; read by `acd subsystems`. Keys: `mtow_kg` (default: the sized takeoff mass), `engines`, `weight_basis` (`transport` or `ga`), and an optional `[subsystems.fuel]` table with `kind` (`avgas`, `jet_a1`, `jp4`, `jp5`, `jp8`, `jp10`), `density_kg_m3`, `fuel_mass_kg` (default: the sized fuel), `trapped_fraction`, `expansion_fraction`, `max_fuel_flow_kg_s`, `loading`, and `[[subsystems.fuel.tanks]]` (`name`, `kind` of `wing_integral`, `wing_bladder`, `fuselage_integral` or `fuselage_bladder`, `volume_m3`, `x_cg_m`, `burn_group`). `[subsystems.electrical]` takes loads in VA by flight phase (`[[subsystems.electrical.loads]]`, with `essential`), `generator_kva`, `routing_length_m` and `avionics_weight_kg`, and reports peak and essential load, generators and battery needed, and system weight. `[subsystems.hydraulics]` takes `pressure_mpa`, `pumps`, `design_mach`, `k_h` and `[[subsystems.hydraulics.loads]]` (`flow_l_min`, optional `phases`). `[subsystems.thermal]` sums waste heat from `[[subsystems.thermal.sources]]` (`name`, `power_w`, `efficiency`) and an optional `[subsystems.thermal.battery_pack]` (`power_w`, `efficiency`, `mass_kg`, `duration_s`) and sizes a ram-air heat exchanger from `altitude_m`, `speed_m_s`, `delta_isa_k`, `coolant_temp_c`, `effectiveness`, `face_velocity_m_s`, `exit_velocity_ratio`, `fan_pressure_pa`, `fan_efficiency` and `reference_thrust_n`. It never affects sizing. Examples: `examples/subsystems_light_twin.toml`, `examples/subsystems_evtol.toml`.

## `[structures]` (optional)

First-pass structures, report only; read by `acd structures`. An empty table uses the defaults. Keys include `n_limit` (default: the limit load factor from `[loads]`), `ultimate_factor`, `aspect_ratio`, `taper_ratio`, `thickness_to_chord`, `box_depth_fraction`, `wing_non_optimum_factor`, and material properties `fty_mpa`, `ftu_mpa`, `density_kg_m3`, plus an optional fuselage shell section. Gives the wing root bending moment, bending material and box weight, and fuselage shell thickness and weight at the sized design point. By default it never affects sizing. Set `use_in_sizing = true` to use it as a weight model: the wing box and fuselage shell then replace the statistical wing and fuselage structural mass in the sizing weight closure, which iterates on takeoff mass because the loads depend on weight (see [Weight models](../theory/weights.md#structures-as-a-weight-model)). Extra keys for this: `use_in_sizing` (default `false`) and `fuselage_statistical_fraction` (default 0; the share of takeoff mass that the statistical model attributed to the fuselage structure, removed when the shell is added; for the simple model it comes out of `fixed_fraction`). Without `n_limit`, `use_in_sizing` needs a `[loads]` table with `vc_eas_ms`. By default the box weight is spar cap bending material times `wing_non_optimum_factor` (one load case, no buckling, torsion or shear webs), so it is optimistic until that factor is calibrated. Optional switches add the missing terms (all default off; see [Weight models](../theory/weights.md#optional-terms-buckling-second-case-torsion-vertical-tail)): `buckling` (Torenbeek stiffened-cover stress, web shear buckling, shell crippling; with `elastic_modulus_mpa` 71000, `poisson_ratio` 0.3, `farrar_efficiency` 0.85, `compression_stress_cap_mpa` 420, `rib_pitch_m` 0.75, `box_width_fraction` 0.45), `n_negative` (magnitude of a second, negative limit bending case), `torsion` (wing torque about the elastic axis and spar web sizing; with `elastic_axis_fraction` 0.40, `sweep_qc_deg`, `elastic_axis_sweep_deg`, `cm0`, `dive_speed_eas_ms` (required when `cm0` is nonzero) and `shear_allowable_fraction` 0.5 of `ftu_mpa`), and a fuselage vertical-tail side-load case, given together as `vtail_area_m2`, `vtail_arm_m`, `vtail_cp_height_m` and `maneuver_speed_eas_ms`. Examples: `examples/structures_light.toml` (report only), `examples/structures_sizing_light.toml` (weight model). `[component_weights] method = "structures"` lists the same two items in the buildup table.

## `[detail_checks]` (optional)

Inputs of the [Detail checks](../workflow/structural-sizing.md#detail-checks) of the Structural sizing tab, which
writes this table when you edit one of them. Report only. Sub-tables `[detail_checks.column]`,
`joint`, `lug`, `hole`, `bond`, `sandwich`, `ply`, `fatigue` (with its `[[detail_checks.fatigue.blocks]]` load levels) and `crack`; any key left out takes the worked-example value. Units are in
the key names (`_mm`, `_mpa`, `_gpa`, `_kn`, `_n_mm`; `moment_n` is N mm per mm; the crack constant `c` is m/cycle with ΔK in MPa√m) and loads are ultimate.

## `[aeroelastics]` (optional)

Aeroelastics first look, report only; read by `acd aeroelastics`. Required: `torsion_frequency_hz`. Optional: `bending_frequency_hz` (reported as a ratio), `aspect_ratio` (8), `taper_ratio` (0.4), `wing_mass_kg` or `wing_mass_fraction` (of takeoff mass), `ea_offset_chords` and `radius_of_gyration_chords` (both needed for divergence), `cl_alpha_per_rad` (5.0), `flutter_speed_index` (from a test or flutter solution), `vd_eas_ms` (default: VD from `[loads]`) and `margin_factor` (1.15, 14 CFR 25.629(b)(1)).

Divergence uses the typical-section result `q_D = K_theta / (e S a)` with `K_theta` taken from the torsion frequency and section inertia. Flutter uses the AGARD 445.6 flutter speed index `V_f / (b_s w_a sqrt(mu))`; with no index given the report states the index the wing needs. Unswept, incompressible, wing only: not a clearance. `acd aeroelastics --aswing` can add ASWING flutter and divergence speeds from the partly verified ASWING hook (see [External tools](../external-tools/index.md)). It never affects sizing. Example: `examples/aeroelastics_light.toml`.

## `[stability]` (optional)

Design-level static stability and tail sizing, reported with the design point (CLI, report, PDF, XLSX, `stability.csv`, Diagram tab). Never changes the sizing.

| Key | Meaning |
|---|---|
| `class` | `ga_single` (default), `ga_twin`, `sailplane`, `homebuilt`, `agricultural`, `twin_turboprop`, `flying_boat`, `jet_trainer`, `jet_fighter`, `military_cargo`, `jet_transport`: picks the typical tail volume coefficients (Raymer Table 6.4) and the static margin band |
| `aspect_ratio`, `taper`, `sweep_quarter_deg`, `dihedral_deg`, `mach` | Wing geometry for the lift slope and the dihedral effect |
| `htail_volume`, `vtail_volume` | Tail volume coefficients; 0 takes the class value |
| `htail_aspect_ratio`, `vtail_aspect_ratio`, `tail_sweep_quarter_deg`, `tail_efficiency` | Tail lift slopes and dynamic pressure ratio |
| `fuselage_length_m`, `fuselage_diameter_m`, `tail_arm_fuselage_frac` | Fuselage (0 derives from the span) and tail arm over fuselage length (Raymer: 0.6 front propeller, 0.5 to 0.55 wing engines, 0.45 to 0.5 aft engines) |
| `wing_ac_mac`, `wing_ac_from_vlm`, `cg_mac` | Wing aerodynamic centre and CG as fractions of the MAC. `wing_ac_from_vlm = true` replaces `wing_ac_mac` with the vortex-lattice aerodynamic centre of the isolated wing (default false); use it for swept or low-aspect-ratio wings |
| `engine_out_thrust_n`, `engine_out_arm_m`, `engine_out_speed_ms`, `engine_out_type` | Optional engine-out rudder check (Raymer Sec. 16.5): failed-engine thrust, its distance from the centreline, check speed (1.1 Vs) and failed-engine type for the windmilling drag moment (Roskam Part II Eq. 11.13 to 11.16); 0 thrust skips it |
| `aileron_chord_ratio`, `elevator_chord_ratio`, `rudder_chord_ratio` | Control surface chord over surface chord; 0 takes the class value (Raymer Table 6.5, Roskam Part II Table 8.3b) |
| `aileron_span_inner`, `aileron_span_outer`, `aileron_deflection_deg` | Aileron span stations (fractions of the semispan; defaults 0.5 and 0.9) and deflection for the helix angle check (default 20, placeholder) |
| `tail_control_span`, `tail_taper` | Elevator and rudder span as a fraction of the tail span (default 0.9) and tail taper (default 0.5) |

Outputs: tail areas, neutral point, static margin, aft CG limit, Cm_alpha, Cn_beta, Cl_beta, control surface areas and chord ratios, aileron Cl_da and helix angle, rudder deflection for the crosswind sideslip, and checks against textbook ranges. See [Static stability](../workflow/stability.md) and `examples/stability_light.toml`. The method is a wing with an aft tail; for canard, tandem, joined, box, flying wing and blended wing body arrangements the report and the solve notes say it does not apply.

## `[environment]` (optional)

Report-only community noise and emissions screening, printed by `acd environment`. Never changes the sizing. Every formula is checked against a cited source; anything without a verified source is an input you supply (nothing is assumed silently).

| Key | Meaning |
|---|---|
| `fuel` | `jet_a` (default), `avgas`, `electric` |
| `co2_kg_per_kg_fuel` | kg CO2 per kg fuel. Jet A defaults to 3.16 (ICAO, EU ETS); required for `avgas` (EIA gives 8.31 kg CO2 per US gallon, so the per-kg value depends on the density you use) |
| `grid_kg_co2_per_kwh`, `energy_kwh` | Electric: grid intensity (placeholder 0.4, set your own) and mission battery energy (required) |
| `engines`, `engine_class` | Engine count; `turbofan` (default), `turbojet`, `turboprop`. The class selects the ICAO LTO cycle times and power settings (40 CFR 1031.140(e)) |
| `lto_fuel_flow_kg_s`, `nox_ei` | Four values each (take-off, climb-out, approach, idle): fuel flow per engine in kg/s and NOx emission index in g/kg, from the ICAO Aircraft Engine Emissions Databank. Both are required for LTO NOx; there are no built-in typical values |
| `jet_velocity_ms` | Subsonic jet exit velocity in m/s; required for the jet noise estimate. Supersonic exit speeds are skipped (the transition is not implemented, no verified source) |
| `jet_k` | Lighthill constant K, default 3e-5 (von Glahn, NASA TM X-68059; 4e-5 also appears there) |
| `observer_distance_m`, `temperature_c`, `rel_humidity_pct`, `directivity_db` | Observer distance (default 300 m), air temperature (15 C), relative humidity (70 %), directivity index (default 0 dB) |

Jet noise uses Lighthill's eighth-power law, a Strouhal 0.2 peak frequency (Yamamoto and Arndt 1979), spherical spreading, ISO 9613-1 absorption and IEC 61672-1 A-weighting. EPNL is not computed, and propeller noise is not estimated here (see `acd-prop`).
## `[balance]` (optional)

Weight and balance, report only (CLI, HTML report with the CG envelope plot, JSON, `balance.csv`). See [Weight and balance](../workflow/balance.md) and `examples/balance_light.toml`.

| Key | Meaning |
|---|---|
| `mac_le_station` | Station of the MAC leading edge, from the datum used by every station |
| `mac` | MAC length; 0 takes it from `[stability]` |
| `cm_wing`, `tail_cl_min`, `trim_cl` | Forward-limit trim inputs: wing Cm flaps down, most negative tail CL (placeholders), total CL (0: `cl_max_landing / 1.69`) |
| `landing_fuel_fraction` | Fuel left at landing; 0 uses the reserve factor |
| `forward_limit_mac`, `aft_limit_mac` | Explicit limits (fraction of MAC) that replace the computed ones |
| `[[balance.empty]]` | Empty-weight groups: `name`, `fraction` (adds to 1), and `station` or `mac_frac` |
| `[[balance.crew]]`, `[[balance.payload]]` | `fraction` of `masses.payload` or absolute `mass`, plus a station |
| `[[balance.fuel_tank]]` | Tanks in burn order: `fraction` of the sized fuel, plus a station |

## `[solar]` (optional)

Solar and HALE UAV energy balance at cruise power, report only (CLI, HTML report, JSON, `solar.csv`). See [Solar and HALE energy balance](../workflow/solar.md) and `examples/solar_hale_uav.toml`.

| Key | Meaning |
|---|---|
| `latitude_deg`, `day_of_year` | Sun position (default 0 deg, day 172) |
| `altitude`, `speed` | Cruise altitude (default 20 km) and true airspeed (required) |
| `night_descent` | Optional height glided away overnight and climbed back by day (default none) |
| `night_speed` | Optional true airspeed with the sun below the horizon (default: same as `speed`) |
| `wing_area_m2`, `mass` | Override the sized wing area and takeoff mass |
| `cell_coverage`, `cell_efficiency`, `array_efficiency` | Cells over wing area (0.75), cell efficiency at 1000 W/m2 (0.22), wiring and tracker efficiency (0.92) |
| `clear_sky_transmittance` | Beam transmittance for one sea-level air mass (0.76) |
| `array_mass_per_area` | kg/m2 of covered area including installation (0.6) |
| `battery_specific_energy`, `battery_round_trip`, `battery_usable_fraction` | 143 Wh/kg at pack level (Velis Electro; Solar Impulse 2 reached 243), 0.92, 0.90 |
| `battery_mass` | Fitted battery; omitted: sized for the night |
| `drive_efficiency` | Battery to thrust power (0.72) |
| `payload_power_w`, `avionics_power_w` | Constant electrical loads |
| `required_margin` | Required surplus over battery discharge (1.05) |

All defaults are placeholders.

## `[powertrain]` (optional)

Electric and hybrid powertrain sizing over the primary mission, report only (CLI, HTML report, JSON, `powertrain.csv`). Propeller projects only. See [Electric and hybrid powertrain](../workflow/powertrain.md) and `examples/powertrain_trainer.toml`. All defaults are placeholders.

| Key | Meaning |
|---|---|
| `battery_specific_energy`, `battery_usable_fraction`, `battery_eol_fraction`, `battery_specific_power` | 143 Wh/kg at pack level (the Velis Electro pack, 20 kWh in 140 kg; Raymer's Table 20.1 values are cell-level and "on the high side"), 0.90, 1.0 (0.8 sizes for an end-of-life pack), 1500 W/kg |
| `motor_specific_power`, `inverter_specific_power`, `generator_specific_power` | 5, 10 and 5 kW/kg |
| `cooling_mass_per_kw` | kg per kW of machine loss at peak power (0.10) |
| `inverter_efficiency`, `motor_efficiency`, `gearbox_efficiency`, `generator_efficiency` | 0.98, 0.95, 0.98, 0.93 |
| `propeller_efficiency` | Omitted: `[propulsion] eta` at each leg speed |
| `engine_thermal_efficiency`, `fuel_specific_energy` | 0.30 and 11900 Wh/kg |
| `battery_energy_fraction`, `battery_power_fraction` | Hybrids: battery share of mission energy and of peak power (0.30, 0.30) |
| `battery_mass` | Fitted pack mass for the swap (drop-in) case; omitted: what is left of the baseline takeoff mass |

## `[[alt_mission]]` (optional)

Alternate missions for a multi-mission sizing envelope, report only (CLI table, HTML report, JSON, `multimission.csv`). The heaviest of the primary `[[mission]]` and these missions sets the takeoff weight. See [Multi-mission design](../workflow/multi-mission.md) and `examples/multimission_trainer.toml`.

| Key | Meaning |
|---|---|
| `name` | Unique mission name |
| `payload` | Payload plus crew for this mission; default `masses.payload` |
| `fuel_reserve_factor` | Reserve scaling; default `masses.fuel_reserve_factor` |
| `[[alt_mission.segments]]` | Segment tables, same types as `[[mission]]` |

## `[landing_gear]` (optional)

Landing gear layout checks, report only (CLI, HTML report, JSON, `landing_gear.csv`). See [Landing gear checks](../workflow/landing-gear.md) and `examples/landing_gear_light.toml`.

| Key | Meaning |
|---|---|
| `config` | `tricycle` (default) or `taildragger` |
| `main_station`, `nose_station` or `tail_station`, `track`, `cg_height` | Required geometry: stations from the `[balance]` datum, main wheel track, static CG height above the ground |
| `cg_forward_station`, `cg_aft_station` | CG range; omitted: the most forward and aft CG of `[balance]` |
| `main_wheels_per_strut`, `nose_wheels` | Wheel counts (defaults 1) |
| `tire_class`, `rough_field` | Raymer Table 11.1 class (`general_aviation`, `business_twin`, `transport`, `fighter`); rough field: tires +30 % and 50 deg overturn limit |
| `far25_margin`, `growth_margin` | 7 % FAR 25 wheel-load margin; growth margin (0.25 is common) |
| `rotation_angle_deg`, `tail_strike_station`, `tail_strike_height`, `strut_stroke` | Tail clearance (tricycle): attitude to clear and the lowest tail point |
| `wingtip_height`, `wing_span` | Lateral clearance; the span defaults to `[stability]` |
| `main_tire_diameter`, `main_tire_width`, `main_tire_rated_load_kg`, `main_tire_pressure_kpa`, `surface` | Optional selected tire and surface for the rating and flotation first look |

## `[carrier]` (optional)

Carrier and austere-field operations, report only (CLI, HTML report, JSON, `carrier.csv`). See [Carrier and austere-field operations](../workflow/carrier.md) and `examples/carrier_trainer.toml`. It uses the sized mass, wing area and thrust, and the `[landing_gear]` report when present. Every key is optional.

| Key | Meaning |
|---|---|
| `catapult_end_speed`, `thrust_speed_gain` | Catapult end speed (Raymer Fig. 5.5, PLACEHOLDER) and speed added by thrust (3 to 10 kt) |
| `ship_speed`, `headwind`, `wind_over_deck` | Wind over deck is `wind_over_deck`, or the sum of ship speed and headwind (Raymer: 20 to 40 kt; 0 or less is often required) |
| `launch_speed_margin`, `air_density_kg_m3` | Launch airspeed over takeoff stall (1.10) and density (1.13 kg/m3, tropical day) |
| `landing_mass_fraction`, `approach_margin`, `glideslope_deg` | Landing mass over takeoff mass (PLACEHOLDER 0.85), approach over stall (1.2), glideslope (PLACEHOLDER 3.5 deg) |
| `sink_rate_capability` | Design touchdown sink rate; default 6 m/s (20 ft/s, Raymer carrier) |
| `arresting_limit_mass`, `arresting_limit_speed` | Arresting gear limit from Raymer Fig. 5.6; give both or neither |
| `deck_run_available`, `rotation_time_s` | Deck length for a free deck run; rotation time (3 s large, 1 s small aircraft) |
| `rolling_friction`, `ground_cl`, `field_length_available` | Austere field: mu (Raymer Table 17.1; PLACEHOLDER 0.07), ground lift coefficient and ground roll available |
| `cbr`, `psi_per_cbr`, `tire_pressure_kpa`, `main_wheel_load_kg` | Flotation: CBR, allowable psi per CBR (PLACEHOLDER 6), and the tire data when `[landing_gear]` is absent |

## `[concepts]` (optional)

Concept generation and down-select, report only (`acd concepts`, CLI run output, HTML report, JSON, `concepts.csv`). Needs no sized design point. See [Concept generation and down-select](../workflow/concepts.md) and `examples/concepts_light.toml`.

| Key | Meaning |
|---|---|
| `max_concepts` | Cap on enumerated concepts (default 500, at most 10 000) |
| `[[concepts.function]]` | `name` and `option`, a list of `{ name, scores }`; `scores` maps criterion names to a merit of -2 to 2 (omitted means 0) |
| `[[concepts.criterion]]` | Pugh criterion: `name` and `weight` (default 1, used only without AHP comparisons) |
| `[[concepts.compare]]` | AHP comparison `a`, `b`, `value`: `a` is `value` times as important as `b`, 1/9 to 9. Give all pairs or none |
| `[[concepts.incompatible]]` | `function_a`, `option_a`, `function_b`, `option_b`: a pair that cannot be combined |
| `[concepts.datum]` | Datum option per function name; omitted functions use their first option |

## `[qfd]` (optional)

Requirements derivation with a QFD house of quality, report only (`acd run` output, HTML report, JSON, `qfd.csv`). Needs no sized design point. See [Requirements derivation (QFD)](../workflow/qfd.md) and `examples/qfd_light.toml`.

| Key | Meaning |
|---|---|
| `[[qfd.need]]` | Customer need: `name` and `weight`, a positive importance on any scale (1 to 5 is usual) |
| `[[qfd.characteristic]]` | Engineering characteristic: `name`, `direction` (`maximize`, `minimize` or `target`), and optional free-text `unit`, `target` and `maps_to` (the sizing parameter or constraint it feeds) |
| `[[qfd.relation]]` | Matrix cell: `need`, `characteristic`, `value` of 0, 1, 3 or 9 (omitted cells are 0) |
| `[[qfd.correlation]]` | Optional roof entry: `a`, `b`, `value` of -2, -1, 1 or 2 |

## `[supersonic]` (optional)

Supersonic first look, report only (CLI, HTML report, JSON, `supersonic.csv`). See [Supersonic first look](../workflow/supersonic.md) and `examples/supersonic_fighter.toml`.

| Key | Meaning |
|---|---|
| `[[supersonic.section]]` | Cross-section distribution, nose to tail, at least 5 rows: `station` (length) and total `area` (wing, tails, nacelles and body); optional `wing` (the part of `area` that is wing, tails, nacelles and stays fixed) and `min_body` (smallest body area the optimizer may leave) |
| `feed_constraints`, `feed_optimized` | Default false (report only). With `feed_constraints = true` the Mach-dependent wave drag of the table is added to the drag of every cruise, turn, climb and Ps constraint at its own Mach, with the wing area iterated to the sized design; `feed_optimized` uses the optimized body's E_WD (needs `[supersonic.optimize]`) |
| `[supersonic.optimize]` | Presence turns on the area-rule optimization; `terms` = Fourier terms 4 to 24 (default 10) |
| `sweep_le_deg` | Required wing leading-edge sweep for Raymer Eq. 12.45 |
| `ewd` | Wave-drag efficiency factor E_WD (1.0 is a Sears-Haack body; default 2.0, PLACEHOLDER) |
| `inlet_capture_area` | Subtracted from the maximum area (default 0) |
| `decay_coeff` | The 0.386 of Eq. 12.45 (Raymer: 0.2 gives better results) |
| `mach_dd` | Drag-divergence Mach number (default 0.9, PLACEHOLDER) |
| `cd_friction`, `cd_misc`, `cd_leaks_protuberances` | Terms of the supersonic CD0 buildup, Raymer Eq. 12.41 (default 0) |
| `ref_area` | Reference area; default the sized wing area |
| `mach` | Mach numbers of the drag table; default 0.8 to 2.2 |

## `[materials]` (optional)

Materials trade (metal against composite), report only (CLI, HTML report, JSON, `materials.csv`). See [Materials trade](../workflow/materials.md) and `examples/materials_light.toml`. It re-sizes the `[structures]` wing box and fuselage shell (or the `[structures]` defaults) with each material; the limit load factor comes from `[structures] n_limit` or `[loads]`.

| Key | Meaning |
|---|---|
| `baseline` | Material the others are compared with: `al_2024` (default), `al_7075`, `ti_6al_4v`, `steel_4130`, `cfrp_qi`, `cfrp_ud`, `gfrp` or a custom key |
| `only` | List of keys to include (the baseline is always kept); default the whole table |
| `baseline_cost_per_kg` | Cost per kg of finished baseline structure; with it the cost delta is also given in currency units (default 0: relative cost only) |
| `growth_factor` | Overrides the takeoff growth factor dW0/dM (default W0 divided by the payload mass) |
| `[[materials.custom]]` | Extra material: `key`, `label`, `density_kg_m3`, `ftu_mpa`, `fty_mpa` (omit for a brittle composite), `modulus_mpa`, `rel_cost` |

## `[family]` (optional)

Aircraft family: stretch and shared-wing variants evaluated against the sized base, report only (CLI table, HTML report, JSON, `family.csv`). See [Aircraft families](../workflow/aircraft-family.md) and `examples/family_utility.toml`.

| Key | Meaning |
|---|---|
| `fuselage_length` | Base fuselage length; required when a variant has a `stretch` |
| `fuselage_mass_fraction`, `fuselage_length_exponent` | Placeholder fuselage share of empty mass (0.25) and length exponent (1) |
| `common_systems_fraction` | Placeholder share of the fixed mass common to all variants (0.5) |
| `payload_per_seat` | Placeholder payload per added seat (100 kg) |
| `[[family.variant]]` | `name`, `stretch`, `payload_delta`, `seats_delta`, `thrust_scale`, `shared_wing` |

## `[ir_signature]` (optional)

Infrared signature first look, report only (CLI, HTML report, JSON, `ir_signature.csv`). See [IR signature first look](../workflow/ir-signature.md) and `examples/ir_signature_fighter.toml`.

| Key | Meaning |
|---|---|
| `exhaust_temperature_k`, `nozzle_area`, `engines` | Required exhaust gas temperature and nozzle exit area per engine; engines default to `[installation] engines` or 1 |
| `tailpipe_temperature_fraction`, `tailpipe_emissivity` | Tailpipe wall temperature as a fraction of the exhaust temperature, and its emissivity |
| `plume_temperature_fraction`, `plume_emissivity`, `plume_length_diameters` | Mean plume temperature fraction, effective grey emissivity and plume length in nozzle diameters |
| `aspect_deg` | Viewing angle from the tail, 0 to 90 deg |
| `skin_area`, `skin_emissivity`, `recovery_factor` | Heated skin seen by the sensor and its aerodynamic heating (omit `skin_area` for none) |
| `altitude`, `mach`, `background_temperature_k` | Flight condition (default: first cruise segment) and background temperature (default: ambient) |
| `max_detection_range_km` | Optional goal: warn when a band is detected from farther |
| `[[ir_signature.band]]` | `name`, `lambda_min_um`, `lambda_max_um`, `nei_w_m2`, `snr`, `extinction_per_km` for each band, e.g. 3 to 5 and 8 to 12 um |

## `[targets]` (optional)

Requirement targets that baselines are compared with: `max_takeoff_mass`, `max_empty_mass`, `min_range` (mission cruise
range) and `max_unit_cost` (USD, Raymer DAPCA IV). Each is optional and takes a unit, like other quantities. Sizing and
the optimizer do not read them. See [baselines](../workflow/versions.md).

## `[programme]` (optional)

Who the design is for: `programme`, `organisation`, `market` (`"defense"` or `"commercial"`) and `basis`, the regulatory
basis you work to (for example `"14 CFR Part 23"`). All are optional and none is set unless you fill it in. They are
recorded with the project; no analysis reads them and nothing is checked against the basis.

## `[marking]` (optional)

Text printed on every exported report. `banner` (for example a classification or handling marking), `distribution`
(distribution statement) and `export_control` (export-control notice) are all optional. The filled ones are joined with
` | ` at the top and bottom of PDF pages, in the header of Excel sheets, on the HTML and LaTeX reports and as `#`
comment lines at the top of CSV files. AVIDES does not classify anything; it prints what you type. In the app the three
fields are under **Programme and marking** in the New project window and at the bottom of the Mission screen.

## `[[decision]]` (optional, repeatable)

Decision log, report only (`acd decisions`, CLI run output, HTML report, JSON, `decisions.csv`). Needs no sized design point. See [Decision log and design space](../workflow/decisions.md) and `examples/decisions_light.toml`.

| Key | Meaning |
|---|---|
| `date` | Calendar date as a quoted `"YYYY-MM-DD"` string (checked against the calendar) |
| `title` | Short name of the decision (not empty; date plus title must be unique) |
| `choice` | What was chosen (may be empty only while `status = "open"`) |
| `alternatives` | List of the options considered |
| `rationale` | Why |
| `status` | `open`, `decided` (default) or `superseded` |
| `affects` | Optional list of project tables the decision touches, for example `["constraints", "mission"]`; each must be a known top-level table |

## Optional tables for higher fidelity

| Table | Purpose |
|---|---|
| `[aero_buildup]` | Component drag buildup (skin friction, form factors, Oswald efficiency, Korn wave drag) that replaces `aero.cd0` and `aero.k1`. Trim drag is not in the sizing polar either (`aero_buildup::trim_drag` estimates it from the CG and tail data, not yet wired in). The sizing polar itself is `CD0 + K1 CL^2` (no wave term); the wave term is a separate Korn/Lock evaluation at the cruise Mach (held at Mach 1.05 above that, see the supersonic tier). See [Optimization](../theory/optimization.md) |
| `[aero_cfd]` | `cd0`, `k1`, optional `cl_alpha_per_deg` and `source` from the SU2 tool, used as the sizing polar; `[aero_cfd.surrogate]` is the response surface the optimizer uses when wing geometry varies. See [External tools](../external-tools/index.md) | A CFD polar replaces `[aero]` and `[aero_buildup]` and the result notes say so, with a warning that absolute CD0 from the CFD tools is not validated (and, for an Euler run without a friction add-on, too low).
| `[high_lift]` | Flap and slat CLmax buildup and flap drag (Raymer Ch. 12): `from_high_lift` (default `false`), `flap_type`, `flap_chord_ratio`, `flap_span_fraction`, deflections, `le_device`, sweep, optional `cl_max_section`. With `from_high_lift = true` it replaces `aero.cl_max_takeoff`/`cl_max_landing` and adds the flap drag to `delta_cd0_takeoff`. See [High-lift buildup](../workflow/high-lift.md) |
| `[component_weights]` | `method`, `from_sizing` and `[component_weights.inputs]`: component weight buildups (Raymer general aviation, transport and fighter, Roskam Part V, Torenbeek, Nicolai) in the solve, shown as a grouped table in `acd run` and on the Buildup tab |
| `[survivability]` | Radar cross-section first look from simple shapes (fuselage, fins, edges, inlets) with shaping and RAM credits, detection range scaling as the fourth root of RCS; `[survivability.ir]` adds a band IR intensity (range scales as the square root). Report only: it never changes sizing |
| `[[stores]]` and `[store_options]` | Weapons and external stores (`name`, `count`, `mass`, `length`, `diameter`, `carriage` internal or external). Gives internal bay length, width, height and volume, external drag area and the CD0 increment (printed, not applied), and total store mass. Built-in public dimensions for AIM-9X, AIM-120C, Mk-82, GBU-12 and JDAM. See `examples/military_extras_fighter.toml` |
| `[technology]` | Component mass multipliers (`structure_factor`, `propulsion_factor`, `systems_factor`) and `growth_margin` (fraction of empty weight), applied inside sizing and shown in the weight buildup. See [Technology factors](../workflow/technology-factors.md) and `examples/technology_trainer.toml` |
| `[performance]` | `tank_capacity` (mass): usable fuel capacity behind the max-fuel and ferry points of the payload-range diagram. Absent uses 1.3 times the sized fuel, labelled as a placeholder. See [Performance charts](../workflow/performance-charts.md) |
| `[mdo.cost]` | Inputs of the cost objective: quantity, flight-test aircraft, wrap rates, engine and avionics cost, material factor. Edit them in the Editor's "Program cost" section |
| `[mdo.check_constraints]` | Opt-in: use design checks as optimizer constraints: carrier and solar W/S ceilings, stability static margin and tail volumes (`enabled`, `sections`, `checks`). Off by default. See [Design checks](../workflow/design-checks.md) |

## `[tools]` (optional)

Settings and inputs for the external analysis programs, in `[tools]`, `[tools.<tool>]` and `[tools.inputs]`. Ignored by the
solver; used by `acd tools` and the Tools tab. See [Using the tools](../external-tools.md). **A project file cannot choose which
program runs:** `path` and `helper_path` in it are ignored, so opening a downloaded or synced project cannot start a program
the file names. Set the program in the Tools tab, in the environment (`ACD_TOOLS_<NAME>_PATH` and
`ACD_TOOLS_<NAME>_HELPER_PATH`, for example `ACD_TOOLS_CALCULIX_PATH`) or by putting it on `PATH`.

## `[mdo]` (optional)

Ignored by `acd`; see [The `[mdo]` table](mdo-table.md).

## `[uncertainty]` (optional)

Input distributions for `acd uncertainty` and the Uncertainty tab; ignored by the solver. See [The `[uncertainty]` table](uncertainty-table.md).
## `[oml]` (optional)

Designer overrides for `acd oml`; ignored by the solver and the Python engine. Every key is optional and unknown keys are
an error. Keys: `class`, `aspect_ratio`, `taper`, `sweep_deg`, `tc`, `twist_deg`, `dihedral_deg`, `wing_position`
(`high|shoulder|parasol|mid|low`), `tail` (`conventional|t_tail|v_tail|cruciform|twin_fin|h_tail|none`), `engine_mount`, `n_engines`, `fuselage_length`,
`fineness`, `static_margin`, `crew`, `passengers`, `payload_density`, `horizontal_tail_volume`, `vertical_tail_volume`,
`n_vertical_tails`, `area_rule`, `front_area_fraction`, `n_rotors`, `taildragger`, `notes`. What is left out comes from
the class tables (Raymer ch. 4 to 6 and 11).

```toml
[oml]
class = "jet_trainer"
aspect_ratio = 4.5
```

## A minimal project

```toml
name = "Minimal jet"

[aero]
cd0 = 0.02
k1 = 0.1
cl_max_clean = 1.4
cl_max_takeoff = 1.8
cl_max_landing = 2.2

[propulsion]
kind = "high_bypass"

[masses]
payload = "1000 kg"

[[constraints]]
name = "Cruise"
type = "cruise"
altitude = "10000 m"
mach = 0.8

[sweep]
ws_min = 2000
ws_max = 6000
```


## `[modules]`

Optional. Chooses which optional app modules are shown, overriding what the project implies (UI only, never affects sizing). `enabled` and `disabled` are lists drawn from `vertical_lift`, `propeller`, `supersonic`, `electric`.

```toml
[modules]
enabled = ["vertical_lift"]
disabled = ["supersonic"]
```

## `[draft]`

Written by the new-project wizard. `class` is the preset the starting values came from, `defaults` lists the values still at their assumed starting value and `required` the inputs that must be set before the design is sized (both are JSON pointers such as `/aero/cd0`). The sizing ignores it; the app shows it as "default" badges and a checklist, and the report lists the assumed values.
