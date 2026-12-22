# Command line

ACD has three executables. All are single files with no installer. `acd` also contains the optimizer as `acd mdo` and `acd engine`, which run the same engine as `acd-mdo`.

| Program | Purpose |
|---|---|
| `acd` | The fast Rust solver: constraint diagram, design point, reports |
| `acd-mdo` | The OpenMDAO optimizer: multipliers, sensitivities, Pareto, parametric studies |
| `acd-ui` | The desktop app ([tour](../getting-started/tour.md)) |

Exit status is 0 on success and 1 on error; errors are printed to standard error as
`error: <message>`.

(cli-acd)=
## `acd`

```{literalinclude} /_generated/cli/acd-help.txt
:language: text
```

(cli-acd-compliance)=
### `acd compliance`

`acd compliance project.toml [--format text|csv|json] [--units si|imperial]` solves the project
and prints the compliance matrix: every requirement with its source and basis, the loading it
demands at the design wing loading, the loading the design provides, the margin and a status
(`pass`, `pass (sizing)` for the requirement that sizes the design, or `FAIL`). The first line
reads `N of M met`. CSV and JSON are always in SI. The same matrix is the first view of the
Requirements tab in the desktop app.

(cli-acd-run)=
### `acd review`

`acd review project.toml --pdr|--cdr --out DIR [--class ID] [--date TEXT] [--units si|imperial]`
writes a PDR or CDR document package. See [Reports](../workflow/reports.md).

### `acd run`

```{literalinclude} /_generated/cli/acd-run-help.txt
:language: text
```

Solves the project and prints the summary. The solve time and thread count are printed on the
first line; the solver uses every logical core. With `--out DIR` it creates `DIR` if needed and
writes the four [output files](outputs.md). `--units` changes only the display, never the files.
`--format` writes reports in the formats you list (`pdf`, `xlsx`, `html`, `json`, `csv`, `full`, or `all`) into `--out` (default `./report`), and `--pareto w0,thrust` adds a trade study to the PDF and Excel reports. See [Reports](../workflow/reports.md). `--full` adds the full engineering design report (HTML, PDF, LaTeX source and an Excel data workbook), and `acd report` is an alias of `acd run`.

**Example.**

```console
$ acd run examples/turboprop_trainer.toml --units si --out out
```

```{literalinclude} /_generated/turboprop_trainer/run-si.txt
:language: text
```

(cli-acd-check)=
### `acd check`

```{literalinclude} /_generated/cli/acd-check-help.txt
:language: text
```

Parses and validates a project without solving: syntax, unit strings, required fields, and the
sanity rules (at least one constraint, `0 < ws_min < ws_max`, grids of at least 5 points,
positive `cd0` and `k1`, `beta` in (0, 1.2]).

```{literalinclude} /_generated/fighter/check.txt
:language: text
```

(cli-acd-replay)=
### `acd replay`

```{literalinclude} /_generated/cli/acd-replay-help.txt
:language: text
```

`acd run project.toml --manifest run.json` records the input (the project as AVIDES saves it), the version, method,
a hash of the whole solution and the headline numbers. `acd replay run.json` solves it again and compares. It prints
`reproduced bit for bit`, or `reproduced within tolerance` when the numbers agree to 1 part in a million, which is what
to expect on another operating system. It exits non-zero and lists each difference otherwise. The file formats of
`solution.json` and the manifest are published as JSON Schemas in `schemas/`.

(cli-acd-validate)=
### `acd validate`

```{literalinclude} /_generated/cli/acd-validate-help.txt
:language: text
```

Evaluates the [validation dossier](../about/validation.md) and prints each error and the per-class statistics.
Exits non-zero on a miss that is not documented, or on a documented miss that now passes.

(cli-acd-explain)=
### `acd explain`

```text
acd explain project.toml [--units si|imperial] [--json]
```

The deterministic design assistant, no external AI. Solves the project and prints, in plain
words: which requirements are active and why (the physics of each kind), the cost of each
requirement (change in the objective per 1 percent tighter, from finite differences on the
solver), what pins the wing loading, and a ranked list of levers (relax a requirement 10
percent, or improve a vehicle assumption such as CLmax, CD0 or wing mass 10 percent). `--json`
prints the same structure for scripts. Exits with an error when there is no feasible design.
The Diagram tab shows the same content under "Explain this design".

