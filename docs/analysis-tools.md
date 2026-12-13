# OpenMDAO analysis tools

Higher-fidelity analyses built on OpenMDAO packages. They run on the sized design point (wing area and
masses from the optimizer) and take their planform from `[tools.inputs]`, the same table the external tools
(SU2, ASWING, CalculiX) use, so one set of numbers drives every tool.

```
python -m acd_mdo --tools                       # which tools are installed
python -m acd_mdo --tool oas project.toml       # run one, print a summary (--json for everything)
```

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
