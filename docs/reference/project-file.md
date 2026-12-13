# The project file

A project is a [TOML](https://toml.io) file. Every dimensional quantity may be a **number in SI**
or a **string with a unit** (`"5000 ft"`, `"250 kt"`, `"100 psf"`); see [Units](units.md).
`acd` **ignores keys it does not know**, so a misspelled optional key silently falls back to its default: check spelling against this page when a number seems to have no effect.

The bundled projects (`examples\fighter.toml`, `turboprop_trainer.toml`, `tactical_airlifter.toml`,
`male_uav.toml`) are complete, commented templates.

## Top level

| Key | Type | Default | Meaning |
|---|---|---|---|
| `name` | string | required | Shown in reports and the app |
| `units` | `"si"` or `"imperial"` | `"si"` | Display units |
| `objective` | `"takeoff_weight"`, `"empty_weight"`, `"fuel_weight"` | `"takeoff_weight"` | What the Rust solver minimizes. (`acd-mdo` has more; see `[mdo]`.) |
| `method` | `"mattingly"`, `"torenbeek"`, `"loftin"` | `"mattingly"` | Constraint formulation for takeoff and landing; see [Methods](../theory/methods.md) |
| `layout` | `"conventional"`, `"canard"`, `"tandem_wing"`, `"flying_wing"`, `"blended_wing_body"`, `"twin_boom"`, or a `[layout]` table | `"conventional"` | Airframe arrangement; see [Layouts](../theory/layouts.md) |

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

## `[propulsion]`

| `kind` | Extra keys (defaults) |
|---|---|
| `high_bypass` | `throttle_ratio` (1.07) |
| `low_bypass_dry` | `throttle_ratio` (1.0) |
| `low_bypass_max` | `throttle_ratio` (1.0) |
| `turbojet` | `throttle_ratio` (1.0), `military` (false) |
| `propeller` | `eta` (0.8), `lapse` (`"piston"` or `"pressure_ratio"`; default `"piston"`) |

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
| `loiter` | `name`, `endurance`, `sfc` |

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
| `kind` | `"simple"` (default), `"raymer"`, `"roskam"`, `"raymer_custom"`, `"roskam_custom"` |
| `class` | Class name of the book table (for `raymer` and `roskam`) |
| `reference_loading`, `reference_wing_loading` | Optional adjustments that tie a statistical regression to the design point |

See [Weight models](../theory/weights.md) and `examples/weights_*.toml`. The custom kinds take your own regression constants.

## `[tools]` (optional)

Paths and inputs for the external analysis programs, in `[tools]`, `[tools.<tool>]` and `[tools.inputs]`. Ignored by the
solver; used by `acd tools` and the Tools tab. See [Using the tools](../external-tools.md).

## `[mdo]` (optional)

Ignored by `acd`; see [The `[mdo]` table](mdo-table.md).

## `[oml]` (optional)

Designer overrides for `acd oml`; ignored by the solver and the Python engine. Every key is optional and unknown keys are
an error. Keys: `class`, `aspect_ratio`, `taper`, `sweep_deg`, `tc`, `twist_deg`, `dihedral_deg`, `wing_position`
(`high|mid|low`), `tail` (`conventional|t_tail|v_tail|twin_fin|none`), `engine_mount`, `n_engines`, `fuselage_length`,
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