(cli-acd-example)=
### `acd example`

```{literalinclude} /_generated/cli/acd-example-help.txt
:language: text
```

Prints the bundled fighter project to standard output, as a starting point:

```console
$ acd example > mine.toml
```

(cli-acd-pareto)=
### `acd pareto`

```{literalinclude} /_generated/cli/acd-pareto-help.txt
:language: text
```

A multi-objective trade study with the Rust solver: evaluates a dense grid of designs, keeps the non-dominated ones and a
weighted-sum sweep. Objectives are `w0` (takeoff weight), `empty`, `fuel`, `area` and `thrust`; give two or three. For example:

```console
$ acd pareto examples/fighter.toml --objectives w0,thrust --sweep 0
```

```{literalinclude} /_generated/short/pareto-rust.txt
:language: text
:lines: 1-8
```

(cli-acd-trades)=
### `acd trades`

Sensitivity tornado, growth factors, carpet plots and DOE sweeps; see [Sensitivity, carpet plots
and growth factors](../workflow/trades.md).

```console
$ acd trades params   project.toml                 # the input ids
$ acd trades tornado  project.toml --percent 10    # -X/+X percent on every input
$ acd trades growth   project.toml                 # growth factors and ranking
$ acd trades carpet   project.toml --a ID:LO:HI:N --b ID:LO:HI:N --x fuel --y w0
$ acd trades doe      project.toml --var ID:LO:HI:LEVELS ... --sampling grid|lhs|random
```

All subcommands take `--format table|csv|json`, `--out FILE` and `--si`.

(cli-acd-trade)=
### `acd trade`

```{literalinclude} /_generated/cli/acd-trade-help.txt
:language: text
```

Requirements trades: re-solves the project with one requirement changed at a time and reports the cost in takeoff weight, fuel, wing area, thrust and cost. With no `--vary` it ranks every requirement the project has by its effect on takeoff weight. See [Requirements trades](../workflow/requirements-trades.md).

```console
$ acd trade examples/fighter.toml --vary range=300:900:5 --out trade
```

(cli-acd-surrogate)=
### `acd config`

Cited pros and cons of configuration choices, and a side-by-side sizing on the same requirements.

```console
$ acd config list tail
$ acd config info tail t_tail
$ acd config compare examples/class_transport.toml \
    --with arrangement=flying_wing --with wing_position=high,tail=t_tail --pros-cons
```

Each `--with` is one configuration, written as `key=value[,key=value]` with the keys
`arrangement`, `lift_system`, `wing_position`, `tail`, `engine_mount` and `engines`. The table
shows each case against the project as written. A note says when a choice does not change the
sizing (engine mount, for example, is drawing only) and when the factors behind a change are
placeholders. The points cite the textbooks by section; `acd config info <group> <id> --json`
includes the full titles. Rotorcraft types and variable sweep have pros and cons but are not
part of `compare`.

### `acd surrogate`

```{literalinclude} /_generated/cli/acd-surrogate-help.txt
:language: text
```

Fits a radial basis function or Kriging surrogate to a CSV run table (for example CFD or FEA results) and predicts at new points. `fit` reports the training fit and, with `--cv`, leave-one-out or k-fold cross-validation (RMSE, max error, R2) with a trust verdict. `predict` writes a CSV with the predictions, the Kriging standard deviation and an `in_range` flag that marks extrapolation. See [Surrogate models](../surrogate.md).

```console
$ acd surrogate fit runs.csv --inputs aoa,mach --output cl --model kriging --cv
$ acd surrogate predict runs.csv --inputs aoa,mach --output cl --at points.csv --out pred.csv
```

(cli-acd-uncertainty)=
### `acd uncertainty`

```{literalinclude} /_generated/cli/acd-uncertainty-help.txt
:language: text
```

