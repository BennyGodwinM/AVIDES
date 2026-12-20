//! OpenFOAM RANS path (`simpleFoam`, k-omega SST): a second CFD tool next to SU2 Euler.
//!
//! OpenFOAM is free software under the GNU General Public Licence v3 (ESI/OpenCFD
//! "OpenFOAM-v20xx" and the OpenFOAM Foundation versions alike). AVIDES only runs it as a separate
//! program and writes plain-text case files that follow its documented dictionary format; no
//! OpenFOAM code is copied, linked or bundled. The version tested here is the Ubuntu 24.04
//! package `openfoam 1912.200626-2build3` (OpenFOAM-v1912, ESI, GPL-3+ per its
//! `/usr/share/doc/openfoam/copyright`).
//!
//! Pipeline: the same half wing as the SU2 tool (tapered, swept, NACA 00xx, symmetry plane at
//! y = 0; Gmsh script from [`su2::geo_script`]), meshed to a Gmsh 2.2 `.msh`; per angle of attack
//! one case directory `case_aXX` (`gmshToFoam`, `createPatch` to turn the `symmetry` patch into
//! a `symmetryPlane`, then `simpleFoam`); the `forceCoeffs` function object writes CL, CD and CMy
//! each iteration, the last row is the result; the polar CD = CD0 + k CL^2 is fitted with
//! [`su2::fit_polar`].
//!
//! Verification level: Partial. The case dictionaries were run for real with OpenFOAM-v1912 on a
//! coarse mesh of the class_light wing (see docs), but the Gmsh tetrahedral mesh has **no
//! boundary layer**: wall functions are used on a mesh whose first cell height is not chosen for
//! the target y+, so the numbers are a screening estimate, not a validated drag prediction.
//! Incompressible solver: valid for low Mach numbers only.

use crate::error::ToolError;
use crate::model::isa_density;
use crate::model::LoftRing;
use crate::result::ToolResult;
use crate::settings::CfdOptions;
use crate::tool::{find_executable, Deck, DetectSource, Program, Step, Tool, Verification};
use crate::tools::su2::{
    alpha_tag, fit_polar, geo_script, isa_temperature, mach, naca_half_thickness, ring_wire,
    PolarPoint, GAMMA, R_AIR,
};
use crate::{AircraftModel, ToolConfig, ToolId};
use std::fmt::Write;
use std::path::{Path, PathBuf};

pub struct Openfoam;
pub const GEO: &str = "wing.geo";
pub const MESH: &str = "wing.msh";

/// Turbulence intensity and eddy-viscosity ratio of the freestream (low-turbulence external
/// flow; values in the range recommended for k-omega SST freestream conditions).
pub const TURB_INTENSITY: f64 = 0.001;
pub const NUT_RATIO: f64 = 10.0;
/// Relative CD spread over the last 20 % of the iterations below which the forces count as steady.
pub const FORCE_STEADY: f64 = 0.03;
/// Mach number above which the incompressible solver is no longer appropriate.
pub const MACH_LIMIT: f64 = 0.3;

impl Tool for Openfoam {
    fn id(&self) -> ToolId {
        ToolId::Openfoam
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["simpleFoam"]
    }
    fn verification(&self) -> Verification {
        Verification::Partial
    }
    fn locate(&self, cfg: &ToolConfig, search_dirs: &[PathBuf]) -> (DetectSource, Option<PathBuf>) {
        // An ESI package install keeps its programs off PATH, so search it first (a configured
        // path always wins).
        if cfg.path.as_deref().is_none_or(|p| p.as_os_str().is_empty()) {
            let found = find_executable(self.executable_names(), None, &install_bin_dirs());
            if found.1.is_some() {
                return (DetectSource::Path, found.1);
            }
        }
        find_executable(self.executable_names(), cfg.path.as_deref(), search_dirs)
    }
    fn environment(&self, exe: &Path) -> Vec<(String, String)> {
        project_env(exe)
    }
    fn build_deck(&self, m: &AircraftModel, cfg: &ToolConfig) -> Result<Deck, ToolError> {
        self.build_deck_with(m, cfg, &CfdOptions::default())
    }
    fn parse_results(
        &self,
        dir: &Path,
        log: &[String],
        m: &AircraftModel,
    ) -> Result<ToolResult, ToolError> {
        parse_polar(dir, log, m, &CfdOptions::default())
    }
    fn build_deck_with(
        &self,
        m: &AircraftModel,
        _cfg: &ToolConfig,
        cfd: &CfdOptions,
    ) -> Result<Deck, ToolError> {
        if cfd.alphas_deg.is_empty() {
            return Err(ToolError::Settings(
                "[tools.cfd] alphas_deg must hold at least one angle".into(),
            ));
        }
        if cfd.chord_elements < 6 || cfd.chord_elements > 400 {
            return Err(ToolError::Settings(
                "[tools.cfd] chord_elements must be within 6..=400".into(),
            ));
        }
        if cfd.iterations < 1 {
            return Err(ToolError::Settings(
                "[tools.cfd] iterations must be at least 1".into(),
            ));
        }
        if cfd.boundary_layer {
            if !(0.5..=300.0).contains(&cfd.target_y_plus) {
                return Err(ToolError::Settings(
                    "[tools.cfd] target_y_plus must be within 0.5..=300".into(),
                ));
            }
            return Ok(layered_deck(m, cfd));
        }
        let mut files = vec![(GEO.to_string(), geo_script(m, cfd))];
        let mut steps = vec![Step {
            label: "gmsh (mesh)".into(),
            program: Program::Named("gmsh".into()),
            args: vec![
                "-3".into(),
                GEO.into(),
                "-o".into(),
                MESH.into(),
                "-format".into(),
                // gmshToFoam reads the version 2.2 ASCII format only.
                "msh2".into(),
                "-v".into(),
                "2".into(),
            ],
            stdin: None,
        }];
        for &a in &cfd.alphas_deg {
            let tag = alpha_tag(a);
            let case = case_dir(&tag);
            for (name, text) in case_files(m, cfd, a) {
                files.push((format!("{case}/{name}"), text));
            }
            steps.push(Step {
                label: format!("gmshToFoam ({tag})"),
                program: Program::Sibling("gmshToFoam".into()),
                args: vec!["-case".into(), case.clone(), MESH.into()],
                stdin: None,
            });
            steps.push(Step {
                label: format!("createPatch ({tag})"),
                program: Program::Sibling("createPatch".into()),
                args: vec!["-case".into(), case.clone(), "-overwrite".into()],
                stdin: None,
            });
            steps.push(Step {
                label: format!("simpleFoam (alpha {a} deg)"),
                program: Program::Main,
                args: vec!["-case".into(), case],
                stdin: None,
            });
        }
        Ok(Deck { files, steps })
    }
    fn parse_results_with(
        &self,
        dir: &Path,
        log: &[String],
        m: &AircraftModel,
        cfd: &CfdOptions,
    ) -> Result<ToolResult, ToolError> {
        parse_polar(dir, log, m, cfd)
    }
}

fn case_dir(tag: &str) -> String {
    format!("case_{tag}")
}

