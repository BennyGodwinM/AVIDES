# External analysis tools

macOS: tools are looked up in the app bundle (`Contents/Resources/tools`), then PATH, `/opt/homebrew/bin` and `/usr/local/bin`.

The `acd-tools` crate lets the app drive higher-fidelity programs that you install yourself.
Nothing is bundled and nothing runs automatically: every run is an explicit call
(`acd tools run ...`, or `JobManager::submit` from the UI). Each run gets its own work
directory under the system temp directory (or `work_root`); directories are kept so you can
open the outputs, and `acd-run.log` holds the captured output.

## Commands

```
acd tools detect [project.toml]        # find tools (configured path, then PATH), probe versions
acd tools run <tool> project.toml      # size the project, write the deck, run, print results
acd tools run <tool> project.toml --deck-only DIR   # only write the input deck(s)
```
Tools: `aswing`, `dust`, `mbdyn`, `mystran`, `calculix` (alias `ccx`).

## Settings (in the project file)

```toml
[tools]
work_root = "D:/acd-runs"      # optional
[tools.calculix]
enabled = true
# path is ignored in a project file (security): set ACD_TOOLS_CALCULIX_PATH, the Tools tab, or use PATH
timeout_s = 600
extra_args = []
[[tools.calculix.scan]]        # optional log scraping: first number after the text
name = "tip_deflection_m"      # typed names: tip_deflection_m, max_stress_pa, flutter_speed_ms,
after = "tip deflection"       # divergence_speed_ms, cl, cd, trim_alpha_deg; others go to `extra`
[tools.inputs]                 # geometry/material not in the sizing project
aspect_ratio = 8.0
taper = 0.4
sweep_le_deg = 0.0
thickness_ratio = 0.12
youngs_modulus_pa = 70e9
load_factor = 1.0
speed_ms = 60.0
n_elements = 10
```
Span, area and masses come from the optimal design point; aspect ratio, taper, sweep and
material come from `[tools.inputs]` because the sizing project has no such data.

## What each hook does

| Tool | You install | Deck generated | Verification |
|---|---|---|---|
| CalculiX | `ccx` (dhondt.de) | `wing.inp`: half-wing as B31 beam chain, clamped root, chord-weighted lift at nodes, static step, `U` and `S` printed | Partial |
| MYSTRAN | `mystran` (github.com/MYSTRANsolver/MYSTRAN) | `wing.dat`: SOL 101, GRID/CBAR/PBAR/MAT1/SPC1/FORCE, displacements | Partial |
| ASWING | `aswing` (MIT licence, Mark Drela) | `wing.asw` (global blocks plus a half-wing beam with EI, GJ, EA and weight per span from the sized wing) and `wing.commands.txt` (unverified command suggestions) | Partial; run still needs your `commands` |
| pyNastran | Python with `pip install pyNastran` | reads `wing.dat` (the MYSTRAN deck) and re-writes it; report CSV | Partial |
| Code_Aster | `run_aster` | skeleton `wing.comm` (never run) | Template only |
| CCBlade | Python with `pip install wisdem` | `ccblade_case.json` (blade stations, points, polar tables from the AVIDES polar) and `ccblade_run.py`; comparison CSV | Partial |
| TiGL, TiXI | Python of a conda environment with `tigl3` and `tixi3` (`-c dlr-sc`) | the CPACS file of the airframe (`airframe.cpacs.xml`), `tigl_run.py`; exact STEP and IGES and a comparison CSV | Partial |
| CadQuery | Python with `pip install cadquery` | `cadquery_case.json` (airfoil section outlines and body stations laid out like `acd oml`) and `cadquery_run.py`; solids as STEP and STL, comparison CSV | Partial |
| FLOWUnsteady | `julia` (the package is checked with `Base.find_package`) | skeleton `flowunsteady_case.jl` for a tiltrotor or eVTOL wing with its rotors (needs `[oml.rotorcraft]`); runs to completion in the weekly CI smoke, not validated | Template only |
| OpenFOAM | `simpleFoam` from an ESI package install (GPL-3, separate program) and `gmsh` | the SU2 half wing meshed to `wing.msh`, one `case_a<angle>/` per angle for `simpleFoam` (k-omega SST, wall functions), `forceCoeffs` read back into the `[aero_cfd]` polar; screening only, the Gmsh mesh has no boundary layer | Partial |
| RCAIDE | Python with `pip install RCAIDE_LEADS` (AGPL-3.0) | `rcaide_case.json` (the sized jet) and `rcaide_run.py`; RCAIDE's own weights, aerodynamics and mission; comparison CSV | Partial |
| QBlade | `QBlade` (GPL, separate program) | detection only, no deck | Not run |
| DUST | `dust_pre` and `dust` in one directory | skeleton `dust_pre.in`, `dust.in` | Template only |
| MBDyn | `mbdyn` | skeleton with the `begin: data;` block | Template only |

Results fill `ToolResult` only with what the tool really provides:
CalculiX gives tip deflection (max |uz|) and peak von Mises stress from `.dat`;
MYSTRAN gives tip deflection from the `.F06` displacement table (no stress recovery requested);
MBDyn gives max vertical node travel from `wing.mov` if your deck writes it;
DUST returns its HDF5 files as artifacts (no HDF5 reader, to avoid system libraries);
ASWING returns the files it wrote. Flutter/divergence/CL/CD for ASWING and DUST are obtained
only through your `[[tools.<tool>.scan]]` rules.

