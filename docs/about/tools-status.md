# Tools status

Which external programs ship with AVIDES, which you install yourself, and how far each has been checked.
Nothing runs unless you ask. A program on `PATH` or set under `[tools.<name>]` is preferred over a bundled one.
Each tool has a timeout (`timeout_s`, default 600 s) and can be cancelled; a failure returns the tool's log.

| Tool | Windows installer | You install it | Licence note | Maturity |
|---|---|---|---|---|
| SU2, Gmsh | Bundled (optional feature) | Or point to your own | Each program's licence file sits beside its executable | Partly verified (real SU2 8.1.0 runs complete; lift slope plausible, but the zero-lift drag comes out negative, so the CFD polar is withheld) |
| OpenFOAM (ESI), Gmsh | No | Yes (ESI `openfoam2512` package or your own build; Gmsh as for SU2) | GPL-3 (ESI OpenFOAM-v2512, package `copyright`); separate program, not redistributed | Partly verified (real runs on class_light; optional snappyHexMesh prism layers cut the wing y+ from 3268 to 313 on average; screening only) |
| AVL, XFOIL | Bundled | Or point to your own | GPL v2 or later; sources are linked in `THIRD-PARTY-AVL-XFOIL.txt` | Verified against real runs |
| OpenVSP | No | Yes | Own licence (NASA Open Source); not redistributed | Partly verified (script not run against the program) |
| NASA Aviary | No | Yes (`pip install aviary`; turboprops also need pyOptSparse with IPOPT, see the [Aviary section](../external-tools/index.md)) | Apache-2.0 (aviary 1.0.1); not redistributed | Partly verified: jet converged once against Aviary 1.0.1; propeller projects run end to end on Aviary's shipped turboprop freighter, but the shipped mission converges only near its own design point and the shipped example project did not converge |
| pyNastran | No | Yes (`pip install pyNastran`) | BSD-3-Clause (pyNastran 1.4.1); not redistributed | Partly verified (ran once against pyNastran 1.4.1 on the MYSTRAN deck; reads and re-writes only) |
| MYSTRAN, CalculiX | No | Yes | Own licences; not redistributed | Partly verified |
| ASWING | No | Yes | Distributed by its author; not redistributed | Partly verified |
| DUST, MBDyn | No | Yes | Own licences; not redistributed | Template deck only |
| Code_Aster | No | Yes (heavy install) | GPL-3.0-or-later; runs only as a separate program, not redistributed | Template command file only (never run) |
| CCBlade (in `wisdem`) | No | Yes (`pip install wisdem`, large) | Apache-2.0 (wisdem 4.3.0); not redistributed | Partly verified (ran against wisdem 4.3.0 on one propeller; static point differs by 26 percent in thrust) |
| TiGL, TiXI | No | Yes (conda, `-c dlr-sc`, several hundred MB) | Apache-2.0 both (tigl3 3.5.0, tixi3 3.3.2); not redistributed | Partly verified (ran against TiGL 3.5.0 on one airframe; areas within 0.01 percent) |
| CadQuery (OpenCASCADE bindings) | No | Yes (`pip install cadquery`, about 1.7 GB in a venv with its dependencies) | CadQuery Apache-2.0 (2.8.0); OpenCASCADE LGPL-2.1 with the Open CASCADE exception (7.9.3 in cadquery-ocp); not redistributed | Partly verified (ran against CadQuery 2.8.0 on three airframes; areas within 0.03 percent, volumes within 0.1 percent for lofted parts) |
| FLOWUnsteady (Julia package) | No | Yes (Julia plus a GitHub-URL install of the package and its dependencies; not in the General registry) | MIT (version 3.4.0, repository `LICENSE`); separate program, not redistributed | Template script; its generated tiltrotor case runs to completion in the weekly CI smoke (Linux, FLOWUnsteady 3.4.0, APC 10x7 blade); no result is read back or validated yet |
| RCAIDE (formerly SUAVE) | No | Yes (`pip install RCAIDE_LEADS`, a few hundred MB with numpy, scipy, vtk, pyvista and others) | **AGPL-3.0** (RCAIDE_LEADS 1.5.0 wheel and repository `LICENSE`; SUAVE was MIT); runs only as a separate Python program, never imported, bundled or redistributed by AVIDES | Partly verified (ran against RCAIDE 1.5.0 on one jet; about six minutes per run) |
| QBlade | No | Yes | GPL (Community Edition, GPLv2 per its SourceForge page); separate program, not redistributed | Detection only (never run) |
| Python, OpenMDAO | Bundled (optional feature) | Or any Python 3 with `python/requirements.txt` | Permissive licences | Verified in CI |

AVIDES itself is MIT licensed. The bundled GPL programs run as separate processes; they are not linked into AVIDES.
See the [external tools](../external-tools/index.md) pages for setup and the [status page](../development/status.md)
for feature badges.
