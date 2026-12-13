# AVIDES interface contracts (managed file)

Managed from the `BennyGodwinM/interface-contracts` repository (source of truth for the schemas). This tool's own agent implements the items below and marks them done. Do not edit schemas here; propose changes in interface-contracts. Last updated 2026-12-13 by the Tool Contracts project. Refreshed nightly.

Status: `todo` / `doing` / `done` / `blocked (waiting on Benny)`. Priority P1 (next) to P3.

## Contracts AVIDES produces or consumes

| Contract | Version | Role for AVIDES | AVIDES state (main 38265e7, v0.2.4) |
|---|---|---|---|
| `avides-to-alder` | 0.1.0 (proposed) | AVIDES exports sizing, masses, V-n speeds and polar for ALDER | no exporter. ALDER can instead read `solution.json`, the project TOML and V-n JSON (`acd loads --json`) |
| `orion-to-alder` | 0.1.0 | none (ORION to ALDER) | not relevant to AVIDES |

Required top-level fields of `avides-to-alder`: `schema_version`, `producer` (`tool`, `tool_version`, `project_name`), `unit_system`, `aircraft` (`category`), `sizing` (`mtow_kg`, `wing_area_m2`), `provenance`. SI only.

## Work items

| # | Pri | Status | Item | Reason |
|---|---|---|---|---|
| 1 | P1 | todo | Add an exporter, e.g. `acd export alder project.toml -o export.toml`, writing a document that validates against `avides-to-alder` 0.1 (SI, `schema_version` "0.1"). Add a golden test using `light_twin_far23` and validate it against the vendored schema. | ALDER's importer already accepts this format ("when AVIDES gains an exporter"). Without it ALDER depends on AVIDES's unstable internal JSON. |
| 2 | P1 | todo | Stamp a schema version in `solution.json` and the V-n JSON (e.g. `"schema": "acd-solution/1"`, as `acd-prop-blade/1` already does). | The JSON is raw serde of Rust structs, so renames silently break importers (conflict C8). |
| 3 | P2 | todo | Vendor the `avides-to-alder` schema and run interface-contracts `tools/check_vendored.py` in CI, pinning 0.1. | Detect drift between the exporter and the published schema. |
| 4 | P2 | blocked (waiting on Benny) | Map AVIDES `LoadCategory` values to ALDER categories in the exporter (ALDER's importer maps ga_normal, ga_utility, ga_aerobatic, transport and fighter one to one and bomber categories to `other`). Needs a confirmed mapping. | Conflict C3. |
| 5 | P2 | blocked (waiting on Benny) | Component weights carry no positions, but ALDER `mass.items` needs `position_m`. Decide whether AVIDES emits positions, or ALDER keeps closing the gap with a supplement file. | Conflict C4. |
| 6 | P3 | blocked (waiting on Benny) | Geometry frame and units for any exported geometry (ORION is x chord/downstream, y span, z up; ALDER x aft, y right, z up; AVIDES defines none). | Conflicts C1, C2. |
| 7 | P3 | todo | Accept a polar from ORION as a write-back, like the existing SU2 `[aero_cfd]` path (cd0, k1, cl_alpha_per_deg). | Gap: ORION results have no way back into sizing. |

## Done

- Sizing, loads speeds and polar outputs ALDER can read today (`acd run --out`, `acd loads --json`).
