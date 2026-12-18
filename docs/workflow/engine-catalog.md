# Engine catalog and rubber-engine scaling

ACD sizes the engine as a number: the sea-level static thrust (or shaft power) the constraints ask for. The engine catalog answers the next question, which real engine is close to that number and how much would it have to be stretched. It is report only: choosing an engine never changes the sizing.

## Choosing an engine

```toml
[propulsion]
kind = "high_bypass"
throttle_ratio = 1.07
engine = "cfm56-7b27"        # an id from `acd engines`

[installation]
engines = 2                  # the sized thrust is split between the engines (default 1)
```

`acd engines` lists the catalog (`acd engines --json` for scripts). In the app, the Propulsion section of the editor has a Catalog engine picker that lists only the engines that suit the chosen engine type. A high-bypass project takes turbofans, the low-bypass types take low-bypass turbofans, the turbojet type takes turbojets, and the propeller type takes turboprop and piston engines. A mismatch or an unknown id is an error when the project loads.

`acd run` and the HTML report then show the engine, the scale factor, the scaled mass, length and diameter, and the SFC. Examples: `examples/engine_catalog_transport.toml` (CFM56-7B27, scale factor 1.05) and `examples/engine_catalog_trainer.toml` (Walter M601, scale factor 0.76).

## The scaling laws

The scale factor is the required rating per engine over the catalog rating, SF = T_required / T_catalog (kW for shaft engines). For afterburning engines the catalog rating is the maximum (afterburning) thrust for `low_bypass_max` and `turbojet` with `military = false`, and the dry thrust for `low_bypass_dry` and `military = true`, matching the lapse model that sized the thrust.

| Quantity | Jet engines | Shaft engines | Source |
|---|---|---|---|
| Length | L = L_cat SF^0.4 | SF^0.5 | Raymer Eq. (10.1); Nicolai Eq. (18.4) with n = 1 |
| Diameter | D = D_cat SF^0.5 | SF^0.5 | Raymer Eq. (10.2); Nicolai Eq. (18.3) |
| Mass | W = W_cat SF^1.1 | SF^1.0 | Raymer Eq. (10.3); Nicolai Eq. (18.1) with n = 1 |
| SFC | unchanged | unchanged | Nicolai Eq. (18.2): constant exhaust velocity, thrust proportional to airflow |

Nicolai's weight exponent n runs from 0.8 to 1.3, so the report also prints the mass range that spans. Mattingly's AEDsys scales thrust and mass flow together with the thrust scale factor (TSF), so specific quantities such as TSFC do not change with size. The book defines TSF as F_SL / T_req in one sentence, but its worked printout (TSF 0.9372 reduces 200 lbm/s to 187.45 lbm/s) uses the multiplier T_req / F_SL, which is the SF above. Raymer's suggestion that a newer engine could burn 10 to 20 percent less fuel and weigh the same less is a technology allowance that you apply yourself.

The scale factor is flagged when it is outside 0.7 to 1.4. That range is a rule of thumb of this program, not a book value: beyond it the mass and envelope are an extrapolation, so choose a closer engine or change the number of engines.

## What is in the catalog

`data/engines/catalog.toml` is plain TOML, embedded in the program at build time. Every engine has a `source` and an `approximate` list naming the fields that are rounded or uncertain. The figures are widely published public values (rated sea-level static thrust or power, mass, bare-engine envelope, SFC) taken from manufacturer data sheets and encyclopedic summaries and rounded; they are suited to first-look sizing, not installation design. The envelope is the bare engine, without nacelle, inlet or nozzle extension. Check the manufacturer data before relying on a number, and correct the catalog if you find an error. Engines with an afterburner list both the dry and the maximum rating.

## Python engine

`acd_mdo.engines` reads the same catalog and mirrors the scaling (`engines.scale(prop, required_kn_or_kw)`); the parity test compares it with the Rust report for every example. The project loader accepts and checks `propulsion.engine`. The catalog is found next to the repository, or at the path in `ACD_ENGINE_CATALOG`.

## Limits

* Report only. The sizing still uses the lapse models and the `engine_specific` mass input; it does not use the catalog engine's own mass or lapse.
* Installed performance is not modelled here; see `acd install` and its `[installation.engine]` rubber engine for inlet and nozzle sizing.
* One engine model per project, and all engines are the same size.

## What is in the catalog

The catalog holds 37 engines: high-bypass and low-bypass turbofans, turbojets, turboprops and piston engines, from light aircraft to transport and fighter classes (run `acd engines` for the list). Each entry cites the article its figures were read from and lists the fields that are rounded or uncertain. An engine is only listed when its source gives a sea-level static rating, a mass and a fuel consumption at a stated rating; engines whose sources give only cruise fuel consumption or ranges (CF34, LEAP, CF6, F135 and others) are left out rather than guessed. The PT6A-34 was removed because no source we could read (Wikipedia's PT6 table, the EASA data sheets for the PT6A-41, -67 and PT6T series) gives its mass or fuel consumption; the PT6A-42 and PT6A-67B are listed instead.