/// Folders that hold `simpleFoam` in an ESI package install (`/usr/lib/openfoam/openfoam2512/
/// platforms/<options>/bin`) or a source/OpenFOAM-installer layout, newest version first.
pub fn install_bin_dirs() -> Vec<PathBuf> {
    let mut out: Vec<(String, PathBuf)> = vec![];
    for base in ["/usr/lib/openfoam", "/opt"] {
        for v in std::fs::read_dir(base).into_iter().flatten().flatten() {
            let name = v.file_name().to_string_lossy().to_string();
            if !name.to_lowercase().starts_with("openfoam") {
                continue;
            }
            for pl in std::fs::read_dir(v.path().join("platforms"))
                .into_iter()
                .flatten()
                .flatten()
            {
                out.push((name.clone(), pl.path().join("bin")));
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|x| x.1).collect()
}

/// The environment `simpleFoam` needs when it is started without `source etc/bashrc`:
/// `WM_PROJECT_DIR` and the library folders on `LD_LIBRARY_PATH` (an installed ESI layout is
/// `<root>/platforms/<options>/bin`; a Debian/Ubuntu `openfoam` package keeps its binaries in
/// `/usr/bin` and its `etc` files in `/usr/share/openfoam`). Variables already set are kept.
pub fn project_env(exe: &Path) -> Vec<(String, String)> {
    let mut env = vec![];
    let bin = exe.parent();
    let platform = bin.and_then(|b| b.parent());
    let root = platform.and_then(|p| p.parent()).and_then(|p| p.parent());
    let esi = platform.is_some_and(|p| p.join("lib/libOpenFOAM.so").is_file())
        && root.is_some_and(|r| r.join("etc/controlDict").is_file());
    if std::env::var_os("WM_PROJECT_DIR").is_none() {
        let dir = if esi {
            root.map(Path::to_path_buf)
        } else {
            [
                bin.map(|b| b.join("../share/openfoam")),
                Some("/usr/share/openfoam".into()),
            ]
            .into_iter()
            .flatten()
            .find(|p| p.join("etc/controlDict").is_file())
        };
        if let Some(d) = dir {
            env.push(("WM_PROJECT_DIR".to_string(), d.display().to_string()));
        }
    }
    if let (true, Some(p)) = (esi, platform) {
        let mut dirs: Vec<String> = ["lib", "lib/sys-openmpi", "lib/dummy"]
            .iter()
            .map(|d| p.join(d))
            .filter(|d| d.is_dir())
            .map(|d| d.display().to_string())
            .collect();
        if let Some(old) = std::env::var_os("LD_LIBRARY_PATH") {
            dirs.push(old.to_string_lossy().to_string());
        }
        env.push(("LD_LIBRARY_PATH".to_string(), dirs.join(":")));
    }
    env
}

fn header(class: &str, object: &str, location: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    location    \"{location}\";\n    object      {object};\n}}\n\n"
    )
}

/// First prism cell height (m) giving `target_y_plus` on a flat plate at the mean chord: skin
/// friction Cf = 0.026 Re^(-1/7) (Schlichting turbulent flat plate), u_tau = U sqrt(Cf/2),
/// y = y+ nu / u_tau.
pub fn first_cell_height(m: &AircraftModel, cfd: &CfdOptions) -> f64 {
    let fs = freestream(m, cfd, 0.0);
    let re = (fs.speed * m.mac / fs.nu).max(1.0e4);
    let cf = 0.026 * re.powf(-1.0 / 7.0);
    let u_tau = fs.speed * (0.5 * cf).sqrt();
    cfd.target_y_plus * fs.nu / u_tau
}

/// Prism layers (growth `ratio`) from a first cell of `h1` until they span a quarter of the
/// turbulent boundary layer thickness 0.37 c Re^(-1/5) at the mean chord (wall functions only
/// need the first cell in the log layer). Real runs: layers spanning the whole outer surface cell
/// (about 20 layers) were cut back by snappyHexMesh to 4 on average and the first cell grew ten
/// times too thick; about 10 layers survived. Between 3 and 20.
pub fn layer_count(m: &AircraftModel, cfd: &CfdOptions, h1: f64, ratio: f64) -> u32 {
    let fs = freestream(m, cfd, 0.0);
    let re = (fs.speed * m.mac / fs.nu).max(1.0e4);
    let total = 0.25 * 0.37 * m.mac * re.powf(-0.2);
    let n = (1.0 + total * (ratio - 1.0) / h1).ln() / ratio.ln();
    (n.ceil() as u32).clamp(3, 20)
}

/// Gmsh script for the full-span wing surface (mirrored about y = 0), as an STL for
/// snappyHexMesh. The layered path meshes the whole wing: a wing cut by a symmetry plane made the
/// snapping and layer steps fail (non-planar symmetry patch, negative volumes).
pub fn wing_stl_geo(m: &AircraftModel, cfd: &CfdOptions) -> String {
    const NP: usize = 28;
    let half = m.span / 2.0;
    let tan_le = m.sweep_le_deg.to_radians().tan();
    let mut s = String::new();
    let _ = writeln!(
        s,
        "// {} - wing surface for snappyHexMesh (acd-tools)",
        m.name
    );
    let _ = writeln!(s, "SetFactory(\"OpenCASCADE\");");
    let mut tag = 1usize;
    let mut wires = 0usize;
    if let Some(l) = &m.wing_loft {
        // The builder's sections, mirrored to the left half: tip (left), ..., root, ..., tip.
        let mirror = |r: &LoftRing| LoftRing {
            upper: r.upper.iter().map(|p| [p[0], -p[1], p[2]]).collect(),
            lower: r.lower.iter().map(|p| [p[0], -p[1], p[2]]).collect(),
        };
        let mut rings: Vec<LoftRing> = l.half.iter().skip(1).rev().map(mirror).collect();
        rings.extend(l.half.iter().cloned());
        for ring in &rings {
            wires += 1;
            ring_wire(&mut s, &mut tag, ring, wires);
        }
    } else {
        let sections = [
            (-half, half, m.tip_chord),
            (0.0, 0.0, m.root_chord),
            (half, half, m.tip_chord),
        ];
        for (y, yle, chord) in sections {
            let xle = yle * tan_le;
            let xs: Vec<f64> = (0..=NP)
                .map(|i| 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / NP as f64).cos()))
                .collect();
            let upper: Vec<[f64; 3]> = xs
                .iter()
                .rev()
                .map(|&x| {
                    [
                        xle + chord * x,
                        y,
                        chord * naca_half_thickness(m.thickness_ratio, x),
                    ]
                })
                .collect();
            let mut lower: Vec<[f64; 3]> = xs
                .iter()
                .map(|&x| {
                    [
                        xle + chord * x,
                        y,
                        -chord * naca_half_thickness(m.thickness_ratio, x),
                    ]
                })
                .collect();
            lower[0] = *upper.last().unwrap();
            wires += 1;
            ring_wire(&mut s, &mut tag, &LoftRing { upper, lower }, wires);
        }
    }
    let list: Vec<String> = (1..=wires).map(|i| i.to_string()).collect();
    let _ = writeln!(s, "Ruled ThruSections(1) = {{{}}};", list.join(", "));

    let _ = writeln!(
        s,
        "Physical Surface(\"wing\") = {{Boundary{{ Volume{{1}}; }}}};"
    );
    let h = m.mac / cfd.chord_elements as f64;
    let _ = writeln!(s, "Mesh.MeshSizeMax = {h:.6};");
    // The leading edge needs facets well below its radius (about 1.1 t^2 of the chord): at
    // h/6 the NACA 0012 nose was a polygon with edges twice the nose radius, and no snappy
    // refinement can recover the lost shape.
    let r_le =
        1.1019 * m.thickness_ratio * m.thickness_ratio * m.root_chord.min(m.mac.max(m.tip_chord));
    let _ = writeln!(s, "Mesh.MeshSizeMin = {:.6};", (h / 6.0).min(r_le / 5.0));
    let _ = writeln!(s, "Mesh.MeshSizeFromCurvature = 40;");
    let _ = writeln!(s, "Mesh.StlOneSolidPerSurface = 2;");
    s
}

/// The deck with a snappyHexMesh mesh (prism layers) built in each case directory:
/// Gmsh surface STL, `blockMesh` background box, `snappyHexMesh -overwrite`, `simpleFoam`.
fn layered_deck(m: &AircraftModel, cfd: &CfdOptions) -> Deck {
    let mut files = vec![("wing_stl.geo".to_string(), wing_stl_geo(m, cfd))];
    let mut steps = vec![];
    for &a in &cfd.alphas_deg {
        let tag = alpha_tag(a);
        let case = case_dir(&tag);
        for (name, text) in case_files(m, cfd, a) {
            files.push((format!("{case}/{name}"), text));
        }
        files.push((
            format!("{case}/constant/triSurface/README"),
            "wing.stl is written here by the gmsh step\n".into(),
        ));
        steps.push(Step {
            label: format!("gmsh (wing surface {tag})"),
            program: Program::Named("gmsh".into()),
            args: vec![
                "-2".into(),
                "wing_stl.geo".into(),
                "-o".into(),
                format!("{case}/constant/triSurface/wing.stl"),
                "-format".into(),
                "stl".into(),
                "-v".into(),
                "2".into(),
            ],
            stdin: None,
        });
        for (label, prog, args) in [
            (
                "blockMesh",
                "blockMesh",
                vec!["-case".to_string(), case.clone()],
            ),
            (
                "surfaceFeatureExtract",
                "surfaceFeatureExtract",
                vec!["-case".to_string(), case.clone()],
            ),
            (
                "snappyHexMesh",
                "snappyHexMesh",
                vec!["-case".to_string(), case.clone(), "-overwrite".to_string()],
            ),
        ] {
            steps.push(Step {
                label: format!("{label} ({tag})"),
                program: Program::Sibling(prog.into()),
                args,
                stdin: None,
            });
        }
        let ranks = cfd.mpi_ranks.clamp(1, 256);
        if ranks > 1 {
            let mut d = header("dictionary", "decomposeParDict", "system");
            let _ = write!(d, "numberOfSubdomains {ranks};\nmethod          scotch;\n");
            files.push((format!("{case}/system/decomposeParDict"), d));
            steps.push(Step {
                label: format!("decomposePar ({tag})"),
                program: Program::Sibling("decomposePar".into()),
                args: vec!["-case".into(), case.clone(), "-force".into()],
                stdin: None,
            });
            steps.push(Step {
                label: format!("simpleFoam on {ranks} cores (alpha {a} deg)"),
                program: Program::Named("mpirun".into()),
                args: vec![
                    "--allow-run-as-root".into(),
                    "--oversubscribe".into(),
                    "-x".into(),
                    "WM_PROJECT_DIR".into(),
                    "-np".into(),
                    ranks.to_string(),
                    "env".into(),
                    "LD_LIBRARY_PATH={env}".into(),
                    "{main}".into(),
                    "-case".into(),
                    case.clone(),
                    "-parallel".into(),
                ],
                stdin: None,
            });
            steps.push(Step {
                label: format!("reconstructPar ({tag})"),
                program: Program::Sibling("reconstructPar".into()),
                args: vec![
                    "-case".into(),
                    case,
                    "-latestTime".into(),
                    "-fields".into(),
                    "(yPlus)".into(),
                ],
                stdin: None,
            });
            continue;
        }
        steps.push(Step {
            label: format!("simpleFoam (alpha {a} deg)"),
            program: Program::Main,
            args: vec!["-case".into(), case],
            stdin: None,
        });
    }
    Deck { files, steps }
}

