# Architecture

Crates: `acd-core` (engine), `acd` (CLI), `acd-ui` (app), `acd-mdo` and `python/acd_mdo` (OpenMDAO optimizer),
`acd-opt` (native optimizer), `acd-report`, `acd-tools` (external programs), `acd-oml`, `acd-prop`,
`acd-validation`, `acd-bench` and others.

`acd-core` has about 60 modules. They are grouped by domain in `acd_core::domains` (aero, weights, propulsion,
structures, rotorcraft, sizing, requirements, layout, project_io). Existing paths such as `acd_core::weights`
still work; the groups are the planned boundaries for splitting the crate into domain crates. The thin facade
(`Project`, `solve`, `Solution`, `Method`) will stay at the crate root. The split is done one domain at a time,
leaf domains first (rotorcraft, structures), so open feature branches keep merging cleanly.

The source of truth for each method is listed on the [validation page](../about/validation.md).
