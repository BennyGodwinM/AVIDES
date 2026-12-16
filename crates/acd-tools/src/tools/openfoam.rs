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
use crate::result::ToolResult;
use crate::settings::CfdOptions;
use crate::tool::{find_executable, Deck, DetectSource, Program, Step, Tool, Verification};
use crate::tools::su2::{
    alpha_tag, fit_polar, geo_script, isa_temperature, mach, PolarPoint, GAMMA, R_AIR,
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
        "functions\n{{\n    forceCoeffs1\n    {{\n        type            forceCoeffs;\n        libs            (\"libforces.so\");\n        writeControl    timeStep;\n        writeInterval   1;\n        patches         (wingWall);\n        rho             rhoInf;\n        rhoInf          {:.6};\n        liftDir         ({:.8} 0 {:.8});\n        dragDir         ({:.8} 0 {:.8});\n        CofR            ({:.6} 0 0);\n        pitchAxis       (0 1 0);\n        magUInf         {:.6};\n        lRef            {:.6};\n        Aref            {:.6};\n    }}\n\n    yPlus1\n    {{\n        type            yPlus;\n        libs            (\"libfieldFunctionObjects.so\");\n        writeControl    writeTime;\n    }}\n}}\n",
        f.rho,
        -a.sin(),
        a.cos(),
        a.cos(),
        a.sin(),
        m.cg_x,
        f.speed,
        m.mac,
        // Half model on a symmetry plane: the reference area is half the wing area (as for SU2).
        m.area / 2.0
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
    s.push_str(
        "solvers\n{\n    p\n    {\n        solver          GAMG;\n        smoother        GaussSeidel;\n        tolerance       1e-8;\n        relTol          0.1;\n    }\n    \"(U|k|omega)\"\n    {\n        solver          smoothSolver;\n        smoother        symGaussSeidel;\n        tolerance       1e-9;\n        relTol          0.1;\n    }\n}\n\nSIMPLE\n{\n    nNonOrthogonalCorrectors 1;\n    consistent      yes;\n    residualControl\n    {\n        p               1e-5;\n        U               1e-6;\n        \"(k|omega)\"     1e-6;\n    }\n}\n\nrelaxationFactors\n{\n    equations\n    {\n        U               0.9;\n        \".*\"            0.9;\n    }\n}\n",
    );
    files.push(("system/fvSolution".to_string(), s));

    // system/createPatchDict: the Gmsh "symmetry" patch becomes a new patch `sym` of type
    // symmetryPlane and the "wing" patch becomes a `wingWall` of type wall (createPatch keeps the type when a patch is reused under its old name).
    let mut s = header("dictionary", "createPatchDict", "system");
    s.push_str(
        "pointSync       false;\n\npatches\n(\n    {\n        name            sym;\n        patchInfo\n        {\n            type            symmetryPlane;\n        }\n        constructFrom   patches;\n        patches         (symmetry);\n    }\n    {\n        name            wingWall;\n        patchInfo\n        {\n            type            wall;\n            inGroups        (wall);\n        }\n        constructFrom   patches;\n        patches         (wing);\n    }\n);\n",
    );
    files.push(("system/createPatchDict".to_string(), s));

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
    let vec_field = |class: &str,
                     object: &str,
                     dims: &str,
                     internal: &str,
                     wing: &str,
                     far: &str| {
        let mut s = header(class, object, "0");
        let _ = write!(
            s,
            "dimensions      {dims};\n\ninternalField   uniform {internal};\n\nboundaryField\n{{\n    wingWall\n    {{\n{wing}    }}\n    sym\n    {{\n        type            symmetryPlane;\n    }}\n    farfield\n    {{\n{far}    }}\n}}\n"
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
    let mut names: Vec<String> = vec![];
    let mut last: Option<Vec<f64>> = None;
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
                last = Some(v);
            }
        }
    }
    let v = last?;
    Some(names.into_iter().zip(v).collect())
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
        let row = read_force_coeffs_last(&text).ok_or_else(|| ToolError::Parse {
            tool,
            msg: format!("no data rows in {}", path.display()),
        })?;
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
                r.notes.push(format!(
                    "alpha {a} deg: ran all {} iterations without meeting the residual targets; the solution may be unconverged (raise iterations or coarsen/refine the mesh)",
                    cfd.iterations
                ));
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
    if let Some((lo, hi, avg)) = parse_y_plus(log) {
        r.extra.insert("y_plus_min".into(), lo);
        r.extra.insert("y_plus_max".into(), hi);
        r.extra.insert("y_plus_avg".into(), avg);
        let verdict = if avg > 300.0 {
            "far too coarse for wall functions at the wall (first cell too thick); refine the surface mesh or add a boundary layer mesh outside AVIDES"
        } else if avg < 30.0 {
            "in the viscous sublayer range, where wall functions are not valid"
        } else {
            "inside the usual 30 to 300 wall-function range"
        };
        r.notes.push(format!(
            "wall y+ on the wing: min {lo:.1}, max {hi:.1}, average {avg:.1}, {verdict}. The Gmsh mesh has no prism layers, so y+ is whatever the tetrahedra give"
        ));
    }
    let mach_n = mach(m, cfd);
    if mach_n > MACH_LIMIT {
        r.notes.push(format!(
            "Mach {mach_n:.2} is above {MACH_LIMIT}: simpleFoam is incompressible, so compressibility effects are missing; use SU2 for this speed"
        ));
    }
    let ver = parse_version(log).map_or(String::new(), |v| format!(" OpenFOAM version {v}."));
    r.notes.push(format!(
        "SCREENING ONLY: steady RANS (simpleFoam, k-omega SST, wall functions), half wing with symmetry plane, Mach {mach_n:.3}, incompressible. The Gmsh tetrahedral mesh has NO boundary layer (no prism layers, first-cell height not set for a target y+), so skin friction and separation are only roughly resolved; check y+ and mesh convergence before using the polar. No fuselage, tail or nacelles.{ver}"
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