/// Leading- and trailing-edge refinement: rows of boxes following the swept edges, each refined
/// `le_levels` / `te_levels` levels beyond the curved-surface level. The leading-edge boxes cover
/// 3 % of the root chord ahead of and 8 % behind the edge; the trailing-edge boxes cover 10 %
/// ahead of and 30 % behind it (the near wake). Empty when both are 0.
fn le_boxes(m: &AircraftModel, cfd: &CfdOptions, level_max: i32) -> (String, String) {
    let half = m.span / 2.0;
    let tan_le = m.sweep_le_deg.to_radians().tan();
    let n = 12;
    let (mut geom, mut regions) = (String::new(), String::new());
    for (tag, extra) in [("le", cfd.le_levels), ("te", cfd.te_levels)] {
        if extra == 0 {
            continue;
        }
        let level = (level_max + extra as i32).min(9);
        for k in 0..n {
            let y0 = -half + m.span * k as f64 / n as f64;
            let y1 = y0 + m.span / n as f64;
            let edge = |y: f64| {
                let le = y.abs() * tan_le;
                if tag == "le" {
                    le
                } else {
                    le + m.root_chord + (m.tip_chord - m.root_chord) * y.abs() / half
                }
            };
            let (xa, xb) = (edge(y0), edge(y1));
            let (ahead, behind) = if tag == "le" {
                (0.03, 0.08)
            } else {
                (0.10, 0.30)
            };
            let (xlo, xhi) = (
                xa.min(xb) - ahead * m.root_chord,
                xa.max(xb) + behind * m.root_chord,
            );
            let z = if tag == "le" { 0.08 } else { 0.06 } * m.root_chord;
            let _ = write!(
                geom,
                "    {tag}{k}\n    {{\n        type searchableBox;\n        min ({xlo:.5} {y0:.5} {:.5});\n        max ({xhi:.5} {y1:.5} {z:.5});\n    }}\n",
                -z
            );
            let _ = write!(
                regions,
                "        {tag}{k}\n        {{\n            mode inside;\n            levels ((1e15 {level}));\n        }}\n"
            );
        }
    }
    (geom, regions)
}

/// `system/blockMeshDict` and `system/snappyHexMeshDict` of the layered mesh: a background box
/// (symmetry plane at y = 0, farfield elsewhere) refined towards the wing STL, with prism layers
/// on the `wing` patch sized for the target y+.
fn snappy_files(m: &AircraftModel, cfd: &CfdOptions) -> Vec<(String, String)> {
    let half = m.span / 2.0;
    let tan_le = m.sweep_le_deg.to_radians().tan();
    let far = cfd.farfield_chords * m.mac;
    let (x0, x1) = (-far, m.root_chord + half * tan_le.abs() + far);
    let y1 = half + far;
    let h_wing = m.mac / cfd.chord_elements as f64;
    // Background cells about one mean chord; surface refinement levels reach h_wing.
    let d0 = m.mac;
    let level = ((d0 / h_wing).log2().round() as i32).clamp(1, 7);
    let (nx, ny, nz) = (
        ((x1 - x0) / d0).ceil() as u32,
        ((2.0 * y1) / d0).ceil() as u32,
        ((2.0 * far) / d0).ceil() as u32,
    );
    let level_max = (level + cfd.curvature_levels as i32).min(8);
    let h1 = first_cell_height(m, cfd);
    let ratio = 1.3;
    let layers = layer_count(m, cfd, h1, ratio);
    let (le_geom, le_regions) = le_boxes(m, cfd, level_max);
    let mut b = header("dictionary", "blockMeshDict", "system");
    let _ = write!(
        b,
        "scale 1;\n\nvertices\n(\n    ({x0:.5} {:.5} {:.5})\n    ({x1:.5} {:.5} {:.5})\n    ({x1:.5} {y1:.5} {:.5})\n    ({x0:.5} {y1:.5} {:.5})\n    ({x0:.5} {:.5} {far:.5})\n    ({x1:.5} {:.5} {far:.5})\n    ({x1:.5} {y1:.5} {far:.5})\n    ({x0:.5} {y1:.5} {far:.5})\n);\n\nblocks\n(\n    hex (0 1 2 3 4 5 6 7) ({nx} {ny} {nz}) simpleGrading (1 1 1)\n);\n\nedges ();\n\nboundary\n(\n    farfield\n    {{\n        type patch;\n        faces ((0 4 7 3) (1 2 6 5) (3 7 6 2) (0 1 5 4) (0 3 2 1) (4 5 6 7));\n    }}\n);\n",
        -y1, -far, -y1, -far, -far, -far, -y1, -y1
    );
    let mut s = header("dictionary", "snappyHexMeshDict", "system");
    let loc = (x0 + 0.137 * (x1 - x0), 0.531 * y1, 0.419 * far);
    let _ = write!(
        s,
        "castellatedMesh true;\nsnap            true;\naddLayers       true;\n\ngeometry\n{{\n    wing.stl\n    {{\n        type triSurfaceMesh;\n        name wing;\n        regions {{ wing {{ name wingWall; }} }}\n    }}\n{le_geom}}}\n\ncastellatedMeshControls\n{{\n    maxLocalCells 2000000;\n    maxGlobalCells 4000000;\n    minRefinementCells 10;\n    maxLoadUnbalance 0.2;\n    nCellsBetweenLevels 3;\n    features ( {{ file \"wing.extendedFeatureEdgeMesh\"; level {level_max}; }} );\n    refinementSurfaces\n    {{\n        wing\n        {{\n            level ({level} {level_max});\n            patchInfo {{ type wall; inGroups (wingGroup); }}\n        }}\n    }}\n    resolveFeatureAngle 30;\n    refinementRegions\n    {{\n        wing\n        {{\n            mode distance;\n            levels (({:.5} {}) ({:.5} {}));\n        }}\n{le_regions}    }}\n    locationInMesh ({:.5} {:.5} {:.5});\n    allowFreeStandingZoneFaces true;\n}}\n\nsnapControls\n{{\n    nSmoothPatch 3;\n    tolerance 2.0;\n    nSolveIter 100;\n    nRelaxIter 5;\n    nFeatureSnapIter 15;\n    implicitFeatureSnap false;\n    explicitFeatureSnap true;\n}}\n\naddLayersControls\n{{\n    relativeSizes false;\n    layers\n    {{\n        wingWall {{ nSurfaceLayers {layers}; }}\n    }}\n    expansionRatio {ratio};\n    firstLayerThickness {h1:.6e};\n    minThickness {:.6e};\n    nGrow 0;\n    featureAngle 60;\n    slipFeatureAngle 30;\n    nRelaxIter 5;\n    nSmoothSurfaceNormals 20;\n    nSmoothNormals 3;\n    nSmoothThickness 10;\n    maxFaceThicknessRatio 2;\n    maxThicknessToMedialRatio 0.3;\n    minMedialAxisAngle 90;\n    nBufferCellsNoExtrude 0;\n    nLayerIter 50;\n    nRelaxedIter 20;\n}}\n\nmeshQualityControls\n{{\n    maxNonOrtho 85;\n    maxBoundarySkewness 50;\n    maxInternalSkewness 10;\n    maxConcave 80;\n    minVol 1e-13;\n    minTetQuality -1e30;\n    minArea -1;\n    minTwist -1;\n    minDeterminant 1e-6;\n    minFaceWeight 0.0001;\n    minVolRatio 0;\n    minTriangleTwist -1;\n    nSmoothScale 4;\n    errorReduction 0.75;\n    relaxed\n    {{\n        maxNonOrtho 90;\n    }}\n}}\n\nmergeTolerance 1e-6;\n",
        0.25 * m.mac,
        level - 1,
        1.0 * m.mac,
        (level - 2).max(0),
        loc.0,
        loc.1,
        loc.2,
        0.1 * h1
    );
    vec![
        ("system/blockMeshDict".into(), b),
        (
            "system/surfaceFeatureExtractDict".into(),
            format!(
                "{}wing.stl\n{{\n    extractionMethod    extractFromSurface;\n    includedAngle       150;\n    subsetFeatures\n    {{\n        nonManifoldEdges no;\n        openEdges        no;\n    }}\n    writeObj no;\n}}\n",
                header("dictionary", "surfaceFeatureExtractDict", "system")
            ),
        ),
        ("system/snappyHexMeshDict".into(), s),
    ]
}

