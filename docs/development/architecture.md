# Architecture

Crates: `acd-core` (engine), `acd` (CLI), `acd-ui` (app), `acd-mdo` and `python/acd_mdo` (OpenMDAO optimizer),
`acd-opt` (native optimizer), `acd-report`, `acd-tools` (external programs), `acd-oml`, `acd-prop`, `acd-airfoil`,
`acd-validation`, `acd-bench`, `acd-sync` (cloud sync client core) and `acd-sync-server` (reference sync server) and others.

`acd-core` has about 60 modules. They are grouped by domain in `acd_core::domains` (aero, weights, propulsion,
structures, rotorcraft, sizing, requirements, layout, project_io). Existing paths such as `acd_core::weights`
still work; the groups are the planned boundaries for splitting the crate into domain crates. The thin facade
(`Project`, `solve`, `Solution`, `Method`) will stay at the crate root. The split is done one domain at a time,
leaf domains first (rotorcraft, structures), so open feature branches keep merging cleanly.

The source of truth for each method is listed on the [validation page](../about/validation.md).

## First domain crates

The rotorcraft domain is the pilot: `acd-rotor` holds `rotorcraft`, `rotorcraft_ext`, `rotorcraft_oml`,
`rotor_requirements` and `ndarc_weights`, and `acd-atmosphere` holds the standard atmosphere they share. `acd-core`
re-exports them (`acd_core::rotorcraft`, `acd_core::atmosphere`), so no caller changed. The pattern works for any
domain that does not depend on `Project`; domains that do (weights, structures, loads) need their shared types
moved down first.

`acd-structures` is the second: `structures`, `loads` and `aeroelastics` (the report-level structures first looks), which
depend only on the atmosphere. `structures_weight` stays in `acd-core` because it reads the project. Items that
were crate-private in `loads` became public so `acd-core` can call them across the crate boundary.

`acd-units` (unit parsing and display) and `acd-vehicle` (balance, stability, supersonic, solar, landing gear and
materials) are the third and fourth. `acd-vehicle` depends on `acd-atmosphere`, `acd-units` and `acd-structures`;
`acd-core` re-exports everything, so `acd_core::units`, `acd_core::balance` and the rest are unchanged.

## Cloud sync crates

`acd-sync` holds the item model, the manifest, pull and push with conflict copies, the settings merge and the
`Transport` trait; it depends on no other AVIDES crate. Its HTTP client (`acd_sync::http`) is behind the
cargo feature `http`, which is off by default. `acd-sync-server` implements the same `Transport` over a
directory store and adds the HTTP routing and device tokens (`tiny_http`, MIT). The `acd` binary only links
the client when built with `--features sync`; `acd-ui` and the default `acd` build do not depend on either
crate. See [cloud sync](cloud-sync.md).
