# AVIDES interface contracts (managed file)

Managed from the `BennyGodwinM/interface-contracts` repository (source of truth for the schemas). This tool's own agent implements the items below and marks them done. Do not edit schemas here; propose changes in interface-contracts. Last updated 2026-12-14 by the Tool Contracts project. Refreshed nightly.

Status: `todo` / `doing` / `done` / `blocked (waiting on Benny)`. Priority P1 (next) to P3.

## Contracts AVIDES produces or consumes

| Contract | Version | Role for AVIDES | AVIDES state (main af12dfd, v0.6.5) |
|---|---|---|---|
| `avides-to-alder` | 0.1.0 (proposed) | AVIDES exports sizing, masses, V-n speeds and polar for ALDER | still no exporter. ALDER can instead read `solution.json`, the project TOML and V-n JSON (`acd loads --json`) |
| `orion-to-alder` | 0.1.0 | none (ORION to ALDER) | not relevant to AVIDES |
| ORION polar (`aero_cfd.toml`) | no contract yet | AVIDES reads CFD polars via `[aero_cfd]`; ORION now writes this table with `orion export-polar` | existing `[aero_cfd]` path. Contract status is open conflict C15 (waiting on Benny) |

Required top-level fields of `avides-to-alder`: `schema_version`, `producer` (`tool`, `tool_version`, `project_name`), `unit_system`, `aircraft` (`category`), `sizing` (`mtow_kg`, `wing_area_m2`), `provenance`. SI only.

## Work items

| # | Pri | Status | Item | Reason |
|---|---|---|---|---|
| 1 | P1 | todo | Add an exporter, e.g. `acd export alder project.toml -o export.toml`, writing a document that validates against `avides-to-alder` 0.1 (SI, `schema_version` "0.1"). Add a golden test using `light_twin_far23` and validate it against the vendored schema. | ALDER's importer already accepts this format ("when AVIDES gains an exporter"). Without it ALDER depends on AVIDES's unstable internal JSON. |
| 2 | P1 | todo | Stamp a schema version in `solution.json` and the V-n JSON (e.g. `"schema": "acd-solution/1"`, as `acd-prop-blade/1` already does). | The JSON is raw serde of Rust structs, so renames silently break importers (conflict C8). Progress seen 2026-12-14: `schemas/solution.schema.json` (title `avides-solution/1`) exists, but the file itself still carries no version key. |
| 3 | P2 | todo | Vendor the `avides-to-alder` schema and run interface-contracts `tools/check_vendored.py` in CI, pinning 0.1. | Detect drift between the exporter and the published schema. |
| 4 | P2 | blocked (waiting on Benny) | Map AVIDES `LoadCategory` values to ALDER categories in the exporter (ALDER's importer maps ga_normal, ga_utility, ga_aerobatic, transport and fighter one to one and bomber categories to `other`). Needs a confirmed mapping. | Conflict C3. |
| 5 | P2 | blocked (waiting on Benny) | Component weights carry no positions, but ALDER `mass.items` needs `position_m`. Decide whether AVIDES emits positions, or ALDER keeps closing the gap with a supplement file. | Conflict C4. |
| 6 | P3 | blocked (waiting on Benny) | Geometry frame and units for any exported geometry (ORION is x chord/downstream, y span, z up; ALDER x aft, y right, z up; AVIDES defines none). | Conflicts C1, C2. |
| 7 | P3 | todo | Accept a polar from ORION as a write-back, like the existing SU2 `[aero_cfd]` path (cd0, k1, cl_alpha_per_deg). | Gap: ORION results have no way back into sizing. |

## Done

- Sizing, loads speeds and polar outputs ALDER can read today (`acd run --out`, `acd loads --json`).
- `schemas/solution.schema.json` (`avides-solution/1`) and `schemas/mdo.schema.json` published and checked against examples (seen 2026-12-14). Item 2 stays open until the JSON itself carries the version.

## New needs seen 2026-12-14 (from ORION's own contract list; for AVIDES to decide)

- ORION needs a unit and axis statement next to exported geometry (STL/STEP) (ORION ORN-C-002), and reference values and flight condition per design point (ORN-C-004). Related to blocked items 4 to 6 (C1, C2).
- ALDER asks for `avides-to-alder` 0.2.0 fields (`geometry`, `balance`, `aero.cl_alpha_per_rad`, `loads.vb_eas_ms`); these are proposals in ALDER's list and not yet in the published contract. Do not implement until the contract is published.
- AVIDES's own `CONTRACTS.md` still lists ALDER and ORION as "role unknown"; the roles are in this file and in the requirements docs of interface-contracts.