/// Freestream state used by every file of a case.
struct Freestream {
    ux: f64,
    uz: f64,
    speed: f64,
    rho: f64,
    nu: f64,
    k: f64,
    omega: f64,
}

fn freestream(m: &AircraftModel, cfd: &CfdOptions, alpha_deg: f64) -> Freestream {
    let t = isa_temperature(m.altitude_m);
    let rho = isa_density(m.altitude_m);
    let speed = mach(m, cfd) * (GAMMA * R_AIR * t).sqrt();
    // Sutherland viscosity
    let mu = 1.458e-6 * t.powf(1.5) / (t + 110.4);
    let nu = mu / rho;
    let a = alpha_deg.to_radians();
    let k = 1.5 * (TURB_INTENSITY * speed).powi(2);
    Freestream {
        ux: speed * a.cos(),
        uz: speed * a.sin(),
        speed,
        rho,
        nu,
        k,
        omega: k / (nu * NUT_RATIO),
    }
}

/// The dictionaries of one case (relative to the case directory).
pub fn case_files(m: &AircraftModel, cfd: &CfdOptions, alpha_deg: f64) -> Vec<(String, String)> {
    let f = freestream(m, cfd, alpha_deg);
    let a = alpha_deg.to_radians();
    let mut files = vec![];

    // system/controlDict with the forceCoeffs and yPlus function objects.
    let mut s = header("dictionary", "controlDict", "system");
    let _ = write!(
        s,
        "application     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {};\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   {};\npurgeWrite      1;\nwriteFormat     ascii;\nwritePrecision  8;\nwriteCompression off;\ntimeFormat      general;\ntimePrecision   6;\nrunTimeModifiable false;\n\n",
        cfd.iterations, cfd.iterations
    );
    let _ = write!(
        s,
        "functions\n{{\n    forceCoeffs1\n    {{\n        type            forceCoeffs;\n        libs            (\"libforces.so\");\n        writeControl    timeStep;\n        writeInterval   1;\n        patches         (wingWall);\n        rho             rhoInf;\n        rhoInf          {:.6};\n        liftDir         ({:.8} 0 {:.8});\n        dragDir         ({:.8} 0 {:.8});\n        CofR            ({:.6} 0 0);\n        pitchAxis       (0 1 0);\n        magUInf         {:.6};\n        lRef            {:.6};\n        Aref            {:.6};\n    }}\n\n    yPlus1\n    {{\n        type            yPlus;\n        libs            (\"libfieldFunctionObjects.so\");\n        writeControl    writeTime;\n    }}\n\n    forces1\n    {{\n        type            forces;\n        libs            (\"libforces.so\");\n        writeControl    timeStep;\n        writeInterval   1;\n        patches         (wingWall);\n        rho             rhoInf;\n        rhoInf          {:.6};\n        CofR            ({:.6} 0 0);\n    }}\n}}\n",
        f.rho,
        -a.sin(),
        a.cos(),
        a.cos(),
        a.sin(),
        m.cg_x,
        f.speed,
        m.mac,
        // Half model on a symmetry plane: the reference area is half the wing area (as for SU2);
        // the layered path meshes the full wing.
        if cfd.boundary_layer {
            m.area
        } else {
            m.area / 2.0
        },
        f.rho,
        m.cg_x
    );
    files.push(("system/controlDict".to_string(), s));

    // system/fvSchemes
    let mut s = header("dictionary", "fvSchemes", "system");
    s.push_str(
        "ddtSchemes\n{\n    default         steadyState;\n}\n\ngradSchemes\n{\n    default         cellLimited Gauss linear 1;\n    grad(U)         cellLimited Gauss linear 1;\n}\n\ndivSchemes\n{\n    default         none;\n    div(phi,U)      bounded Gauss linearUpwind grad(U);\n    div(phi,k)      bounded Gauss upwind;\n    div(phi,omega)  bounded Gauss upwind;\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}\n\nlaplacianSchemes\n{\n    default         Gauss linear limited corrected 0.33;\n}\n\ninterpolationSchemes\n{\n    default         linear;\n}\n\nsnGradSchemes\n{\n    default         limited corrected 0.33;\n}\n\nwallDist\n{\n    method          meshWave;\n}\n",
    );
    files.push(("system/fvSchemes".to_string(), s));

    // system/fvSolution (SIMPLEC)
    let mut s = header("dictionary", "fvSolution", "system");
    // Prism layers 300 times thinner than the cell above them diverged at 0.9 (real runs).
    let (relax, nonorth) = if cfd.boundary_layer {
        (0.7, 2)
    } else {
        (0.9, 1)
    };
    let _ = write!(
        s,
        "solvers\n{{\n    p\n    {{\n        solver          GAMG;\n        smoother        GaussSeidel;\n        tolerance       1e-8;\n        relTol          0.1;\n    }}\n    \"(U|k|omega)\"\n    {{\n        solver          smoothSolver;\n        smoother        symGaussSeidel;\n        tolerance       1e-9;\n        relTol          0.1;\n    }}\n}}\n\nSIMPLE\n{{\n    nNonOrthogonalCorrectors {nonorth};\n    consistent      yes;\n    residualControl\n    {{\n        p               1e-5;\n        U               1e-6;\n        \"(k|omega)\"     1e-6;\n    }}\n}}\n\nrelaxationFactors\n{{\n    equations\n    {{\n        U               {relax};\n        \".*\"            {relax};\n    }}\n}}\n",
    );
    files.push(("system/fvSolution".to_string(), s));

    // system/createPatchDict: the Gmsh "symmetry" patch becomes a new patch `sym` of type
    // symmetryPlane and the "wing" patch becomes a `wingWall` of type wall (createPatch keeps the type when a patch is reused under its old name).
    let mut s = header("dictionary", "createPatchDict", "system");
    s.push_str(
        "pointSync       false;\n\npatches\n(\n    {\n        name            sym;\n        patchInfo\n        {\n            type            symmetryPlane;\n        }\n        constructFrom   patches;\n        patches         (symmetry);\n    }\n    {\n        name            wingWall;\n        patchInfo\n        {\n            type            wall;\n            inGroups        (wall);\n        }\n        constructFrom   patches;\n        patches         (wing);\n    }\n);\n",
    );
    if !cfd.boundary_layer {
        files.push(("system/createPatchDict".to_string(), s));
    } else {
        files.extend(snappy_files(m, cfd));
    }

    // constant/transportProperties, constant/turbulenceProperties
    let mut s = header("dictionary", "transportProperties", "constant");
    let _ = write!(
        s,
        "transportModel  Newtonian;\nnu              [0 2 -1 0 0 0 0] {:.8e};\n",
        f.nu
    );
    files.push(("constant/transportProperties".to_string(), s));
    let mut s = header("dictionary", "turbulenceProperties", "constant");
    s.push_str("simulationType  RAS;\n\nRAS\n{\n    RASModel        kOmegaSST;\n    turbulence      on;\n    printCoeffs     on;\n}\n");
    files.push(("constant/turbulenceProperties".to_string(), s));

    // 0/ fields. Patches: wingWall, sym (symmetryPlane), farfield.
    let sym = if cfd.boundary_layer {
        ""
    } else {
        "    sym\n    {\n        type            symmetryPlane;\n    }\n"
    };
    let vec_field = |class: &str,
                     object: &str,
                     dims: &str,
                     internal: &str,
                     wing: &str,
                     far: &str| {
        let mut s = header(class, object, "0");
        let _ = write!(
            s,
            "dimensions      {dims};\n\ninternalField   uniform {internal};\n\nboundaryField\n{{\n    wingWall\n    {{\n{wing}    }}\n{sym}    farfield\n    {{\n{far}    }}\n}}\n"
        );
        s
    };
    let uvec = format!("({:.6} 0 {:.6})", f.ux, f.uz);
    files.push((
        "0/U".into(),
        vec_field(
            "volVectorField",
            "U",
            "[0 1 -1 0 0 0 0]",
            &uvec,
            "        type            noSlip;\n",
            &format!(
                "        type            freestreamVelocity;\n        freestreamValue uniform {uvec};\n"
            ),
        ),
    ));
    files.push((
        "0/p".into(),
        vec_field(
            "volScalarField",
            "p",
            "[0 2 -2 0 0 0 0]",
            "0",
            "        type            zeroGradient;\n",
            "        type            freestreamPressure;\n        freestreamValue uniform 0;\n",
        ),
    ));
    files.push((
        "0/k".into(),
        vec_field(
            "volScalarField",
            "k",
            "[0 2 -2 0 0 0 0]",
            &format!("{:.8e}", f.k),
            &format!("        type            kqRWallFunction;\n        value           uniform {:.8e};\n", f.k),
            &format!("        type            freestream;\n        freestreamValue uniform {:.8e};\n", f.k),
        ),
    ));
    files.push((
        "0/omega".into(),
        vec_field(
            "volScalarField",
            "omega",
            "[0 0 -1 0 0 0 0]",
            &format!("{:.8e}", f.omega),
            &format!("        type            omegaWallFunction;\n        value           uniform {:.8e};\n", f.omega),
            &format!("        type            freestream;\n        freestreamValue uniform {:.8e};\n", f.omega),
        ),
    ));
    let nut = f.k / f.omega;
    files.push((
        "0/nut".into(),
        vec_field(
            "volScalarField",
            "nut",
            "[0 2 -1 0 0 0 0]",
            &format!("{nut:.8e}"),
            "        type            nutUSpaldingWallFunction;\n        value           uniform 0;\n",
            &format!("        type            calculated;\n        value           uniform {nut:.8e};\n"),
        ),
    ));
    files
}