Samples the project's `[uncertainty]` inputs (see [The `[uncertainty]` table](uncertainty-table.md)), solves every sample and reports
the distribution of the minimum-mass design, the probability that each constraint drives it, the probability that a fixed design
point stays feasible, rank-correlation and variance-share sensitivities, and a convergence check. `--robust` also finds the
(W/S, T/W) point that meets `--reliability` at the lowest expected mass. The run is seeded: the same seed gives the same numbers on any
number of threads. For example:

```console
$ acd uncertainty examples/uncertainty_fighter.toml --robust
$ acd uncertainty examples/fighter.toml --presets --samples 5000 --json
```

(cli-acd-loads)=
### `acd loads`

```console
$ acd loads examples/loads_light.toml --json vn.json
```

Solves the project, then prints the V-n envelope at the design point from the `[loads]` table: stall, VA, VB, VC and VD speeds, the gust alleviation factor and gust load factors, and the limit and ultimate load factors with the case that drives each. See [`[loads]`](project-file.md).

(cli-acd-install)=
### `acd install`

```console
$ acd install crates/acd-core/tests/data/installation_fighter.toml [--json]
```

Report only (jets). Solves the project, then prints installed thrust losses at the flight conditions of the `[installation]` table (inlet ram recovery, bleed and power extraction, nozzle losses and drag), the installed SFC, inlet capture and nozzle exit area, and the rubber-engine scaling of a reference engine. See [`[installation]`](project-file.md).

(cli-acd-engines)=
### `acd engines`

```console
$ acd engines [--json]
```

Lists the bundled engine catalog: id, name, kind, rated thrust or power, dry thrust, mass and SFC. Use an id in `[propulsion] engine = "<id>"`. See [Engine catalog](../workflow/engine-catalog.md).

(cli-acd-subsystems)=
### `acd subsystems`

```console
$ acd subsystems examples/subsystems_light_twin.toml [--json]
```

Report only. With `--aswing` it also runs the ASWING hook (when `aswing` is on `PATH` or in `[tools.aswing] path`; needs `[tools.aswing] commands` and scan rules `flutter_speed_ms` / `divergence_speed_ms`, in m/s EAS, because the eigenvalue output format is not documented) and compares those speeds with the same requirement; if ASWING is missing or yields no number, a note says so and the closed-form result stands. Solves the project, then reports the `[subsystems]` fuel tanks: usable volume against the volume the fuel needs, tank capacity, fuel CG travel as fuel burns, and the book fuel-system weight, and the electrical and hydraulic power budgets (peak and essential load, generators, battery, system weight), and thermal management (waste heat, ram-air heat exchanger, cooling drag, battery pack temperature rise). See [`[subsystems]`](project-file.md).

(cli-acd-structures)=
### `acd structures`

```console
$ acd structures examples/structures_light.toml [--json out.json]
```

Report only. Solves the project, then sizes the wing box bending material and the fuselage shell at the sized design point from the `[structures]` table, using the limit load factor from `[loads]` when the table gives none. See [`[structures]`](project-file.md).

(cli-acd-aeroelastics)=
### `acd aeroelastics`

```console
$ acd aeroelastics examples/aeroelastics_light.toml [--json out.json] [--aswing]
```

Report only. Solves the project, then reports the wing divergence speed (typical section, from the torsion frequency, mass and elastic-axis offset) and the flutter speed margin (AGARD 445.6 flutter speed index) against the required 1.15 x VD (14 CFR 25.629(b)(1)); VD comes from `[loads]` or `vd_eas_ms`. Preliminary and unswept; see [`[aeroelastics]`](project-file.md).

(cli-acd-concepts)=
### `acd concepts`

```console
$ acd concepts examples/concepts_light.toml [--top 10] [--json out.json]
```

Report only. Enumerates the morphological matrix of the `[concepts]` table, scores every candidate against the datum with a Pugh matrix, derives the criterion weights by AHP when pairwise comparisons are given (with the consistency ratio), and prints the ranking. It does not need a feasible design point. See [`[concepts]`](project-file.md) and [Concept generation and down-select](../workflow/concepts.md).

(cli-acd-decisions)=
### `acd decisions`

```console
$ acd decisions examples/decisions_light.toml [--status open|decided|superseded] [--json out.json]
```

