# Output files

## `acd run --out DIR`

`solution.json`
: The complete Rust result.

  | Key | Contents |
  |---|---|
  | `name`, `axis_label`, `objective_label` | Labels |
  | `constraint_names` | Names of the thrust-type constraints, in the order of `per_constraint` |
  | `wing_loading_limit`, `wing_loading_driver` | The lowest ceiling (N/m²) and the constraint that sets it |
  | `wing_loading_limits` | `[name, N/m²]` for every stall and landing constraint |
  | `curve` | List over wing loading: `ws`, `required` (null if infeasible), `driver`, `per_constraint`, `objective` |
  | `surface` | `ws`, `loading` axes and `objective` flattened as `[i * len(ws) + j]` for `loading[i]`, `ws[j]`, null where infeasible |
  | `depth` | Only when the project has at least one of `[loads]`, `[structures]`, `[subsystems]`, `[installation]`, `[environment]`, `[aeroelastics]`. Keys `loads` (V-n diagram: speeds, load factors, `maneuver`, `gust_up`, `gust_down` polygons), `structures`, `subsystems`, `installation`, `environment`, `aeroelastics` (each present only with its table, the same numbers as the `acd loads`, `acd structures`, `acd subsystems`, `acd install`, `acd environment` and `acd aeroelastics` commands) and `errors` (tables that could not be evaluated, with the reason). Report only; never changes sizing |
  | `design` | `ws`, `loading`, `objective`, `wing_area`, `installed` (N or W), `active`, `per_constraint`, `sized` (`w0`, `payload`, `fuel`, `wing`, `engine`, `fixed`, `empty`, `mission`); `null` if no feasible point |

`curve.csv`
: `ws_N_m2, required_loading, driver, objective` along the envelope.

`surface.csv`
: `ws_N_m2, loading, objective`; empty where infeasible.

`report.html`
: The self-contained report ([Reports](../workflow/reports.md)).

Flight loads, structures, subsystems, installation, environment and aeroelastics
: Sections appear in the HTML, PDF buildup, Excel workbook (sheets `Loads`, `Structures`, `Subsystems`, `Installation`, `Environment`, `Aeroelastics`) and the full design report only for the tables the project has. The V-n diagram is drawn as a plot in the HTML, PDF and full report, and as an embedded chart (with its polygon data) in the workbook. A table that cannot be evaluated (for example `[loads]` without `vc_eas_ms`, or `[installation]` on a propeller project) is listed as "Not evaluated" with the reason instead of failing the report.

## `acd-mdo run --out DIR`

`mdo.json`
: The complete optimizer result.

  | Key | Contents |
  |---|---|
  | `engine` | Versions of OpenMDAO, NumPy, SciPy |
  | `status`, `solver` | Success flag, iterations, message, seconds |
  | `design` | The optimum: `ws`, `loading`, `objective`, weights, `mission` |
  | `constraints` | For each: `name`, `kind` (`loading`, `wing_loading`, `reachability`, `closure`), `g`, `active`, `multiplier`, `required`, `margin_percent` |
  | `kkt` | `stationarity`, `max_violation`, `complementarity`, `active_bounds`, `satisfied` |
  | `sensitivities` | For every input: `param`, `label`, `value`, `derivative`, `elasticity` |
  | `derivative_check` | Method, maximum errors, worst pair, `ok` |
  | `multistart`, `pareto`, `parametric` | Study results |
  | `reference` | Comparison with the Rust engine |
  | `envelope` | The envelope used for the starting point |

`mdo_constraints.csv`, `mdo_sensitivities.csv`, `mdo_pareto.csv`, `mdo_parametric.csv`
: The tables, in SI. Present only if the corresponding study was run.

`mdo_report.html`
: The self-contained optimizer report.

## From the desktop app

The **Reports** tab writes the formats you tick (PDF summary, PDF full buildup, Excel workbook, HTML, JSON, CSV) into the output folder you choose.
The file names are the same as for `acd run --format`; see [Reports](../workflow/reports.md).

## Run ID and marking on exports

Every export names the run that made it: `Run <id> | AVIDES <version>`, where the id is the first 12 hex digits of a
SHA-256 over the input hash, the version and the method. It is printed on every PDF page, at the foot of the HTML and
LaTeX reports and in the footer of every Excel sheet. `acd run` and the Report tab also write `run_info.json` beside the
files, with the run ID, the manifest below, the project's `[marking]` and any range warnings; this is how JSON and CSV
outputs carry it. The same input, version and method give the same ID. See [`[marking]`](project-file.md) for the banner.

## Run manifest

`acd run --manifest FILE` writes a replayable record of the run; see [`acd replay`](cli.md#cli-acd-replay).

Each full solve carries a `run_info` block: tool name and version, the project file `schema_version`, a SHA-256 of the project as AVIDES saves it (comments and layout of the original file do not count, any changed field does), the constraint method and the unit system. The HTML report prints it under the header so a result can be tied to the exact input and build. Live solves (sliders, sweeps) skip it for speed.
