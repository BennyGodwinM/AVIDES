# OpenMDAO analysis tools

Higher-fidelity analyses built on OpenMDAO packages. They run on the sized design point (wing area and
masses from the optimizer) and take their planform from `[tools.inputs]`, the same table the external tools
(SU2, ASWING, CalculiX) use, so one set of numbers drives every tool.

```
python -m acd_mdo --tools                       # which tools are installed
python -m acd_mdo --tool oas project.toml       # run one, print a summary (--json for everything)
```

The same tools are available from the main program and the desktop app, driven by the engine's own listing, so a tool registered
in `acd_mdo.analysis` appears without further Rust changes:

```
acd analyze --list                              # name, availability (missing packages), description
acd analyze oas project.toml [--json] [--python PATH]
```

In the desktop app, the Tools tab has an "OpenMDAO analysis tools" group at the top: each tool shows whether its package is
installed, **Run** executes it on a background thread, and the result is shown as sections of key numbers (lengths, masses and
speeds follow the unit switch; units are taken from the key suffix `_m`, `_kg`, `_ms`, `_pa`, `_deg`), tables for grids (equal-length
number arrays, or a list of objects) and warnings. If the result has a `suggest` block (for example `aero.k1`,
`masses.wing_mass_per_area`), **Copy suggested values into the project** writes those that exist in the project model and
that still validate, and lists the rest as skipped. The Python field overrides the interpreter (default: `ACD_PYTHON`, the bundled
runtime, then `PATH`).

The Windows bundle ships the packages; elsewhere install `python/requirements-analysis.txt`.

## OpenAeroStruct (`oas`)

Coupled vortex-lattice aerodynamics and a tube-beam wing structure, two load cases: 1 g cruise at the first
cruise segment's Mach and altitude, and a manoeuvre at `max_load_factor` with the yield limit divided by
`safety_factor`. Unless `optimize = false` it optimizes twist and structural thickness for minimum fuel burn
(jets) or structural mass, with lift equal to weight at both points.

It reports the cruise polar split into induced, viscous and wave drag, the span efficiency and the induced
factor k1 (to compare with `aero.k1`), the aeroelastic deflection, and a wing mass per unit area to compare
with `masses.wing_mass_per_area`. The values under `suggest` can be pasted into the project.

```toml
[tools.inputs]
aspect_ratio = 8.0
taper = 0.35
sweep_le_deg = 30.0
thickness_ratio = 0.12

[tools.oas]
material = "aluminum"     # aluminum | steel | titanium | cfrp, or E, G, yield_stress, density
num_y = 15                # spanwise panels per half wing (odd)
max_load_factor = 2.5
safety_factor = 1.5
objective = "fuel_burn"   # or structural_mass
```

Limits to know: the tube beam is a lower bound on wing mass (no ribs, spars or buckling), so the OAS mass is
usually well below a statistical estimate. Span efficiency above 1 on a coarse mesh is a vortex-lattice
discretisation effect; raise `num_y` to see it approach 1. The viscous drag is OAS's own flat-plate
estimate, and the rest of the aircraft's drag defaults to 70 % of the sizing CD0 (`cd0_other`).

## pyCycle (`pycycle`)

NASA's pyCycle thermodynamic engine cycle, as a single-spool turbojet matched to the project's sea-level
static thrust. It is run off-design over an altitude and Mach grid at maximum power (turbine inlet
temperature held at its design value, reduced where the corrected shaft speed would exceed `nmech_limit`
times design) and compared with the project's own thrust lapse model and mission sfc. The table is
uninstalled thrust: inlet and nozzle installation losses are not included.

```toml
[tools.pycycle]
opr = 13.5          # overall pressure ratio
t4_k = 1317         # turbine inlet total temperature, K
comp_eff = 0.83
turb_eff = 0.86
altitudes_m = [0, 3000, 6000, 9000]
machs = [0.0, 0.3, 0.6, 0.85]
```

`suggest` carries the TSFC at the grid point nearest the mission cruise. Points that fail to converge are
reported as "outside the maps" (typically very high altitude at low Mach, where the bundled compressor and
turbine maps run out); the other points are unaffected. Turbofan and turboshaft decks are not included yet,
and the component maps are pyCycle's generic ones, so the numbers are cycle-level estimates for a
representative engine, not a specific one. Install: `pip install --no-deps` the om-pycycle archive named in
`python/requirements-analysis.txt` (the PyPI package called `pycycle` is an unrelated tool).