Report only. Lists the `[[decision]]` log of the project newest first with its status counts. The same log appears as a block in `acd run`, as a "Decision log" section in the HTML report and as `decisions.csv`. See [`[[decision]]`](project-file.md) and [Decision log and design space](../workflow/decisions.md).

(cli-acd-classes)=
### `acd classes` and `acd new`

```{literalinclude} /_generated/cli/acd-classes-help.txt
:language: text
```

```{literalinclude} /_generated/cli/acd-new-help.txt
:language: text
```

`acd new --requirements mil3013|far25|far23` also applies a requirement set to the new project (`--engines 2|3|4` for `far25`,
`--turbine` and `--twin` for `far23`); see [Requirement sets](../workflow/requirements-presets.md).
`acd classes` lists the aircraft-class presets (`--sources` adds the note on which numbers were read from a book and which are
placeholders). `acd new --class trainer --payload "400 kg" --range "500 nmi" --out my.toml` writes a complete project
scaled to your numbers. See [Start from an aircraft class](../examples/short/start-from-a-class.md).

(cli-acd-fleet)=
### `acd fleet`

```console
$ acd fleet list [--class C] [--propulsion P] [--year-min Y] [--year-max Y] [--search TEXT] [--sort METRIC] [--sources]
$ acd fleet stats [--class C]
$ acd fleet regress [--class C ...] --x METRIC --y METRIC [--linear] [--at X]
$ acd fleet check project.toml [--class C ...]
```

Lists the historical aircraft database, prints per-class loading statistics, fits regressions (log-log unless `--linear`)
with R2, residual sigma and a 95 percent prediction band, and shows where the sized design of a project sits (percentile,
z-score, nearest peer). Metric ids: `w0 we s b ws tw pw wefrac dl ar vmax vcruise range year`. The data are approximate
public figures; see [Historical aircraft database](../workflow/aircraft-database.md).
(cli-acd-update)=
### `acd update`

`acd update` asks GitHub Releases whether a newer version exists and prints its release notes. `acd update --install` downloads
it, verifies the download against `SHA256SUMS.txt` and installs it (MSI or zip). `acd update --startup-check on|off` turns the
desktop app's check at startup on or off and exits. See [Install](../getting-started/install.md).

(cli-acd-tools)=
### `acd tools`

```{literalinclude} /_generated/cli/acd-tools-help.txt
:language: text
```

`acd tools detect` looks for the external programs (configured path first, then `PATH`) and probes their versions;
`acd tools run <tool> <project>` (`aviary` too: it prints an AVIDES against NASA Aviary table, see [NASA Aviary cross-check](../external-tools/index.md); `pynastran` reads the MYSTRAN deck back, see [pyNastran](../external-tools/index.md); `code_aster` is a template, use `--deck-only`; `ccblade` runs the `[tools.propeller]` blade through CCBlade and prints an AVIDES against CCBlade table, see [CCBlade](../external-tools/index.md); `openfoam` runs the simpleFoam RANS polar (screening, see [OpenFOAM RANS polar](../external-tools/index.md)); `flowunsteady` is a Julia template, use `--deck-only` (see [FLOWUnsteady](../external-tools/index.md)); `tigl` writes the CPACS airframe and exports exact STEP and IGES through TiGL, see [TiGL and TiXI](../external-tools/index.md); `cadquery` lofts the airframe into B-rep solids and exports STEP and STL through CadQuery, see [CadQuery](../external-tools/index.md); `rcaide` flies the sized jet through RCAIDE and prints an AVIDES against RCAIDE table, see [RCAIDE cross-check](../external-tools/index.md); `qblade` is detection only) sizes the project, writes the tool's input deck and runs the program (`--deck-only DIR` writes the deck and stops; for `aswing` this gives `wing.asw`, see [ASWING deck](../external-tools/index.md)). See
[External tools](../external-tools/index.md) and [Using the tools](../external-tools.md).

Each run records what was executed: the program path, its version line, SHA-256 hashes of the program and of every input file, the full command line, added environment variables, start and end times, exit code and the AVIDES run ID. The record is saved as `avides-provenance.json` in the work folder (also when the run fails), shown under **What was run** on the Tools tab, and included in `acd tools run --json`. Two runs of the same project have the same input hashes.

