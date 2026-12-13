# Scripting API and plugins

The OpenMDAO engine (`python/acd_mdo`) has a public Python interface for scripts and notebooks, and a
plugin SDK for adding your own models. Everything here runs in the Python engine. Install it with
`pip install openmdao numpy scipy` and put `python/` on `PYTHONPATH` (or `pip install -e python`).

## Scripting API: `acd_mdo.api`

```python
from acd_mdo import api

proj = api.load_project("examples/fighter.toml")        # path, TOML text, dict or Project
api.size(proj, ws=3500.0)                                 # masses, areas, driving constraint
api.analyze_constraints(proj, n=50)                       # required loading per constraint over W/S
result = api.optimize(proj, multistart=4)                 # the OpenMDAO optimizer, [mdo] keys as kwargs
rows = api.sweep(proj, {"masses.payload": [1500, 1800, 2100]}, workers=4)
api.to_csv(rows, "sweep.csv"); api.to_json(result, "mdo.json")
```

All numbers are SI. Results are plain `dict`/`list`/`float` values. Parameter paths are the dotted names listed
in the [parameter reference](parameters.md), for example `aero.cd0` or `constraints.2.altitude`.

| Function | Returns |
|---|---|
| `load_project(source, plugins=None, options=None)` | `Project` (`.project` normalised SI dict, `.options`, `.with_params({...})`) |
| `size(proj, ws=None, loading=None)` | dict: `w0, fuel, empty, wing_area, installed, cost, ws, loading, required_loading, driver, ok` |
| `analyze_constraints(proj, ws_values=None, n=50)` | dict: `ws, envelope, driver, constraints{name: [...]}, ws_max, wing_loading_cap, cap_driver` |
| `optimize(proj, **mdo_options)` | the full result of `acd mdo --json` |
| `sweep(proj, params, mode, analysis, workers, executor, ws, options)` | list of row dicts, input order |
| `run_cli(path, out, plugins, set_options)` | result dict from the Rust `acd mdo --json` (`ACD_BIN` or `acd` on PATH) |
| `to_csv(rows, path=None)`, `to_json(obj, path=None)`, `flatten(row)` | text (and file) |

`sweep` runs the Cartesian product (`mode="grid"`) or paired values (`mode="zip"`). `analysis="size"` is
fast envelope sizing; `analysis="optimize"` runs a full optimization per point. With `workers > 1` points run
in a `concurrent.futures` pool: processes by default (`executor="process"`; the script needs an
`if __name__ == "__main__":` guard because workers re-import it) or threads. A failing point yields
`{"status": "error", "error": "..."}` and the batch continues.

Errors are `ProjectError` (bad input), `MdoError` (no feasible design, missing `acd`) and `PluginError`; all
subclass `ValueError` or `RuntimeError` and carry a message naming the field or plugin.

Stable interface: the names in `acd_mdo.api.__all__`, the documented keys above and the plugin signatures below
are stable within SDK version 1. Other result keys may be added, never removed.

## Plugin SDK: `acd_mdo.plugins`

A plugin is a `.py` file that registers functions with decorators. See
`examples/scripting/example_plugin.py` (one of each kind) and `examples/scripting/fighter_plugin.toml`.

| Decorator | Signature | Returns |
|---|---|---|
| `@aero_model(name, params={...})` | `fn(aero, project, params)` | dict of overrides: `cd0, k1, k2, cl_max_clean, cl_max_takeoff, cl_max_landing, delta_cd0_takeoff` |
| `@weight_model(name, params={...})` | `fn(w0, project, params)` | empty-weight fraction `We/W0`, in (0, 1) |
| `@constraint_kind(name, params={...})` | `fn(constraint, aero, propulsion, ws, params)` | required thrust or power loading |
| `@mission_segment(name, params={...})` | `fn(segment, aero, ws, beta, project, params)` | `W_end/W_start` in (0, 1], or `(fraction, l_over_d)` |

`params` declares the plugin's numeric parameters and their defaults; the project may override only those.
`aero` is the effective polar after layout, buildup, CFD and geometry. Inputs and results may be complex
numbers because the optimizer differentiates by complex step: use `numpy` functions and plain operators, and
avoid `abs()`, `max()`, `min()`, `float()` and branching on values. The optimizer's derivative check
(`check_totals`) reveals a plugin that breaks this. Plugin parameters are fixed data, not design variables.

### Selecting plugins in a project

Selections go in the free-form `[mdo.plugin]` table, which the Rust parser passes through:

```toml
[mdo.plugin]
aero_model = "riblet_drag"
weight_model = "composite_airframe"
files = ["my_plugin.py"]            # optional extra files or folders

[mdo.plugin.params.riblet_drag]
cd0_reduction = 0.04

[[mdo.plugin.constraints]]          # appended to the constraints
kind = "supercruise"
name = "Supercruise M1.2"
beta = 0.9
params = { mach = 1.2, altitude = 11000.0 }

[[mdo.plugin.mission]]              # inserted before segment `index` (default: at the end)
kind = "combat_allowance"
index = 4
```

### Where plugins are found

1. `--plugin PATH` (file or folder, repeatable) on `acd mdo` and `python -m acd_mdo`, or `plugins=[...]` in `load_project`.
2. Folders in `ACD_PLUGIN_DIR` (separated by `;` on Windows, `:` elsewhere).
3. `%APPDATA%\acd\plugins` (Windows) and `~/.config/acd/plugins`.
4. Files named in `ACD_PLUGINS`.

Files starting with `_` in a folder are skipped. A file is re-imported when it changes. Registering a name
already registered by another file is an error.

### Errors

Every failure names the plugin: unknown names list what is registered; a wrong signature, an unknown
parameter, a non-numeric or non-finite return value, an out-of-range fraction or `We/W0`, non-positive
`cd0`/`k1`, or an exception inside your function all raise `PluginError` with the kind and name.

### What plugins cannot do on the Rust-only path

Plugins are Python code, so they run only in the OpenMDAO engine. `acd run`, `acd solve`, the Rust constraint
diagram, reports built from the Rust solution and the desktop app's constraint diagram do not see them. `acd mdo`
does run them (it forwards `--plugin` to the engine), but it still computes the Rust reference solution first, from
the project without the plugins, so the "vs Rust" comparison shows the plugin's effect rather than a parity
check. A binary without Python and OpenMDAO installed cannot use plugins at all. The parity guarantee between
the two engines holds only for projects without `[mdo.plugin]`. Plugins also cannot add fields to the Rust
project schema, change the Rust unit parsing, or add optimizers or design variables.
