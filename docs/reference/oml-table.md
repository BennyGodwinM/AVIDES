# The `[oml]` table

{bdg-info}`partial` The fields below are the `Overrides` of the `acd-oml` crate, which `acd oml` reads from the
project file.

The optional `[oml]` table holds designer overrides for the automatic layout
([Layout and OML](../workflow/layout-and-oml.md)). `acd run`, the solver and the OpenMDAO engine ignore it.
**Every key is optional**; a key you leave out is chosen from the aircraft-class tables
([theory](../theory/oml.md)). **Unknown keys are an error** (`[oml]: unknown field ...`), so a typo cannot
pass silently.

| Key | Type and unit | Default | Meaning |
|---|---|---|---|
| `class` | string (class id) | inferred from the Mach number, propulsion and weight | Aircraft class; selects the statistical tables. `sailplane`, `homebuilt`, `ga_single`, `ga_twin`, `agricultural`, `twin_turboprop`, `flying_boat`, `jet_trainer`, `jet_fighter`, `mil_cargo_bomber`, `jet_transport`, `uav_tactical`, `uav_male`, `uav_hale`. `--class` on the command line wins. |
| `aspect_ratio` | number, dimensionless | class table (3.5 fighter, 9 transport, 18 MALE UAS, ...) | Wing aspect ratio $b^2/S$. |
| `taper` | number, dimensionless | $0.2(2-\Lambda_{c/4})$, 0.15 to 0.5; 0.2 supersonic start; 0.45 below Mach 0.6 | Wing taper ratio $c_t/c_r$. |
| `sweep_deg` | number, deg | Korn search (subsonic), Mach-angle rule (supersonic), 0 (low speed) | Wing **quarter-chord** sweep. Setting it skips the sweep rules. |
| `tc` | number, fraction of chord | 0.04 to 0.13 by Mach number, trimmed by the Korn check | Mean wing thickness ratio. |
| `twist_deg` | number, deg | −1 fighter and trainer, −3 others, −4 flying wing | Wing tip twist, nose up positive. |
| `dihedral_deg` | number, deg | Raymer Table 4.2 by wing position | Wing dihedral. |
| `wing_position` | `"high"`, `"shoulder"`, `"parasol"`, `"mid"`, `"low"` | by class (high for cargo, mid for fighters, low for transports) | Vertical position of the wing on the fuselage. |
| `tail` | `"conventional"`, `"t_tail"`, `"v_tail"`, `"twin_fin"`, `"none"` | by layout and class | Tail arrangement. `none` for layouts with their own surfaces. |
| `engine_mount` | `"buried"`, `"wing_pods"`, `"aft_fuselage"`, `"nose"`, `"wing_tractor"`, `"pusher"` | by class | Where the engines go. |
| `n_engines` | integer | from thrust or power (1 or 2) | Number of engines. |
| `fuselage_length` | number, m | Raymer Table 6.3, $aW_0^C$ | Fuselage length. Left out, the design pass may stretch it (up to 3x) when the static margin target cannot otherwise be reached. |
| `fineness` | number, dimensionless | class (6.5 to 9.5) | Fuselage length over equivalent diameter. |
| `static_margin` | number, fraction of MAC | 0.05 fighters, 0.12 GA, 0.10 others | Target static margin at the aft CG; sets the wing position. |
| `crew` | integer | by class (0 UAS, 1 fighter, 2 transports and trainers) | Crew at 95 kg each, sets the cockpit length. |
| `passengers` | integer | 0 | Passenger seats; lengthens the cockpit of classes that have no fixed length. |
| `payload_density` | number, kg/m³ | 115 GA and transports, 170 cargo, 250 UAS, 300 others | Bulk density of the payload; sets the payload bay volume. |
| `horizontal_tail_volume` | number, dimensionless | Raymer Table 6.4 | $C_\text{HT}$. |
| `vertical_tail_volume` | number, dimensionless | Raymer Table 6.4 | $C_\text{VT}$. |
| `n_vertical_tails` | integer | 2 for twin-fin or a twin-engine fighter, else 1 | Number of vertical tails. |
| `area_rule` | boolean | true when the highest Mach number is 0.95 or more | Waist the fuselage to follow the Sears-Haack area distribution. |
| `front_area_fraction` | number, fraction of wing area | 0.20 canard, 0.5 tandem, joined and box wing | Share of the total lifting area carried by the canard or front wing. Left out for a canard or tandem layout, the design pass reduces it (down to 0.10) when the static margin target, or the gear table, cannot otherwise be met; the report notes it. |
| `n_rotors` | integer | 2 tiltrotor, 4 lift-plus-cruise | Number of lift or tilt rotors. |
| `rotorcraft` | table (`acd rotor` project format) | none | Rotor counts, per-group radii, blade counts, mounts, roles and tilt range from rotorcraft sizing (optional group keys `radius_m`, `blades`, `mount`, `stowed_in_cruise`; cruise propeller radius from Raymer Eq. 10.23, a rule of thumb); replaces `n_rotors` and the class-table rotors. See [Rotors from rotorcraft data](../workflow/layout-and-oml.md#rotors-from-rotorcraft-data). |
| `taildragger` | boolean | false | Taildragger instead of tricycle gear. Recorded; the placement is still tricycle, but the propeller clearance check uses the taildragger value of 0.23 m (9 in). |
| `notes` | string | none | Reserved so project files stay stable (weapons, stores and external tanks are not modelled). |

```toml
[oml]
class = "jet_trainer"
aspect_ratio = 4.5
sweep_deg = 25.0
wing_position = "low"
tail = "conventional"
static_margin = 0.08
```

An absent table gives all defaults. A bad value (a negative number is not checked, but a wrong type or an
unknown class, tail or mount name is) stops the command with `[oml]: ...` and the list of accepted values.

## Related

* [Layout and outer mold line](../theory/oml.md): what each default is and where it comes from.
* [Command line](cli.md): `acd oml`, `--out`, `--class`, `--formats`, `--guided`, and the
  [workflow page](../workflow/layout-and-oml.md).
* [The project file](project-file.md).
* [Import an existing model](../workflow/import.md): `acd import` writes an `[oml]` table from an AVL, OpenVSP, XFLR5 or CPACS model.