/// Parse the columns of a `forceCoeffs` output file: the header line is the last `#` comment
/// line that starts with `Time`; returns the last data row as (column name -> value). ESI
/// versions write `forceCoeffs.dat` or `coefficient.dat`; the column order differs between
/// versions, so the values are read by name.
pub fn read_force_coeffs_last(text: &str) -> Option<std::collections::BTreeMap<String, f64>> {
    let (names, rows) = read_force_rows(text);
    let v = rows.last()?.clone();
    Some(names.into_iter().zip(v).collect())
}

/// All data rows of a `forceCoeffs` file with the column names of its header line.
fn read_force_rows(text: &str) -> (Vec<String>, Vec<Vec<f64>>) {
    let mut names: Vec<String> = vec![];
    let mut rows: Vec<Vec<f64>> = vec![];
    for l in text.lines() {
        let t = l.trim();
        if let Some(h) = t.strip_prefix('#') {
            let cols: Vec<&str> = h.split_whitespace().collect();
            if cols.first() == Some(&"Time") {
                names = cols.iter().map(|s| s.to_string()).collect();
            }
        } else if !t.is_empty() {
            let v: Vec<f64> = t
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            if !names.is_empty() && v.len() == names.len() {
                rows.push(v);
            }
        }
    }
    (names, rows)
}

/// Mean of every column over the last `frac` of the iterations, and the relative spread
/// (max - min) / |mean| of the drag coefficient `Cd` over that window. A steady RANS run on a
/// layered mesh oscillates by a percent or two without ever meeting the residual targets, so the
/// window mean is a better estimate than the last row.
pub fn force_window_mean(
    text: &str,
    frac: f64,
) -> Option<(std::collections::BTreeMap<String, f64>, f64)> {
    let (names, rows) = read_force_rows(text);
    if rows.is_empty() {
        return None;
    }
    let n = ((rows.len() as f64 * frac).ceil() as usize).clamp(1, rows.len());
    let win = &rows[rows.len() - n..];
    let mean: Vec<f64> = (0..names.len())
        .map(|c| win.iter().map(|r| r[c]).sum::<f64>() / n as f64)
        .collect();
    let cd = names.iter().position(|x| x == "Cd")?;
    let (lo, hi) = win.iter().fold((f64::MAX, f64::MIN), |(l, h), r| {
        (l.min(r[cd]), h.max(r[cd]))
    });
    let spread = (hi - lo) / mean[cd].abs().max(1e-12);
    // The Time column keeps the last iteration, not its mean.
    let mut out: std::collections::BTreeMap<String, f64> =
        names.iter().cloned().zip(mean).collect();
    if let Some(t) = names.iter().position(|x| x == "Time") {
        out.insert("Time".into(), rows[rows.len() - 1][t]);
    }
    Some((out, spread))
}

/// The `forceCoeffs` file of a case: the one in the newest start-time directory.
fn find_force_coeffs(case: &Path) -> Option<PathBuf> {
    let root = case.join("postProcessing");
    let mut found: Vec<(f64, PathBuf)> = vec![];
    for fo in std::fs::read_dir(&root).ok()?.flatten() {
        if !fo.file_name().to_string_lossy().starts_with("forceCoeffs") {
            continue;
        }
        for t in std::fs::read_dir(fo.path()).into_iter().flatten().flatten() {
            let time = t
                .file_name()
                .to_string_lossy()
                .parse::<f64>()
                .unwrap_or(0.0);
            for name in ["forceCoeffs.dat", "coefficient.dat"] {
                let p = t.path().join(name);
                if p.is_file() {
                    found.push((time, p));
                }
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.pop().map(|x| x.1)
}

/// Pressure and viscous drag coefficients from the `forces1` output (`force.dat`, last row):
/// the x component of the pressure and viscous force divided by q Aref, where the drag direction
/// is the freestream direction at zero angle of attack (so only meaningful at alpha 0).
pub fn force_split_cd(case: &Path, q_aref: f64) -> Option<(f64, f64)> {
    let root = case.join("postProcessing");
    let mut best: Option<(f64, PathBuf)> = None;
    for fo in std::fs::read_dir(&root).ok()?.flatten() {
        if fo.file_name().to_string_lossy() != "forces1" {
            continue;
        }
        for t in std::fs::read_dir(fo.path()).into_iter().flatten().flatten() {
            let time = t
                .file_name()
                .to_string_lossy()
                .parse::<f64>()
                .unwrap_or(0.0);
            let p = t.path().join("force.dat");
            if p.is_file() && best.as_ref().is_none_or(|b| time > b.0) {
                best = Some((time, p));
            }
        }
    }
    let text = std::fs::read_to_string(best?.1).ok()?;
    let last = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))?;
    // "Time (total) (pressure) (viscous)": older and newer ESI releases write the vectors with
    // or without brackets, so strip them and read the numbers in order.
    let v: Vec<f64> = last
        .replace(['(', ')'], " ")
        .split_whitespace()
        .filter_map(|x| x.parse().ok())
        .collect();
    if v.len() < 10 || q_aref <= 0.0 {
        return None;
    }
    Some((v[4] / q_aref, v[7] / q_aref))
}

/// Wall y+ of the `wing` patch from the `yPlus` function object's log lines:
/// "patch wingWall y+ : min = 3.1, max = 140.2, average = 55.0". Last occurrence wins.
pub fn parse_y_plus(log: &[String]) -> Option<(f64, f64, f64)> {
    let mut out = None;
    for l in log {
        let Some(rest) = l.split("y+ :").nth(1) else {
            continue;
        };
        if !l.contains("wingWall") {
            continue;
        }
        let num = |key: &str| {
            rest.split(key)
                .nth(1)
                .and_then(|r| r.trim_start_matches([' ', '=']).split([',', ' ']).next())
                .and_then(|x| x.trim().parse::<f64>().ok())
        };
        if let (Some(a), Some(b), Some(c)) = (num("min"), num("max"), num("average")) {
            out = Some((a, b, c));
        }
    }
    out
}

/// What snappyHexMesh reported about the wing prism layers.
#[derive(Debug, PartialEq)]
pub struct LayerInfo {
    pub requested: u32,
    pub avg_layers: f64,
    pub thickness_pct: f64,
    /// Share of the wing faces that carry layers in the last layer iteration.
    pub coverage_pct: f64,
}

/// Parses the layer summary of the log: the last row `wingWall <faces> <requested> <avg layers>
/// <overall thickness> <% of target>` (the table printed before the iterations has only five
/// columns and is skipped) and the last "Extruding N out of M faces" line.
pub fn parse_layers(log: &[String]) -> Option<LayerInfo> {
    let mut row = None;
    let mut cover = None;
    for l in log {
        let t = l.trim().trim_start_matches('|').trim();
        let f: Vec<&str> = t.split_whitespace().collect();
        if f.len() == 6 && f[0] == "wingWall" {
            let n = |i: usize| f[i].parse::<f64>().ok();
            if let (Some(req), Some(avg), Some(pct)) = (n(2), n(3), n(5)) {
                row = Some((req as u32, avg, pct));
            }
        }
        if let Some(rest) = t.strip_prefix("Extruding ") {
            let mut it = rest.split_whitespace();
            if let (Some(a), Some("out"), Some("of"), Some(b)) =
                (it.next(), it.next(), it.next(), it.next())
            {
                if let (Ok(a), Ok(b)) = (a.parse::<f64>(), b.parse::<f64>()) {
                    if b > 0.0 {
                        cover = Some(100.0 * a / b);
                    }
                }
            }
        }
    }
    let (requested, avg_layers, thickness_pct) = row?;
    Some(LayerInfo {
        requested,
        avg_layers,
        thickness_pct,
        coverage_pct: cover.unwrap_or(0.0),
    })
}

/// The wall y+ of every `wingWall` face from the `yPlus` field in the newest time directory of a
/// case (`value nonuniform List<scalar> N ( ... )`); None when the field was not written.
pub fn read_y_plus_values(case: &Path) -> Option<Vec<f64>> {
    let mut best: Option<(f64, PathBuf)> = None;
    for e in std::fs::read_dir(case).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Ok(t) = name.parse::<f64>() {
            let f = e.path().join("yPlus");
            if f.is_file() && best.as_ref().is_none_or(|b| t > b.0) {
                best = Some((t, f));
            }
        }
    }
    let text = std::fs::read_to_string(best?.1).ok()?;
    let wall = &text[text.find("wingWall")?..];
    let list = &wall[wall.find("nonuniform List<scalar>")?..];
    let open = list.find('(')?;
    let close = list[open..].find(')')? + open;
    let v: Vec<f64> = list[open + 1..close]
        .split_whitespace()
        .filter_map(|x| x.parse().ok())
        .collect();
    (!v.is_empty()).then_some(v)
}

