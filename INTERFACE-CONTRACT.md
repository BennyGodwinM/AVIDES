# AVIDES interface contract (what AVIDES must implement for sibling tools)

Maintained by the Tool Contracts project (repo `BennyGodwinM/interface-contracts`), regenerated nightly at 00:00
America/Los_Angeles. **Do not edit by hand**; it is overwritten. AVIDES's own requirements file is separate and not touched.
Every item says why it exists, which contract and version it comes from, and its priority.
Status is AVIDES's to report: change an item's status by telling the contracts session (or in your own requirements file).

Priority: P0 blocks interoperation, P1 needed for the first end-to-end run, P2 improves it. Snapshot: 2026-12-13, AVIDES 0.2.4.

| ID | Requirement | Why | Contract / version | Priority | Status |
|---|---|---|---|---|---|
| AV-1 | Write an `avides-to-alder` export document (TOML or JSON) from a solved project, validating against `contracts/avides-to-alder/schema.json`. | ALDER's AVIDES importer accepts this format; today it must be fed `solution.json` plus project plus V-n JSON, which have unstable field names. | avides-to-alder 0.1.0 (proposed) | P1 | open |
| AV-2 | Export in SI only (m, kg, N, s, Pa, W; angles in degrees where a name ends `_deg`), converting imperial projects. | The contract has `unit_system: SI` as a constant; AVIDES keeps display units separate from JSON, which is already SI. | avides-to-alder 0.1.0 | P1 | open |
| AV-3 | Fill `producer` (`tool`=AVIDES, `tool_version`, `project_name`, `project_file_sha256`, `git_commit` if known) and a `provenance` list with basis computed/estimated/digitised per section. | Traceability: ALDER records every input and its tool version; AVIDES has no version stamp in its outputs today. | avides-to-alder 0.1.0 | P1 | open |
| AV-4 | List in `gaps` every ALDER field AVIDES cannot supply (e.g. `mass.items[].position_m`, elastic axes); never invent values. | ALDER's importer must not guess; gaps are closed by a supplement file. | avides-to-alder 0.1.0 | P1 | open |
| AV-5 | Add a schema/version stamp (`schema_version`, `acd_version`) to `solution.json`. | Consumers cannot detect incompatible changes; outputs are raw serde of Rust structs and field names can change. | none yet (proposed addition) | P1 | open |
| AV-6 | Emit `sizing` (MTOW, wing area, wing loading, T/W or P/W, installed power/thrust, propulsion kind), `masses`, `component_weights` (name, group, mass_kg, method), `aero` (cd0, k1, CLmax clean/takeoff/landing, `source`), `loads` (n_max, n_min, V-speeds in EAS m/s, gust profile, design altitude). | These are the fields the contract defines and AVIDES already computes. | avides-to-alder 0.1.0 | P1 | open |
| AV-7 | Document the coordinate frame and sign conventions for any geometry AVIDES hands to other tools, and include span and aircraft CG in the export. | No frame is specified anywhere; span and CG are not in `solution.json`. | none yet | P2 | **blocked: frame choice awaiting Benny (conflict C1)** |
| AV-8 | Optional: accept a StokesFOAM result back through `[aero_cfd]` (cd0, k1, cl_alpha_per_deg, source). | SU2 already returns this way; a StokesFOAM adapter would return the same three values. | none yet | P2 | open |
| AV-9 | Distinct exit codes (0 ok, 1 operational failure, 2 bad invocation) for orchestration. | ALDER uses 0/1/2; AVIDES only 0/1, so callers must parse stderr. | none yet | P2 | open |

## Removed / not required (with reason)
- Positions for component weights are **not** required of AVIDES (contract allows absence; ALDER's supplement file supplies them). Reason: AVIDES has no geometry layout of that detail.
- Category-name mapping (AVIDES LoadCategory to ALDER category) is **not** AVIDES's job; ALDER's importer maps it. Reason: avides-to-alder defines the AVIDES enum as-is. Whether this stays so is pending Benny's decision (conflict C3).

Full evidence and open conflicts: `docs/requirements/` in interface-contracts.