```{literalinclude} /_generated/short/tools-detect.txt
:language: text
```

(cli-acd-environment)=
### `acd environment`

```text
acd environment <project.toml>
```

Sizes the project and prints a report-only screening of mission fuel and CO2 (also per tonne-km), ICAO reference-cycle LTO NOx and a subsonic jet noise estimate at an observer distance. Settings come from the optional `[environment]` table ([project file reference](project-file.md)). LTO NOx needs `lto_fuel_flow_kg_s` and `nox_ei` from the ICAO Aircraft Engine Emissions Databank, and jet noise needs `jet_velocity_ms`; when an input is missing that part is skipped with a note. It exits with an error when there is no feasible design point. EPNL and propeller noise are not computed.
(cli-acd-import)=
### `acd import`

```
acd import <file> [--out project.toml] [--scale <metres per file unit>] [--airframe airframe.json]
```

Reads an AVL (`.avl`), OpenVSP (`.vsp3`), XFLR5 plane (`.xml`) or CPACS (`.cpacs`, or an `.xml` with a `<cpacs>` root) model and writes a starter project: placeholder
sizing, `[tools.inputs]` and `[stability]` filled from the geometry (reference area, span, MAC, aspect ratio, taper, sweep, dihedral, tail volumes, CG), and an
`[oml]` table with the imported planform (aspect ratio, taper, quarter-chord sweep, dihedral, twist, thickness, tail volumes, fuselage length) as designer overrides for
[`acd oml`](#cli-acd-oml). Without `--out` it prints the project. Notes on what was ignored or assumed go to stderr and into the project's comments.
The OpenVSP, XFLR5 and CPACS importers are experimental.

`--airframe FILE` also writes the imported surfaces (wing, horizontal and vertical tail, canard, winglets, each with sections, twist, incidence
and NACA 4-digit airfoil parameters) and bodies as an acd airframe model (JSON, the `acd_oml::Airframe` type). For AVL, `AFILE` airfoil files and `BFILE` body outlines named in the model are read
from the model's own folder (no absolute paths or `..`). `--scale` converts lengths in the file to metres. See
[Import an existing model](../workflow/import.md).

(cli-acd-oml)=
### `acd oml`

```text
acd oml <project.toml> --out DIR [--class C] [--formats stl,step,step-smooth,step-united,iges,svg,vsp3,vspscript,json,md] [--guided]
```

```{literalinclude} /_generated/cli/acd-oml-help.txt
:language: text
```

Solves the project, lays out an airframe from the result (wing, tails, fuselage, engines, gear, balance, area rule) and
writes the model files into `DIR`. `--formats` picks from the available model formats (`stl`, `step`, `step-smooth`, `iges`, `svg`, `vsp3`, `cpacs`, `vspscript`, plus the report
formats `json` and `md`); the default is all of them. `oml-report.json` and `oml-report.md` are always written and hold
every parameter with its source, the notes, the centre-of-gravity cases, static margin, gear, fuel volume and area-rule
check. `--class` takes a snake_case class id (for example `jet_fighter`, `ga_twin`, `uav_male`) and wins over `[oml] class`.
`step-united` is opt-in (not in the default set): it fuses the `step-smooth` solids into `airframe_united.step` with OpenCASCADE through
`tools/occ/unite.py`, which needs Python with `pip install cadquery-ocp` (`ACD_PYTHON` selects the interpreter, `ACD_OCC_TOOLS` the `tools/occ` folder); without them
it prints a message and is skipped. `--guided` also prints the parameter walkthrough. Layout overrides go in the project's [`[oml]` table](oml-table.md).
`step-smooth` writes `airframe_smooth.step` (B-spline and analytic surfaces instead of triangles), `vsp3` writes
`airframe.vsp3` for OpenVSP and `cpacs` writes `airframe.cpacs.xml` (CPACS 3.4); what was and was not checked for each is in
[Layout and OML](../workflow/layout-and-oml.md#exports).

:::{admonition} Versioning
`acd snapshot` (save, list, show, restore, delete, rename, tag, resolve) and `acd diff` are described on [Versions and comparison](../workflow/versions.md).
:::

(cli-acd-mdo)=
(cli-acd-airfoil)=
### `acd airfoil`

```console
$ acd airfoil generate --naca 2412 --out out
$ acd airfoil analyse --naca 23012 --re 6e6 --out out
$ acd airfoil design examples/airfoil/trainer_root.toml --out out
```

Airfoil sections: NACA 4- and 5-digit and CST coordinates (`.dat`), a first-pass screening estimate of lift slope, zero-lift angle, `cm_ac`, `cd0` and `cl_max`, and a constrained design over CST parameters. This is not a project section; it reads flags or a small design TOML. See [Airfoil sections and constrained design](../airfoil.md).

(cli-acd-vlm)=
### `acd vlm`

```console
$ acd vlm --span 10 --root-chord 1.2 --taper 0.6 --tail-span 3.5 --tail-x 4.5 --xcg 0.5
```

Native vortex-lattice screening of a wing and optional tail and fin: lift slope, induced drag, span efficiency, neutral point, static margin and sideslip derivatives; `--vtk file.vtk` writes the panels for ParaView. See [Vortex-lattice screening](../vlm.md).

## `acd-mdo`

```{literalinclude} /_generated/cli/acd-mdo-help.txt
:language: text
```

### `acd-mdo run`

```{literalinclude} /_generated/cli/acd-mdo-run-help.txt
:language: text
```

`--set KEY=VALUE` overrides an option of the project's [`[mdo]` table](mdo-table.md) for one run,
`--set engine=native` runs the built-in pure-Rust optimizer (no Python needed) when it supports the run, and falls back to OpenMDAO otherwise (the result's `native_fallback` says why); for example `--set multistart=16 --set optimizer=COBYLA --set objective=wing_area`. Values are
parsed as JSON when possible (numbers, `true`, lists, objects), otherwise taken as strings. `--json` prints the full result
instead of the summary, which is useful in scripts:

```console
$ acd-mdo run examples/fighter.toml --json | jq .design.objective
```

The summary lines are explained under [Optimizing](../workflow/optimizing.md).

### `acd-mdo engine`

```{literalinclude} /_generated/cli/acd-mdo-engine-help.txt
:language: text
```

Prints which Python and which engine package will be used, and the versions of OpenMDAO, SciPy
and NumPy, as JSON. Use it first when `acd-mdo` cannot start:

```{literalinclude} /_generated/engine.txt
:language: json
```

## `acd snapshot` and `acd diff`

Design versioning from the command line. Snapshots live in `<project>.acd-snapshots/` next to the project file.

```text
acd snapshot save project.toml --name baseline --note "first sizing"
acd snapshot list project.toml
acd snapshot restore project.toml baseline      # keeps unsaved work as an automatic snapshot first
acd diff project.toml@baseline project.toml     # inputs, results and what caused the change
acd diff a.toml b.toml --markdown --why
```

`acd diff` compares parsed values, so formatting, comments and the units written in the file never show up as changes. `--why` attributes the result change to each changed input and reports the interaction residual.

## Environment variables

| Variable | Meaning |
|---|---|
| `ACD_PYTHON` | Path to the Python interpreter `acd-mdo` should use |
| `ACD_MDO_ENGINE` | Folder containing the `acd_mdo` Python package |
| `RAYON_NUM_THREADS` | Limit the number of solver threads of `acd` and `acd-ui` |

## Scripting patterns

**Batch several projects.**

```powershell
Get-ChildItem projects\*.toml | ForEach-Object {
  acd run $_.FullName --out "out\$($_.BaseName)"
}
```

**Collect every design point into one table** (Python):

```python
import json, pathlib
rows = []
for f in pathlib.Path("out").glob("*/solution.json"):
    s = json.loads(f.read_text())
    d = s["design"]
    rows.append((s["name"], d["ws"], d["loading"], d["sized"]["w0"]))
```

**Fail a build when the design is infeasible.** `acd run` exits with status 0 even if no design
exists, so test the output: `design` is `null` in `solution.json` when no feasible point was found.