## Verified versus template-only

Research was done in this build; some official sites could not be read (the ASWING
`asw_doc.txt` is blocked to automated access by robots.txt; DUST and MYSTRAN manuals and the
MBDyn chapters 4 and 8 were not retrievable).

* CalculiX: keywords `*NODE *ELEMENT *MATERIAL *ELASTIC *DENSITY *BOUNDARY *STATIC *CLOAD
  *NODE PRINT *EL PRINT` and the `.dat` headers were confirmed from the 2.21 manual,
  section 5.1 examples. `B31`, `*BEAM SECTION ... SECTION=RECT` (dimension order n1 then n2,
  third line = n1 direction cosines) are from the keyword chapter and were not re-checked.
* MYSTRAN: standard NASTRAN cards (the solver advertises NASTRAN input compatibility), not
  confirmed against the MYSTRAN manual. The `mystran wing.dat` invocation and F06 layout
  are assumptions; the parser is tolerant (looks for the `D I S P L A C E M E N T S` title).
* ASWING: the deck is **partly verified** against the
  [ASWING Extended User Manual](https://web.mit.edu/drela/Public/web/aswing/ASWING_Extended_User_Manual.pdf)
  (only the first ~100 000 characters could be read).
  *Verified:* block structure closed by `End`; `Name`, `Unit` (`L`, `T`, `F` lines), `Constant`
  (`g rhoSL VsoSL`), `Reference` (`Sref Cref Bref`), `Ground` (`Nbeam t KGtype`); `Beam n`, a name
  line, distribution sub-blocks opened by a `t var ...` line (`x y z`, `chord alpha`, `EIcc EInn GJ EA`,
  `mg mgcc mgnn`, `Xax`) with units (`mg` is *weight* per length), closed by `End`; automatic mirroring
  about `t = 0`; `aswing <case>` reads `<case>.asw`; menus OPER and MODE, `!V <speed>`, `X`, MODE `N`, `-`, `W`.
  *Not verified:* whether sub-blocks need a terminator (blank lines are written), axis convention,
  which of `EIcc`/`EInn` is vertical bending (`EIcc` is used), the meaning of `Xax` (set to the elastic-axis
  fraction), the `mgcc`/`mgnn` definition (weight per length times `h^2/12`, `w^2/12`), the full command
  sequence of a flutter or divergence sweep, the operating-point files, and the layout of the eigenvalue
  file. There is therefore **no eigenvalue parser**. The run stays refused until you give
  `commands = ["...", "..."]` (lines typed at ASWING's prompt; `{{placeholders}}` allowed, plus `{{vd_eas}}`
  under `acd aeroelastics --aswing`) and `[[tools.aswing.scan]]` rules that read the flutter speed from
  ASWING's printed output into `flutter_speed_ms` (and optionally `divergence_speed_ms`), interpreted as m/s
  equivalent airspeed. `template = "my.asw"` replaces the generated deck. `acd tools run aswing project.toml
  --deck-only DIR` writes `wing.asw` and `wing.commands.txt` and runs nothing. The deck holds only the wing
  structure (no point masses, fuselage or engines). Check it by eye against the manual before trusting results.
* DUST, MBDyn: syntax not verified, so the generated decks contain the marker
  `__FILL__` and the run is refused until you supply a complete deck:
  * DUST: `template = "dir"` containing `dust_pre.in`, `dust.in` and geometry files.
  * MBDyn: `template = "my.mbd"`.
  Templates may use `{{span}} {{half_span}} {{area}} {{aspect_ratio}} {{taper}} {{sweep_le_deg}}
  {{root_chord}} {{tip_chord}} {{mac}} {{mass_total}} {{mass_wing}} {{mass_fuel}} {{mass_payload}}
  {{weight_n}} {{cg_x}} {{load_factor}} {{speed}} {{altitude}} {{density}} {{youngs_modulus}}
  {{poisson}} {{material_density}} {{name}}`.
  Run lines: `aswing wing.asw` (stdin commands, ASWING), `dust_pre dust_pre.in` then `dust dust.in`,
  `mbdyn -f wing.mbd`.

Source URLs are in the module doc comment of each `crates/acd-tools/src/tools/*.rs`.

## Limitations

The structural idealisation is a clamped half-wing equivalent solid rectangular beam with a
chord-proportional lift distribution; it ignores the fuselage, inertial relief, torsion
and wing-box skin stresses. Treat results as a cross-check of order of magnitude, and use
`stiffness_factor` to calibrate. No tool is run on startup; failures (missing tool, timeout,
non-zero exit with the last log lines, cancellation) are returned as `ToolError`.

## API for the UI

```rust
let (tx, rx) = std::sync::mpsc::channel();
let mgr = JobManager::new();
let h = mgr.submit(ToolId::Calculix, model, settings, tx);   // worker thread per job
// each frame: while let Ok(ev) = rx.try_recv() { match ev.kind { Started{..}, Step(..), Log(..), Finished(Box<Result<ToolResult,_>>) } }
h.cancel();
```
`detect_all(&settings, probe_version)` lists installations; run it off the UI thread because
version probes execute the tools. Jobs run concurrently, one thread each.

## Settings a project file asks for

`template`, `commands` and `extra_args` in a project's `[tools.*]` tables only take effect after you allow them (the **Tools** tab, or `ACD_TRUST_PROJECT_TOOLS=1` on the command line). See [Network use and project files](about/security.md).