/// (median, 90th percentile, share of faces within 15..=150 in percent) of y+ values.
pub fn y_plus_stats(values: &[f64]) -> (f64, f64, f64) {
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let at = |p: f64| v[((v.len() as f64 * p) as usize).min(v.len() - 1)];
    let inside = v.iter().filter(|y| (15.0..=150.0).contains(*y)).count();
    (at(0.5), at(0.9), 100.0 * inside as f64 / v.len() as f64)
}

/// OpenFOAM version from the solver banner: ESI "Build  : OPENFOAM=1912 patch=200626" or
/// Foundation "Version:  8".
fn parse_version(log: &[String]) -> Option<String> {
    log.iter().find_map(|l| {
        let t = l.trim().trim_start_matches('|').trim();
        if let Some(b) = t.strip_prefix("Build  : OPENFOAM=") {
            return Some(format!("v{}", b.split_whitespace().next()?));
        }
        t.strip_prefix("Version:")
            .map(|v| v.trim().trim_end_matches('|').trim().to_string())
            .filter(|v| !v.is_empty())
    })
}

fn parse_polar(
    dir: &Path,
    log: &[String],
    m: &AircraftModel,
    cfd: &CfdOptions,
) -> Result<ToolResult, ToolError> {
    let tool = ToolId::Openfoam;
    let mut r = ToolResult::new(tool);
    let mut pts = vec![];
    for &a in &cfd.alphas_deg {
        let tag = alpha_tag(a);
        let case = dir.join(case_dir(&tag));
        let path = find_force_coeffs(&case).ok_or_else(|| ToolError::Parse {
            tool,
            msg: format!(
                "no forceCoeffs output under {}/postProcessing; the solver wrote none",
                case.display()
            ),
        })?;
        let text = std::fs::read_to_string(&path).map_err(|e| ToolError::Parse {
            tool,
            msg: format!("reading {}: {e}", path.display()),
        })?;
        let mut row = read_force_coeffs_last(&text).ok_or_else(|| ToolError::Parse {
            tool,
            msg: format!("no data rows in {}", path.display()),
        })?;
        let hit_limit = row
            .get("Time")
            .is_some_and(|t| *t >= cfd.iterations as f64 - 0.5);
        let mut spread = None;
        if hit_limit && cfd.iterations >= 50 {
            if let Some((mean, sp)) = force_window_mean(&text, 0.2) {
                row = mean;
                spread = Some(sp);
            }
        }
        let get = |k: &str| row.get(k).copied();
        let (Some(cl), Some(cd)) = (get("Cl"), get("Cd")) else {
            return Err(ToolError::Parse {
                tool,
                msg: format!("{} has no Cl/Cd columns", path.display()),
            });
        };
        if let Some(t) = get("Time") {
            r.extra.insert(format!("iterations_{tag}"), t);
            if t >= cfd.iterations as f64 - 0.5 {
                match spread {
                    Some(sp) if sp < FORCE_STEADY => r.notes.push(format!(
                        "alpha {a} deg: the residual targets were not met in {} iterations, but CD varied only {:.1} % over the last 20 % of them, so the window mean is used",
                        cfd.iterations,
                        100.0 * sp
                    )),
                    _ => r.notes.push(format!(
                        "alpha {a} deg: ran all {} iterations without meeting the residual targets and the forces were still moving{}; the solution may be unconverged (raise iterations or coarsen/refine the mesh)",
                        cfd.iterations,
                        spread.map_or(String::new(), |sp| format!(" (CD spread {:.1} % over the last 20 %)", 100.0 * sp))
                    )),
                }
                if let Some(sp) = spread {
                    r.extra.insert(format!("cd_spread_pct_{tag}"), 100.0 * sp);
                }
            }
        }
        pts.push(PolarPoint {
            alpha_deg: a,
            cl,
            cd,
            cmy: get("CmPitch").or_else(|| get("Cm")),
        });
    }
    for (i, p) in pts.iter().enumerate() {
        let tag = alpha_tag(cfd.alphas_deg[i]);
        r.extra.insert(format!("cl_{tag}"), p.cl);
        r.extra.insert(format!("cd_{tag}"), p.cd);
        if let Some(c) = p.cmy {
            r.extra.insert(format!("cmy_{tag}"), c);
        }
    }
    if let Some(last) = pts.last() {
        r.cl = Some(last.cl);
        r.cd = Some(last.cd);
    }
    match fit_polar(&pts) {
        Some((cd0, k, cla, cl0)) => {
            r.extra.insert("cd0".into(), cd0);
            r.extra.insert("k1".into(), k);
            r.extra.insert("cl_alpha_per_deg".into(), cla);
            r.extra.insert("cl_at_alpha0".into(), cl0);
            r.extra.insert("cd0_friction_estimate".into(), 0.0);
            if k > 0.0 && m.aspect_ratio > 0.0 {
                r.extra.insert(
                    "oswald_e".into(),
                    1.0 / (std::f64::consts::PI * m.aspect_ratio * k),
                );
            }
            r.notes.push(
                "CD0 and k1 are fitted to the RANS CD values (viscous drag is in the solution, no separate friction estimate is added)".into(),
            );
        }
        None => r.notes.push(
            "fewer than 2 usable angles of attack (3 or more fit a polar), so no polar was fitted; CL and CD are the last point".into(),
        ),
    }
    for &a in cfd.alphas_deg.iter().filter(|a| a.abs() < 1e-9) {
        let f = freestream(m, cfd, 0.0);
        let aref = if cfd.boundary_layer {
            m.area
        } else {
            m.area / 2.0
        };
        let q_aref = 0.5 * f.rho * f.speed * f.speed * aref;
        if let Some((cp, cv)) = force_split_cd(&dir.join(case_dir(&alpha_tag(a))), q_aref) {
            r.extra.insert("cd_pressure_a0p00".into(), cp);
            r.extra.insert("cd_viscous_a0p00".into(), cv);
            r.notes.push(format!(
                "drag split at alpha 0: pressure {cp:.5}, viscous {cv:.5} ({:.0} % viscous)",
                100.0 * cv / (cp + cv)
            ));
        }
    }
    let wall_values: Vec<f64> = cfd
        .alphas_deg
        .iter()
        .filter_map(|&a| read_y_plus_values(&dir.join(case_dir(&alpha_tag(a)))))
        .flatten()
        .collect();
    if !wall_values.is_empty() {
        let (med, p90, inside) = y_plus_stats(&wall_values);
        r.extra.insert("y_plus_median".into(), med);
        r.extra.insert("y_plus_p90".into(), p90);
        r.extra.insert("y_plus_in_15_150_pct".into(), inside);
        r.notes.push(format!(
            "wing wall y+ per face: median {med:.0}, 90th percentile {p90:.0}, {inside:.0} % of the faces inside 15 to 150 (the average is pulled up by a few faces on sharp edges)"
        ));
    }
    let layers = parse_layers(log);
    if let Some(l) = &layers {
        r.extra.insert("layer_coverage_pct".into(), l.coverage_pct);
        r.extra.insert("layers_avg".into(), l.avg_layers);
        r.notes.push(format!(
            "snappyHexMesh prism layers on the wing: {:.1} % of the wing faces were extruded, on average {:.1} of the {} requested layers (thickness reached {:.0} % of the target); faces without layers (sharp edges) keep a coarse first cell",
            l.coverage_pct, l.avg_layers, l.requested, l.thickness_pct
        ));
    }
    if let Some((lo, hi, avg)) = parse_y_plus(log) {
        r.extra.insert("y_plus_min".into(), lo);
        r.extra.insert("y_plus_max".into(), hi);
        r.extra.insert("y_plus_avg".into(), avg);
        let typical = r.extra.get("y_plus_median").copied().unwrap_or(avg);
        let verdict = if typical > 300.0 {
            "far too coarse for wall functions at the wall (first cell too thick)"
        } else if typical < 30.0 {
            "in the viscous sublayer range, where wall functions are not valid"
        } else {
            "inside the usual 30 to 300 wall-function range"
        };
        let mesh = if cfd.boundary_layer {
            format!(
                "The first prism cell was sized for y+ {:.0}; the maximum comes from faces on sharp edges and the tip that got no layers",
                cfd.target_y_plus
            )
        } else {
            "The Gmsh mesh has no prism layers, so y+ is whatever the tetrahedra give; set boundary_layer = true for a layered snappyHexMesh mesh".to_string()
        };
        r.notes.push(format!(
            "wall y+ on the wing: min {lo:.1}, max {hi:.1}, average {avg:.1}; typical value {typical:.0} is {verdict}. {mesh}"
        ));
    }
    let mach_n = mach(m, cfd);
    if mach_n > MACH_LIMIT {
        r.notes.push(format!(
            "Mach {mach_n:.2} is above {MACH_LIMIT}: simpleFoam is incompressible, so compressibility effects are missing; use SU2 for this speed"
        ));
    }
    let ver = parse_version(log).map_or(String::new(), |v| format!(" OpenFOAM version {v}."));
    let mesh_note = if cfd.boundary_layer {
        "The mesh is a snappyHexMesh hex-dominant mesh of the full-span wing with prism layers (first cell for the target y+, full mesh quality limits relaxed so the layers survive); the iteration limit is often too low for a converged polar"
    } else {
        "The Gmsh tetrahedral mesh has NO boundary layer (no prism layers, first-cell height not set for a target y+), so skin friction and separation are only roughly resolved"
    };
    let model = if cfd.boundary_layer {
        "full wing"
    } else {
        "half wing with symmetry plane"
    };
    r.notes.push(format!(
        "SCREENING ONLY: steady RANS (simpleFoam, k-omega SST, wall functions), {model}, Mach {mach_n:.3}, incompressible. {mesh_note}; check y+ and mesh convergence before using the polar. No fuselage, tail or nacelles.{ver}"
    ));
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "msh") {
            r.artifacts.push(p);
        }
    }
    for &a in &cfd.alphas_deg {
        if let Some(p) = find_force_coeffs(&dir.join(case_dir(&alpha_tag(a)))) {
            r.artifacts.push(p);
        }
    }
    r.artifacts.sort();
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_has_mesh_then_three_steps_per_angle() {
        let m = crate::model::tests::sample();
        let d = Openfoam.build_deck(&m, &ToolConfig::default()).unwrap();
        assert_eq!(d.steps.len(), 1 + 3 * 3);
        assert!(!d.first_incomplete());
        for f in [
            "case_a0p00/system/controlDict",
            "case_a2p00/system/fvSchemes",
            "case_a4p00/system/fvSolution",
            "case_a4p00/system/createPatchDict",
            "case_a4p00/constant/transportProperties",
            "case_a4p00/constant/turbulenceProperties",
            "case_a4p00/0/U",
            "case_a4p00/0/p",
            "case_a4p00/0/k",
            "case_a4p00/0/omega",
            "case_a4p00/0/nut",
        ] {
            assert!(d.files.iter().any(|(n, _)| n == f), "missing {f}");
        }
        let cd = &d
            .files
            .iter()
            .find(|(n, _)| n.ends_with("a4p00/system/controlDict"))
            .unwrap()
            .1;
        assert!(cd.contains("forceCoeffs") && cd.contains("Aref            8.0"));
        assert!(cd.contains("patches         (wingWall)"));
    }

    fn layered() -> CfdOptions {
        CfdOptions {
            boundary_layer: true,
            ..CfdOptions::default()
        }
    }

    #[test]
    fn layered_deck_runs_snappy_per_angle() {
        let m = crate::model::tests::sample();
        let d = Openfoam
            .build_deck_with(&m, &ToolConfig::default(), &layered())
            .unwrap();
        // gmsh, blockMesh, surfaceFeatureExtract, snappyHexMesh, simpleFoam per angle.
        assert_eq!(d.steps.len(), 5 * 3);
        assert!(!d.first_incomplete());
        for f in [
            "wing_stl.geo",
            "case_a0p00/system/blockMeshDict",
            "case_a0p00/system/snappyHexMeshDict",
            "case_a0p00/system/surfaceFeatureExtractDict",
            "case_a4p00/constant/triSurface/README",
        ] {
            assert!(d.files.iter().any(|(n, _)| n == f), "missing {f}");
        }
        assert!(!d.files.iter().any(|(n, _)| n.ends_with("createPatchDict")));
        let get = |n: &str| &d.files.iter().find(|(x, _)| x == n).unwrap().1;
        let snappy = get("case_a0p00/system/snappyHexMeshDict");
        assert!(snappy.contains("firstLayerThickness") && snappy.contains("wingWall"));
        // A full wing in the domain: no symmetry plane, full reference area.
        assert!(!get("case_a0p00/0/U").contains("symmetryPlane"));
        assert!(get("case_a0p00/system/controlDict").contains("Aref            16.0"));
        assert!(!get("case_a0p00/system/blockMeshDict").contains("symmetry"));
        // The relaxation that kept the thin layers stable in the real run.
        assert!(get("case_a0p00/system/fvSolution").contains("U               0.7;"));
    }

    #[test]
    fn parallel_layered_deck_decomposes_runs_mpi_and_reconstructs() {
        let m = crate::model::tests::sample();
        let cfd = CfdOptions {
            mpi_ranks: 4,
            ..layered()
        };
        let d = Openfoam
            .build_deck_with(&m, &ToolConfig::default(), &cfd)
            .unwrap();
        let labels: Vec<&str> = d.steps.iter().map(|s| s.label.as_str()).collect();
        assert!(labels.iter().any(|l| l.starts_with("decomposePar")));
        assert!(labels.iter().any(|l| l.starts_with("reconstructPar")));
        let run = d
            .steps
            .iter()
            .find(|s| s.label.starts_with("simpleFoam on 4 cores"))
            .unwrap();
        assert_eq!(run.program, Program::Named("mpirun".into()));
        assert!(
            run.args.contains(&"{main}".to_string()) && run.args.contains(&"-parallel".to_string())
        );
        assert!(d
            .files
            .iter()
            .any(|(n, t)| n.ends_with("decomposeParDict") && t.contains("numberOfSubdomains 4")));
    }

    #[test]
    fn edge_refinement_boxes_follow_both_edges() {
        let m = crate::model::tests::sample();
        let cfd = CfdOptions {
            le_levels: 1,
            te_levels: 2,
            ..layered()
        };
        let d = Openfoam
            .build_deck_with(&m, &ToolConfig::default(), &cfd)
            .unwrap();
        let snappy = &d
            .files
            .iter()
            .find(|(n, _)| n == "case_a0p00/system/snappyHexMeshDict")
            .unwrap()
            .1;
        assert!(snappy.contains("le0") && snappy.contains("te11"));
        assert!(snappy.contains("searchableBox") && snappy.contains("mode inside"));
        let off = Openfoam
            .build_deck_with(&m, &ToolConfig::default(), &layered())
            .unwrap();
        let plain = &off
            .files
            .iter()
            .find(|(n, _)| n == "case_a0p00/system/snappyHexMeshDict")
            .unwrap()
            .1;
        assert!(!plain.contains("searchableBox"));
    }

    #[test]
    fn layered_deck_rejects_bad_y_plus() {
        let m = crate::model::tests::sample();
        for y in [0.0, 400.0] {
            let c = CfdOptions {
                target_y_plus: y,
                ..layered()
            };
            assert!(Openfoam
                .build_deck_with(&m, &ToolConfig::default(), &c)
                .is_err());
        }
    }

    #[test]
    fn first_cell_height_scales_with_y_plus() {
        let m = crate::model::tests::sample();
        let h30 = first_cell_height(&m, &layered());
        let h1 = first_cell_height(
            &m,
            &CfdOptions {
                target_y_plus: 1.0,
                ..layered()
            },
        );
        assert!((h30 / h1 - 30.0).abs() < 1e-9);
        // Flat-plate estimate at a few tens of m/s: well below a millimetre for y+ 30.
        assert!(h30 > 1.0e-5 && h30 < 2.0e-3, "{h30}");
        // A thinner first cell needs more layers to span the same thickness, within 3..=20.
        assert!(
            layer_count(&m, &layered(), h30 / 10.0, 1.3) > layer_count(&m, &layered(), h30, 1.3)
        );
        assert!((3..=20).contains(&layer_count(&m, &layered(), 1.0e-9, 1.3)));
    }

    #[test]
    fn layer_summary_is_parsed() {
        let log: Vec<String> = [
            "  | wingWall 16171    16       0.000198  0.0158",
            "  | Extruding 7509 out of 16171 faces (46.4 %). Removed extrusion at 0 faces.",
            "  | wingWall 16172    16       9.17     0.0399    93.4",
            "  | Extruding 16100 out of 16172 faces (99.55 %). Removed extrusion at 0 faces.",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let l = parse_layers(&log).unwrap();
        assert_eq!(l.requested, 16);
        assert!((l.avg_layers - 9.17).abs() < 1e-12 && (l.thickness_pct - 93.4).abs() < 1e-12);
        assert!((l.coverage_pct - 100.0 * 16100.0 / 16172.0).abs() < 1e-9);
        assert_eq!(parse_layers(&[]), None);
    }

    #[test]
    fn freestream_follows_angle_of_attack() {
        let m = crate::model::tests::sample();
        let f = freestream(&m, &CfdOptions::default(), 10.0);
        assert!((f.uz / f.ux - 10f64.to_radians().tan()).abs() < 1e-12);
        assert!((f.ux.hypot(f.uz) - f.speed).abs() < 1e-9);
        assert!(f.nu > 1.0e-5 && f.nu < 2.0e-5, "{}", f.nu);
    }

    #[test]
    fn force_coeffs_read_by_column_name() {
        // ESI v1912 and Foundation layouts differ in column order.
        let esi = "# Force coefficients\n# liftDir : (0 0 1)\n# Time          Cm              Cd              Cl\n1 0.1 0.5 0.2\n2 0.01 0.02 0.31\n";
        let r = read_force_coeffs_last(esi).unwrap();
        assert_eq!((r["Cl"], r["Cd"], r["Cm"]), (0.31, 0.02, 0.01));
        let v = "# Time\tCd\tCs\tCl\tCmRoll\tCmPitch\tCmYaw\n3\t0.03\t0\t0.4\t0\t-0.05\t0\n";
        let r = read_force_coeffs_last(v).unwrap();
        assert_eq!((r["Cl"], r["CmPitch"]), (0.4, -0.05));
        assert!(read_force_coeffs_last("# Time Cd Cl\n").is_none());
    }

    #[test]
    fn force_window_mean_averages_the_tail() {
        let mut t = String::from("# Time Cd Cl\n");
        for i in 1..=10 {
            let cd = if i <= 5 {
                1.0
            } else {
                0.10 + 0.01 * (i % 2) as f64
            };
            t += &format!("{i} {cd} 0.5\n");
        }
        let (m, sp) = force_window_mean(&t, 0.4).unwrap();
        // last 4 rows: i = 7..=10 -> cd 0.11, 0.10, 0.11, 0.10
        assert!((m["Cd"] - 0.105).abs() < 1e-12 && m["Time"] == 10.0);
        assert!((sp - 0.01 / 0.105).abs() < 1e-9);
        assert!(force_window_mean("# Time Cd\n", 0.2).is_none());
    }

    #[test]
    fn pressure_and_viscous_drag_split_is_read() {
        let dir = std::env::temp_dir().join(format!("acd-split-{}", std::process::id()));
        let d = dir.join("postProcessing/forces1/0");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("force.dat"),
            "# Time total_x total_y total_z pressure_x pressure_y pressure_z viscous_x viscous_y viscous_z\n\
             1 9 0 0 1 0 0 8 0 0\n\
             2 1.033 0 0 0.177 0 0 0.856 0 0\n",
        )
        .unwrap();
        let (cp, cv) = force_split_cd(&dir, 130.0).unwrap();
        assert!((cp - 0.177 / 130.0).abs() < 1e-12 && (cv - 0.856 / 130.0).abs() < 1e-12);
        assert!(force_split_cd(&dir, 0.0).is_none());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(force_split_cd(&dir, 130.0).is_none());
    }

    #[test]
    fn y_plus_field_and_stats() {
        let dir = std::env::temp_dir().join(format!("acd-yplus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (t, vals) in [("10", "1 2"), ("30", "20 40 60 400")] {
            let d = dir.join(t);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(
                d.join("yPlus"),
                format!("boundaryField\n{{\n    farfield {{ type calculated; value uniform 0; }}\n    wingWall\n    {{\n        type calculated;\n        value nonuniform List<scalar>\n4\n(\n{vals}\n)\n;\n    }}\n}}\n"),
            )
            .unwrap();
        }
        let v = read_y_plus_values(&dir).unwrap();
        assert_eq!(v, vec![20.0, 40.0, 60.0, 400.0]);
        let (med, p90, inside) = y_plus_stats(&v);
        assert_eq!((med, p90, inside), (60.0, 400.0, 75.0));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(read_y_plus_values(&dir).is_none());
    }

    #[test]
    fn y_plus_line_is_parsed() {
        let log = vec![
            "yPlus yPlus1 write:".to_string(),
            "    patch wingWall y+ : min = 3.5, max = 140.25, average = 55.1".to_string(),
        ];
        assert_eq!(parse_y_plus(&log), Some((3.5, 140.25, 55.1)));
        assert_eq!(parse_y_plus(&[]), None);
    }

    #[test]
    fn project_env_for_esi_layout_and_package_layout() {
        let root = std::env::temp_dir().join(format!("acd-foam-env-{}", std::process::id()));
        let plat = root.join("platforms/linux64GccDPInt32Opt");
        std::fs::create_dir_all(plat.join("bin")).unwrap();
        std::fs::create_dir_all(plat.join("lib/sys-openmpi")).unwrap();
        std::fs::create_dir_all(root.join("etc")).unwrap();
        std::fs::write(plat.join("lib/libOpenFOAM.so"), "").unwrap();
        std::fs::write(root.join("etc/controlDict"), "").unwrap();
        let env = project_env(&plat.join("bin/simpleFoam"));
        if std::env::var_os("WM_PROJECT_DIR").is_none() {
            assert!(env
                .iter()
                .any(|(k, v)| k == "WM_PROJECT_DIR" && v == &root.display().to_string()));
        }
        let ld = &env.iter().find(|(k, _)| k == "LD_LIBRARY_PATH").unwrap().1;
        // Windows joins with backslashes: compare with one separator
        assert!(
            ld.replace('\\', "/")
                .contains("platforms/linux64GccDPInt32Opt/lib/sys-openmpi"),
            "{ld}"
        );
        // a plain /usr/bin style install without lib/libOpenFOAM.so sets no library path
        assert!(!project_env(Path::new("/nonexistent/bin/simpleFoam"))
            .iter()
            .any(|(k, _)| k == "LD_LIBRARY_PATH"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_bad_options() {
        let m = crate::model::tests::sample();
        let c = CfdOptions {
            alphas_deg: vec![],
            ..CfdOptions::default()
        };
        assert!(Openfoam
            .build_deck_with(&m, &ToolConfig::default(), &c)
            .is_err());
    }
}
