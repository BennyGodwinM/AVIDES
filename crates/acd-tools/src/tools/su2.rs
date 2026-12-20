//! SU2 (Stanford University Unstructured, LGPL): open-source CFD suite, run as an external
//! program only (no SU2 code is copied or linked).
//!
//! Pipeline: the sizing result becomes a half-wing (tapered, swept, NACA 00xx section, symmetry
//! plane at y = 0) built and meshed by **Gmsh** (`wing.geo`, tetrahedra, `wing.su2`); one
//! `SU2_CFD` Euler run per angle of attack of the polar sweep (`wing_aXX.cfg`); the last row of
//! each `history_aXX.csv` gives CL, CD and CMy; a polar CD = CD0 + k CL^2 is fitted, optionally
//! with an estimated skin-friction drag added (Euler has no boundary layer).
//!
//! Verification level: Partial. The configuration options follow the SU2 v8 option names and
//! the history columns follow its CSV output, but this build could not run a real `SU2_CFD`
//! (not installable in the build container); the Gmsh half was run for real. Tests use a fake
//! solver that writes a history file in SU2's format.

use crate::error::ToolError;
use crate::model::isa_density;
use crate::model::LoftRing;
use crate::result::ToolResult;
use crate::settings::CfdOptions;
use crate::tool::{Deck, Program, Step, Tool, Verification};
use crate::{AircraftModel, ToolConfig, ToolId};
use std::fmt::Write;
use std::path::Path;

pub struct Su2;
pub const GEO: &str = "wing.geo";
pub const MESH: &str = "wing.su2";

/// Gas constant of air (J/kg/K) and ratio of specific heats.
pub const R_AIR: f64 = 287.052_87;
pub const GAMMA: f64 = 1.4;

impl Tool for Su2 {
    fn id(&self) -> ToolId {
        ToolId::Su2
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["SU2_CFD", "su2_cfd"]
    }
    fn verification(&self) -> Verification {
        Verification::Partial
    }

    fn build_deck(&self, m: &AircraftModel, cfg: &ToolConfig) -> Result<Deck, ToolError> {
        // The shared build_deck signature carries only the per-tool config; the polar options
        // come from `CfdOptions` through `build_deck_with`.
        self.build_deck_with(m, cfg, &CfdOptions::default())
    }

    fn parse_results(
        &self,
        dir: &Path,
        _log: &[String],
        m: &AircraftModel,
    ) -> Result<ToolResult, ToolError> {
        parse_polar(dir, m, &CfdOptions::default())
    }

    fn build_deck_with(
        &self,
        m: &AircraftModel,
        cfg: &ToolConfig,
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
                "su2".into(),
                "-v".into(),
                "2".into(),
            ],
            stdin: None,
        }];
        let _ = cfg;
        for &a in &cfd.alphas_deg {
            let tag = alpha_tag(a);
            let name = format!("wing_{tag}.cfg");
            files.push((name.clone(), su2_config(m, cfd, a, &tag)));
            steps.push(Step {
                label: format!("SU2_CFD (alpha {a} deg)"),
                program: Program::Main,
                args: vec![name],
                stdin: None,
            });
        }
        Ok(Deck { files, steps })
    }

    fn parse_results_with(
        &self,
        dir: &Path,
        _log: &[String],
        m: &AircraftModel,
        cfd: &CfdOptions,
    ) -> Result<ToolResult, ToolError> {
        parse_polar(dir, m, cfd)
    }
}

/// File-name-safe angle label: 2.5 -> "a2p5", -1 -> "am1p0".
pub fn alpha_tag(a: f64) -> String {
    let s = format!("{:.2}", a.abs()).replace('.', "p");
    if a < 0.0 {
        format!("am{s}")
    } else {
        format!("a{s}")
    }
}

/// ISA temperature (K) up to 20 km.
pub fn isa_temperature(h: f64) -> f64 {
    let h = h.clamp(0.0, 20_000.0);
    if h <= 11_000.0 {
        288.15 - 0.0065 * h
    } else {
        216.65
    }
}

/// Freestream Mach number: the option, or speed over the ISA speed of sound.
pub fn mach(m: &AircraftModel, cfd: &CfdOptions) -> f64 {
    if cfd.mach > 0.0 {
        cfd.mach
    } else {
        m.speed_ms / (GAMMA * R_AIR * isa_temperature(m.altitude_m)).sqrt()
    }
}

/// NACA 00tt half thickness at chord fraction x, closed trailing edge.
pub fn naca_half_thickness(t: f64, x: f64) -> f64 {
    5.0 * t
        * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
            - 0.1036 * x.powi(4))
}

/// Gmsh (OpenCASCADE) script: half wing lofted between root and tip sections inside a box,
/// with the symmetry plane at y = 0, and three physical surfaces: wing, symmetry, farfield.
pub fn geo_script(m: &AircraftModel, cfd: &CfdOptions) -> String {
    const NP: usize = 28;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "// {} - half wing for SU2, generated by acd-tools",
        m.name
    );
    let _ = writeln!(s, "SetFactory(\"OpenCASCADE\");");
    let half = m.span / 2.0;
    let tan_le = m.sweep_le_deg.to_radians().tan();
    let mut tag = 1usize;
    let mut wires = 0usize;
    if let Some(l) = &m.wing_loft {
        // The builder's sections: twist, camber, real airfoils and every planform kink.
        for ring in &l.half {
            wires += 1;
            ring_wire(&mut s, &mut tag, ring, wires);
        }
    } else {
        for (w, (y, chord)) in [(0.0, m.root_chord), (half, m.tip_chord)]
            .into_iter()
            .enumerate()
        {
            let xle = y * tan_le;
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
            wires = w + 1;
            ring_wire(&mut s, &mut tag, &LoftRing { upper, lower }, wires);
        }
    }
    let list: Vec<String> = (1..=wires).map(|i| i.to_string()).collect();
    let _ = writeln!(
        s,
        "{}ThruSections(1) = {{{}}};",
        if wires > 2 { "Ruled " } else { "" },
        list.join(", ")
    );
    let mac = m.mac;
    let far = cfd.farfield_chords * mac;
    let x0 = -far;
    let (half, wx1_loft, wz_loft) = match &m.wing_loft {
        Some(l) => {
            let (y, x, z) = l.bounds();
            (y, x, z)
        }
        None => (
            half,
            m.root_chord + half * tan_le.abs(),
            m.thickness_ratio * m.root_chord,
        ),
    };
    let x1 = wx1_loft + far;
    let y1 = half + far;
    let _ = writeln!(
        s,
        "Box(2) = {{{x0:.4}, 0, {:.4}, {:.4}, {y1:.4}, {:.4}}};",
        -far,
        x1 - x0,
        2.0 * far
    );
    let _ = writeln!(
        s,
        "BooleanDifference(3) = {{ Volume{{2}}; Delete; }}{{ Volume{{1}}; Delete; }};"
    );
    let _ = writeln!(s, "e = 0.01;");
    // Entities fully inside a bounding box are selected: wing first, then the five far faces,
    // then the symmetry plane (the only remaining face lying in y = 0).
    let wx1 = wx1_loft;
    let wz = wz_loft;
    let _ = writeln!(
        s,
        "wing[] = Surface In BoundingBox{{-e, -e, {:.4}, {:.4}, {:.4}, {:.4}}};",
        -wz - e_pad(),
        wx1 + e_pad(),
        half + e_pad(),
        wz + e_pad()
    );
    let _ = writeln!(
        s,
        "xlo[] = Surface In BoundingBox{{{:.4}, -e, {:.4}, {:.4}, {y1:.4}+e, {far:.4}+e}};",
        x0 - 0.01,
        -far - 0.01,
        x0 + 0.01
    );
    let _ = writeln!(
        s,
        "xhi[] = Surface In BoundingBox{{{:.4}, -e, {:.4}, {:.4}, {y1:.4}+e, {far:.4}+e}};",
        x1 - 0.01,
        -far - 0.01,
        x1 + 0.01
    );
    let _ = writeln!(
        s,
        "yhi[] = Surface In BoundingBox{{{:.4}, {:.4}, {:.4}, {:.4}, {:.4}, {far:.4}+e}};",
        x0 - 0.01,
        y1 - 0.01,
        -far - 0.01,
        x1 + 0.01,
        y1 + 0.01
    );
    let _ = writeln!(
        s,
        "zlo[] = Surface In BoundingBox{{{:.4}, -e, {:.4}, {:.4}, {y1:.4}+e, {:.4}}};",
        x0 - 0.01,
        -far - 0.01,
        x1 + 0.01,
        -far + 0.01
    );
    let _ = writeln!(
        s,
        "zhi[] = Surface In BoundingBox{{{:.4}, -e, {:.4}, {:.4}, {y1:.4}+e, {:.4}}};",
        x0 - 0.01,
        far - 0.01,
        x1 + 0.01,
        far + 0.01
    );
    let _ = writeln!(
        s,
        "sym[] = Surface In BoundingBox{{{:.4}, -e, {:.4}, {:.4}, e, {far:.4}+e}};",
        x0 - 0.01,
        -far - 0.01,
        x1 + 0.01
    );
    let _ = writeln!(s, "far[] = {{xlo[], xhi[], yhi[], zlo[], zhi[]}};");
    let _ = writeln!(s, "Physical Surface(\"wing\") = {{wing[]}};");
    let _ = writeln!(s, "Physical Surface(\"symmetry\") = {{sym[]}};");
    let _ = writeln!(s, "Physical Surface(\"farfield\") = {{far[]}};");
    let _ = writeln!(s, "Physical Volume(\"fluid\") = {{3}};");
    // A thin builder wing has a sharper leading edge than the NACA 00xx trapezoid, so its cells
    // shrink in proportion to its thickness ratio (12 % and thicker keep the standard size, never below 55 %);
    // the Euler solution is otherwise too coarse at the leading edge and the polar fails its checks.
    let thin = if m.wing_loft.is_some() {
        (m.thickness_ratio / 0.12).clamp(0.55, 1.0)
    } else {
        1.0
    };
    let h_wing = mac / cfd.chord_elements as f64 * thin;
    let _ = writeln!(s, "Field[1] = Distance;");
    let _ = writeln!(s, "Field[1].SurfacesList = {{wing[]}};");
    let _ = writeln!(s, "Field[1].Sampling = 100;");
    let _ = writeln!(s, "Field[2] = Threshold;");
    let _ = writeln!(s, "Field[2].InField = 1;");
    let _ = writeln!(s, "Field[2].SizeMin = {h_wing:.6};");
    let _ = writeln!(s, "Field[2].SizeMax = {:.6};", far / 3.0);
    let _ = writeln!(s, "Field[2].DistMin = {:.6};", 0.25 * mac);
    let _ = writeln!(s, "Field[2].DistMax = {:.6};", far);
    let _ = writeln!(s, "Background Field = 2;");
    let _ = writeln!(s, "Mesh.MeshSizeFromPoints = 0;");
    let _ = writeln!(s, "Mesh.MeshSizeFromCurvature = 0;");
    let _ = writeln!(s, "Mesh.MeshSizeExtendFromBoundary = 0;");
    let _ = writeln!(s, "Mesh.Algorithm3D = 10;");
    let _ = writeln!(s, "Mesh.Optimize = 1;");
    s
}

/// Points and splines of one section (upper side trailing edge to leading edge, lower side back
/// to the trailing edge, closed there), then the wire `wire` through both splines.
pub(crate) fn ring_wire(s: &mut String, tag: &mut usize, ring: &LoftRing, wire: usize) {
    let mut put = |s: &mut String, p: [f64; 3]| {
        let _ = writeln!(
            s,
            "Point({}) = {{{:.6}, {:.6}, {:.6}, 1}};",
            *tag, p[0], p[1], p[2]
        );
        *tag += 1;
        *tag - 1
    };
    let upper: Vec<usize> = ring.upper.iter().map(|p| put(s, *p)).collect();
    let mut lower = vec![*upper.last().unwrap()];
    let n = ring.lower.len();
    for (i, p) in ring.lower.iter().enumerate().skip(1) {
        // The closed trailing edge shares the first upper point.
        lower.push(if i + 1 == n { upper[0] } else { put(s, *p) });
    }
    let list = |v: &[usize]| {
        v.iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let _ = writeln!(s, "Spline({}) = {{{}}};", *tag, list(&upper));
    let _ = writeln!(s, "Spline({}) = {{{}}};", *tag + 1, list(&lower));
    let _ = writeln!(s, "Wire({wire}) = {{{}, {}}};", *tag, *tag + 1);
    *tag += 2;
}

fn e_pad() -> f64 {
    0.01
}

/// One SU2 configuration file (Euler, half model with symmetry plane).
pub fn su2_config(m: &AircraftModel, cfd: &CfdOptions, alpha_deg: f64, tag: &str) -> String {
    let t = isa_temperature(m.altitude_m);
    let p = isa_density(m.altitude_m) * R_AIR * t;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "% {} - SU2 Euler run at alpha = {alpha_deg} deg (acd-tools)",
        m.name
    );
    let _ = writeln!(s, "SOLVER= EULER");
    let _ = writeln!(s, "MATH_PROBLEM= DIRECT");
    let _ = writeln!(s, "MACH_NUMBER= {:.6}", mach(m, cfd));
    let _ = writeln!(s, "AOA= {alpha_deg}");
    let _ = writeln!(s, "SIDESLIP_ANGLE= 0.0");
    let _ = writeln!(s, "FREESTREAM_OPTION= TEMPERATURE_FS");
    let _ = writeln!(s, "FREESTREAM_TEMPERATURE= {t:.4}");
    let _ = writeln!(s, "FREESTREAM_PRESSURE= {p:.4}");
    let _ = writeln!(s, "REF_ORIGIN_MOMENT_X= {:.6}", m.cg_x);
    let _ = writeln!(s, "REF_ORIGIN_MOMENT_Y= 0.0");
    let _ = writeln!(s, "REF_ORIGIN_MOMENT_Z= 0.0");
    let _ = writeln!(s, "REF_LENGTH= {:.6}", m.mac);
    // The model is a half wing on a symmetry plane: coefficients use half the wing area.
    let _ = writeln!(s, "REF_AREA= {:.6}", m.area / 2.0);
    let _ = writeln!(s, "MESH_FILENAME= {MESH}");
    let _ = writeln!(s, "MESH_FORMAT= SU2");
    let _ = writeln!(s, "MARKER_EULER= ( wing )");
    let _ = writeln!(s, "MARKER_SYM= ( symmetry )");
    let _ = writeln!(s, "MARKER_FAR= ( farfield )");
    let _ = writeln!(s, "MARKER_PLOTTING= ( wing )");
    let _ = writeln!(s, "MARKER_MONITORING= ( wing )");
    let _ = writeln!(s, "NUM_METHOD_GRAD= WEIGHTED_LEAST_SQUARES");
    let _ = writeln!(s, "CFL_NUMBER= 5.0");
    let _ = writeln!(s, "CFL_ADAPT= YES");
    let _ = writeln!(s, "CFL_ADAPT_PARAM= ( 0.5, 1.2, 1.0, 25.0 )");
    let _ = writeln!(s, "LINEAR_SOLVER= FGMRES");
    let _ = writeln!(s, "LINEAR_SOLVER_PREC= ILU");
    let _ = writeln!(s, "LINEAR_SOLVER_ERROR= 1E-6");
    let _ = writeln!(s, "LINEAR_SOLVER_ITER= 10");
    let _ = writeln!(s, "CONV_NUM_METHOD_FLOW= ROE");
    let _ = writeln!(s, "MUSCL_FLOW= YES");
    let _ = writeln!(s, "SLOPE_LIMITER_FLOW= VENKATAKRISHNAN");
    let _ = writeln!(s, "TIME_DISCRE_FLOW= EULER_IMPLICIT");
    let _ = writeln!(s, "ITER= {}", cfd.iterations);
    let _ = writeln!(s, "CONV_FIELD= RMS_DENSITY");
    let _ = writeln!(s, "CONV_RESIDUAL_MINVAL= -7");
    let _ = writeln!(s, "CONV_STARTITER= 10");
    let _ = writeln!(s, "SCREEN_OUTPUT= (INNER_ITER, RMS_DENSITY, LIFT, DRAG)");
    let _ = writeln!(s, "HISTORY_OUTPUT= (ITER, RMS_RES, AERO_COEFF)");
    let _ = writeln!(s, "OUTPUT_FILES= (RESTART, SURFACE_CSV)");
    let _ = writeln!(s, "TABULAR_FORMAT= CSV");
    let _ = writeln!(s, "CONV_FILENAME= history_{tag}");
    let _ = writeln!(s, "SOLUTION_FILENAME= solution_{tag}");
    let _ = writeln!(s, "RESTART_FILENAME= restart_{tag}");
    let _ = writeln!(s, "SURFACE_FILENAME= surface_{tag}");
    let _ = writeln!(s, "OUTPUT_WRT_FREQ= 1000");
    s
}

/// Last data row of an SU2 history CSV as (header name -> value). Header names have their
/// quotes and surrounding spaces removed.
pub fn read_history_last(text: &str) -> Option<std::collections::BTreeMap<String, f64>> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header: Vec<String> = lines
        .next()?
        .split(',')
        .map(|h| h.trim().trim_matches('"').trim().to_string())
        .collect();
    let mut last = None;
    for l in lines {
        let vals: Vec<Option<f64>> = l
            .split(',')
            .map(|v| v.trim().trim_matches('"').trim().parse::<f64>().ok())
            .collect();
        if vals.len() == header.len() {
            last = Some(vals);
        }
    }
    let vals = last?;
    Some(
        header
            .into_iter()
            .zip(vals)
            .filter_map(|(h, v)| v.map(|v| (h, v)))
            .collect(),
    )
}

/// One converged polar point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolarPoint {
    pub alpha_deg: f64,
    pub cl: f64,
    pub cd: f64,
    pub cmy: Option<f64>,
}

/// Fit CD = cd0 + k (CL - cl0)^2 and CL = cl0 + a (alpha - alpha0): returns
/// (cd0, k, cl_alpha_per_deg, cl_at_alpha0). With two points the polar is taken symmetric
/// about CL = 0; one point gives only the lift and drag values.
pub fn fit_polar(pts: &[PolarPoint]) -> Option<(f64, f64, f64, f64)> {
    match pts.len() {
        0 | 1 => None,
        2 => {
            let (a, b) = (pts[0], pts[1]);
            let dcl = b.cl - a.cl;
            let dc2 = b.cl * b.cl - a.cl * a.cl;
            if dcl.abs() < 1e-9 || dc2.abs() < 1e-12 {
                return None;
            }
            let k = (b.cd - a.cd) / dc2;
            let cla = dcl / (b.alpha_deg - a.alpha_deg);
            Some((a.cd - k * a.cl * a.cl, k, cla, a.cl - cla * a.alpha_deg))
        }
        n => {
            // CL linear in alpha
            let nf = n as f64;
            let (sa, sl): (f64, f64) = pts
                .iter()
                .fold((0.0, 0.0), |s, p| (s.0 + p.alpha_deg, s.1 + p.cl));
            let saa: f64 = pts.iter().map(|p| p.alpha_deg * p.alpha_deg).sum();
            let sal: f64 = pts.iter().map(|p| p.alpha_deg * p.cl).sum();
            let den = nf * saa - sa * sa;
            if den.abs() < 1e-12 {
                return None;
            }
            let cla = (nf * sal - sa * sl) / den;
            let cl0 = (sl - cla * sa) / nf;
            // CD quadratic in CL by normal equations (3x3)
            let m = |f: &dyn Fn(&PolarPoint) -> f64| pts.iter().map(f).sum::<f64>();
            let s0 = nf;
            let s1 = m(&|p| p.cl);
            let s2 = m(&|p| p.cl.powi(2));
            let s3 = m(&|p| p.cl.powi(3));
            let s4 = m(&|p| p.cl.powi(4));
            let t0 = m(&|p| p.cd);
            let t1 = m(&|p| p.cd * p.cl);
            let t2 = m(&|p| p.cd * p.cl * p.cl);
            let sol = solve3([[s0, s1, s2], [s1, s2, s3], [s2, s3, s4]], [t0, t1, t2])?;
            let (a0, a1, a2) = (sol[0], sol[1], sol[2]);
            if a2 <= 0.0 {
                return None;
            }
            let cd0 = a0 - a1 * a1 / (4.0 * a2);
            Some((cd0, a2, cla, cl0))
        }
    }
}

fn solve3(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    for c in 0..3 {
        let piv = (c..3).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[piv][c].abs() < 1e-14 {
            return None;
        }
        a.swap(c, piv);
        b.swap(c, piv);
        for r in c + 1..3 {
            let f = a[r][c] / a[c][c];
            let pivot_row = a[c];
            for (k, v) in pivot_row.iter().enumerate().skip(c) {
                a[r][k] -= f * v;
            }
            b[r] -= f * b[c];
        }
    }
    let mut x = [0.0; 3];
    for r in (0..3).rev() {
        let mut v = b[r];
        for k in r + 1..3 {
            v -= a[r][k] * x[k];
        }
        x[r] = v / a[r][r];
    }
    Some(x)
}

/// Flat-plate skin friction with Raymer's wing form factor, as a CD0 contribution (wing only).
pub fn friction_cd0(m: &AircraftModel, mach: f64) -> f64 {
    let t = isa_temperature(m.altitude_m);
    let rho = isa_density(m.altitude_m);
    let v = mach * (GAMMA * R_AIR * t).sqrt();
    // Sutherland viscosity
    let mu = 1.458e-6 * t.powf(1.5) / (t + 110.4);
    let re = (rho * v * m.mac / mu).max(1.0e4);
    let cf = 0.455 / (re.log10().powf(2.58) * (1.0 + 0.144 * mach * mach).powf(0.65));
    let tc = m.thickness_ratio;
    let cos_m = m.sweep_le_deg.to_radians().cos();
    let ff = (1.0 + 0.6 / 0.3 * tc + 100.0 * tc.powi(4))
        * (1.34 * mach.max(0.05).powf(0.18) * cos_m.powf(0.28));
    let swet_ratio = 2.0 * (1.0 + 0.2 * tc);
    cf * ff * swet_ratio
}

/// Whole-aircraft zero-lift drag from the component buildup (Raymer ch. 12, `acd_core::aero_buildup`):
/// wing, horizontal and vertical tail from the model, a fuselage sized from the tail arm
/// (length = tail arm / 0.6, fineness 7, wetted area 0.75 pi D L), 5 % leakage and protuberance
/// and 5 % miscellaneous drag. Returns (total CD0, wing-only CD0, rest).
pub fn whole_aircraft_cd0(m: &AircraftModel, mach: f64) -> (f64, f64, f64) {
    use acd_core::aero_buildup::{wing_wetted_area, DragBuildup, DragComponent, Shape};
    let lifting = |tc: f64| Shape::Lifting {
        tc,
        xc_max: 0.3,
        sweep_max_t_deg: m.sweep_le_deg,
    };
    let chord = |area: f64, ar: f64| (area / ar.max(1.0)).sqrt();
    let mut comps = vec![DragComponent {
        name: "wing".into(),
        shape: lifting(m.thickness_ratio),
        s_wet: wing_wetted_area(m.area, m.thickness_ratio, m.taper, 1.0),
        length: m.mac,
        q: 1.0,
        laminar: 0.0,
    }];
    let mut push_tail = |name: &str, area: f64, ar: f64| {
        if area > 0.0 {
            comps.push(DragComponent {
                name: name.into(),
                shape: lifting(0.09),
                s_wet: 2.0 * area * 1.02,
                length: chord(area, ar),
                q: 1.04,
                laminar: 0.0,
            });
        }
    };
    push_tail("htail", m.htail_area, m.htail_aspect_ratio);
    push_tail("vtail", m.vtail_area, m.vtail_aspect_ratio);
    if m.tail_arm > 0.0 {
        let l = m.tail_arm / 0.6;
        let d = l / 7.0;
        comps.push(DragComponent {
            name: "fuselage".into(),
            shape: Shape::Fuselage {
                fineness: 7.0,
                legacy_form_factor: false,
            },
            s_wet: 0.75 * std::f64::consts::PI * d * l,
            length: l,
            q: 1.0,
            laminar: 0.0,
        });
    }
    let mut b = DragBuildup {
        components: comps,
        misc_d_over_q: 0.0,
        leakage_fraction: 0.05,
        roughness: None,
    };
    let sum: f64 = b
        .parasite(m.area, mach, m.altitude_m, 0.0)
        .components
        .iter()
        .map(|c| c.cd0)
        .sum();
    b.misc_d_over_q = 0.05 * sum * m.area;
    let total = b.parasite(m.area, mach, m.altitude_m, 0.0).cd0;
    let wing = friction_cd0(m, mach);
    (total, wing, total - wing)
}

/// Helmbold / DATCOM lift-curve slope (per degree) of a finite wing, as in Raymer, Aircraft
/// Design: A Conceptual Approach, eq. 12.6, with section efficiency 0.95. `sweep_deg` is the
/// sweep of the maximum-thickness line (the leading-edge sweep is used here as an approximation).
pub fn helmbold_cl_alpha_per_deg(aspect_ratio: f64, mach: f64, sweep_deg: f64) -> f64 {
    let eta = 0.95;
    let beta2 = 1.0 - mach * mach;
    let tan2 = sweep_deg.to_radians().tan().powi(2);
    let a = 2.0 * std::f64::consts::PI * aspect_ratio
        / (2.0
            + (4.0 + aspect_ratio * aspect_ratio * (1.0 + tan2 / beta2) * beta2 / (eta * eta))
                .sqrt());
    a * std::f64::consts::PI / 180.0
}

/// Oswald efficiency from a spanwise lift distribution (Glauert Fourier series, Trefftz-plane
/// equivalent): `lprime[i]` is the lift per unit span at `y[i]` (root 0 to tip `half_span`) of
/// a symmetric wing. Fits Gamma = sum A_n sin(n phi), n odd, with y = half_span cos(phi), and
/// returns e = 1 / (1 + sum n (A_n/A_1)^2) (Anderson, Fundamentals of Aerodynamics, ch. 5).
pub fn fourier_efficiency(y: &[f64], lprime: &[f64], half_span: f64) -> Option<f64> {
    const K: usize = 5;
    if y.len() < 2 * K || y.len() != lprime.len() || half_span <= 0.0 {
        return None;
    }
    let ns: Vec<f64> = (0..K).map(|i| (2 * i + 1) as f64).collect();
    let phis: Vec<f64> = y
        .iter()
        .map(|&v| (v / half_span).clamp(-1.0, 1.0).acos())
        .collect();
    // normal equations
    let mut a = [[0.0f64; K + 1]; K];
    for (i, &ph) in phis.iter().enumerate() {
        let row: Vec<f64> = ns.iter().map(|&n| (n * ph).sin()).collect();
        for r in 0..K {
            for c in 0..K {
                a[r][c] += row[r] * row[c];
            }
            a[r][K] += row[r] * lprime[i];
        }
    }
    for c in 0..K {
        let piv = (c..K).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        a.swap(c, piv);
        if a[c][c].abs() < 1e-12 {
            return None;
        }
        for r in 0..K {
            if r != c {
                let f = a[r][c] / a[c][c];
                let pivot_row = a[c];
                for (dst, src) in a[r][c..].iter_mut().zip(&pivot_row[c..]) {
                    *dst -= f * src;
                }
            }
        }
    }
    let coef: Vec<f64> = (0..K).map(|i| a[i][K] / a[i][i]).collect();
    if !coef[0].is_finite() || coef[0].abs() < 1e-12 {
        return None;
    }
    let delta: f64 = (1..K)
        .map(|i| ns[i] * (coef[i] / coef[0]).powi(2))
        .sum::<f64>();
    Some(1.0 / (1.0 + delta))
}

/// Lift per unit span of the solved half wing, from the SU2 mesh (`wing.su2`), the surface
/// pressures (`surface_<tag>.csv`) and the freestream pressure of the deck. Returns bin centres,
/// lift per span and the total half-wing lift (N).
pub fn surface_span_loading(
    dir: &Path,
    tag: &str,
    alpha_deg: f64,
    half_span: f64,
    nbins: usize,
) -> Option<(Vec<f64>, Vec<f64>, f64)> {
    let cfg = std::fs::read_to_string(dir.join(format!("wing_{tag}.cfg"))).ok()?;
    let p_inf: f64 = cfg
        .lines()
        .find_map(|l| l.strip_prefix("FREESTREAM_PRESSURE="))?
        .trim()
        .parse()
        .ok()?;
    let mesh = std::fs::read_to_string(dir.join("wing.su2")).ok()?;
    let mut lines = mesh.lines();
    let mut pts: Vec<[f64; 3]> = vec![];
    let mut tris: Vec<[usize; 3]> = vec![];
    while let Some(l) = lines.next() {
        if let Some(rest) = l.strip_prefix("NPOIN=") {
            let n: usize = rest.split_whitespace().next()?.parse().ok()?;
            for _ in 0..n {
                let v: Vec<f64> = lines
                    .next()?
                    .split_whitespace()
                    .take(3)
                    .filter_map(|t| t.parse().ok())
                    .collect();
                pts.push([*v.first()?, *v.get(1)?, *v.get(2)?]);
            }
        } else if l.trim() == "MARKER_TAG= wing" {
            let n: usize = lines
                .next()?
                .strip_prefix("MARKER_ELEMS=")?
                .trim()
                .parse()
                .ok()?;
            for _ in 0..n {
                let v: Vec<usize> = lines
                    .next()?
                    .split_whitespace()
                    .skip(1)
                    .take(3)
                    .filter_map(|t| t.parse().ok())
                    .collect();
                if v.len() == 3 {
                    tris.push([v[0], v[1], v[2]]);
                }
            }
        }
    }
    let surf = std::fs::read_to_string(dir.join(format!("surface_{tag}.csv"))).ok()?;
    let mut sl = surf.lines();
    let head: Vec<String> = sl
        .next()?
        .split(',')
        .map(|t| t.trim().trim_matches('"').to_string())
        .collect();
    let col = |n: &str| head.iter().position(|h| h == n);
    let ic = col("PointID")?;
    // Some SU2 builds (the Windows release) write only the conservative variables to the surface file;
    // the pressure is then recovered from them with the ideal-gas relation of the Euler solver.
    let direct = col("Pressure");
    let cons = (|| {
        Some((
            col("Density")?,
            [col("Momentum_x")?, col("Momentum_y")?, col("Momentum_z")?],
            col("Energy")?,
        ))
    })();
    if direct.is_none() && cons.is_none() {
        return None;
    }
    let mut press = vec![f64::NAN; pts.len()];
    for l in sl {
        let v: Vec<&str> = l.split(',').collect();
        let num = |i: usize| v.get(i).and_then(|t| t.trim().parse::<f64>().ok());
        let pr = match (direct, &cons) {
            (Some(ip), _) => num(ip),
            (None, Some((ir, im, ie))) => (|| {
                let rho = num(*ir)?;
                let m2: f64 = im
                    .iter()
                    .map(|&i| num(i).map(|x| x * x))
                    .sum::<Option<f64>>()?;
                Some(0.4 * (num(*ie)? - 0.5 * m2 / rho))
            })(),
            _ => None,
        };
        if let (Some(id), Some(pr)) = (v.get(ic).and_then(|t| t.trim().parse::<usize>().ok()), pr) {
            if id < press.len() {
                press[id] = pr;
            }
        }
    }
    let (sa, ca) = alpha_deg.to_radians().sin_cos();
    let dy = half_span / nbins as f64;
    let mut f = vec![0.0; nbins];
    for t in &tris {
        let (a, b, c) = (pts.get(t[0])?, pts.get(t[1])?, pts.get(t[2])?);
        let p = (press[t[0]] + press[t[1]] + press[t[2]]) / 3.0;
        if !p.is_finite() {
            continue;
        }
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let mut n = [
            0.5 * (u[1] * w[2] - u[2] * w[1]),
            0.5 * (u[2] * w[0] - u[0] * w[2]),
            0.5 * (u[0] * w[1] - u[1] * w[0]),
        ];
        let cz = (a[2] + b[2] + c[2]) / 3.0;
        // outward normal of a section that straddles z = 0: away from the chord plane
        if cz.abs() < 1e-9 {
            continue;
        }
        if n[2] * cz < 0.0 {
            n = [-n[0], -n[1], -n[2]];
        }
        let cy = (a[1] + b[1] + c[1]) / 3.0;
        let bin = ((cy / dy) as usize).min(nbins - 1);
        let (fx, fz) = (-(p - p_inf) * n[0], -(p - p_inf) * n[2]);
        f[bin] += fz * ca - fx * sa;
    }
    let y: Vec<f64> = (0..nbins).map(|i| (i as f64 + 0.5) * dy).collect();
    let lp: Vec<f64> = f.iter().map(|v| v / dy).collect();
    let total = f.iter().sum();
    Some((y, lp, total))
}

fn parse_polar(dir: &Path, m: &AircraftModel, cfd: &CfdOptions) -> Result<ToolResult, ToolError> {
    let mut r = ToolResult::new(ToolId::Su2);
    let mut pts = vec![];
    for &a in &cfd.alphas_deg {
        let tag = alpha_tag(a);
        let path = dir.join(format!("history_{tag}.csv"));
        let text = std::fs::read_to_string(&path).map_err(|_| ToolError::Parse {
            tool: ToolId::Su2,
            msg: format!("missing {}; the solver wrote no history", path.display()),
        })?;
        let row = read_history_last(&text).ok_or_else(|| ToolError::Parse {
            tool: ToolId::Su2,
            msg: format!("no data rows in {}", path.display()),
        })?;
        let get = |k: &str| {
            row.iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(k))
                .map(|(_, v)| *v)
        };
        let (Some(cl), Some(cd)) = (get("CL"), get("CD")) else {
            return Err(ToolError::Parse {
                tool: ToolId::Su2,
                msg: format!("{} has no CL/CD columns", path.display()),
            });
        };
        if let Some(rms) = get("rms[Rho]") {
            r.extra.insert(format!("rms_rho_{tag}"), rms);
            if rms > -4.0 {
                r.notes.push(format!(
                    "alpha {a} deg: density residual only reached 10^{rms:.1}; the solution may be unconverged (raise iterations or refine the mesh)"
                ));
            }
        }
        pts.push(PolarPoint {
            alpha_deg: a,
            cl,
            cd,
            cmy: get("CMy"),
        });
    }
    for (i, p) in pts.iter().enumerate() {
        r.extra
            .insert(format!("cl_{}", alpha_tag(cfd.alphas_deg[i])), p.cl);
        r.extra
            .insert(format!("cd_{}", alpha_tag(cfd.alphas_deg[i])), p.cd);
    }
    // Headline CL/CD: the point with the largest alpha (the design lift is usually the top end).
    if let Some(last) = pts.last() {
        r.cl = Some(last.cl);
        r.cd = Some(last.cd);
        r.trim_alpha_deg = None;
    }
    let mach_n = mach(m, cfd);
    match fit_polar(&pts) {
        Some((cd0_p, k, cla, cl0)) => {
            r.extra.insert("cd0_pressure".into(), cd0_p);
            r.extra.insert("cl_alpha_per_deg".into(), cla);
            r.extra.insert("cl_at_alpha0".into(), cl0);
            let e = if cd0_p.is_finite() && k > 0.0 && m.aspect_ratio > 0.0 {
                let e = 1.0 / (std::f64::consts::PI * m.aspect_ratio * k);
                r.extra.insert("oswald_e".into(), e);
                Some(e)
            } else {
                None
            };
            let fr = if cfd.add_friction {
                friction_cd0(m, mach_n)
            } else {
                0.0
            };
            r.extra.insert("cd0_friction_estimate".into(), fr);
            // Hybrid polar (default): lift slope from the CFD, induced drag from the CFD span
            // loading, CD0 from the friction and form-factor buildup. Immune to the Euler nose
            // error that spoils surface-pressure drag on affordable meshes.
            if !cfd.euler_drag {
                let best = pts
                    .iter()
                    .filter(|p| p.cl > 0.05)
                    .max_by(|a, b| a.cl.total_cmp(&b.cl));
                let e_load = best.and_then(|p| {
                    let (y, lp, _) = surface_span_loading(
                        dir,
                        &alpha_tag(p.alpha_deg),
                        p.alpha_deg,
                        m.span / 2.0,
                        20,
                    )?;
                    fourier_efficiency(&y, &lp, m.span / 2.0)
                });
                match e_load {
                    Some(e_l) if (0.5..=1.05).contains(&e_l) && m.aspect_ratio > 0.0 => {
                        let k_h = 1.0 / (std::f64::consts::PI * m.aspect_ratio * e_l);
                        let (cd0_h, cd0_wing, cd0_rest) = whole_aircraft_cd0(m, mach_n);
                        r.extra.insert("k1_raw".into(), k);
                        r.extra.insert("cd0_raw".into(), cd0_p + fr);
                        r.extra.insert("oswald_e".into(), e_l);
                        r.extra.insert("k1".into(), k_h);
                        r.extra.insert("cd0".into(), cd0_h);
                        r.extra.insert("cd0_wing_only".into(), cd0_wing);
                        r.extra.insert("hybrid".into(), 1.0);
                        // The same under-resolved nose that spoils the Euler drag also costs
                        // lift (a real run gave -22 % against Helmbold), so the CFD slope is
                        // only kept when it is within 15 % of the textbook estimate.
                        let help =
                            helmbold_cl_alpha_per_deg(m.aspect_ratio, mach_n, m.sweep_le_deg);
                        r.extra.insert("cl_alpha_cfd_per_deg".into(), cla);
                        r.extra.insert("cl_alpha_helmbold_per_deg".into(), help);
                        if (cla / help - 1.0).abs() > 0.15 {
                            r.extra.insert("cl_alpha_per_deg".into(), help);
                            r.notes.push(format!(
                                "CFD lift slope {cla:.4} per deg differs from the Helmbold estimate {help:.4} by {:.0} %, so the Helmbold value is used (the CFD value is kept as cl_alpha_cfd_per_deg)",
                                (cla / help - 1.0) * 100.0
                            ));
                        }
                        r.notes.push(format!(
                            "HYBRID polar: induced drag k1 = {k_h:.4} (Oswald e = {e_l:.3}) from the Fourier fit of the CFD span loading, and CD0 = {cd0_h:.4} for the whole aircraft from the component buildup (wing {cd0_wing:.4} plus tails, a fuselage sized from the tail arm, leakage and miscellaneous {cd0_rest:.4}; no nacelles or stores, so compare it with your [aero] cd0). The Euler surface drag (cd0_raw, k1_raw) is kept for reference only because the nose is under-resolved on affordable meshes; set [tools.cfd] euler_drag = true to use it"
                        ));
                        return finish_polar(r, dir, m, mach_n);
                    }
                    Some(e_l) => r.notes.push(format!(
                        "span-loading efficiency e = {e_l:.2} is outside 0.5 to 1.05, so the hybrid polar was not built"
                    )),
                    None => r.notes.push(
                        "no usable span loading (need a positive lift point and the surface and mesh files), so the hybrid polar was not built".into(),
                    ),
                }
            }
            // A closed body in steady Euler flow has no drag at zero lift; a real run on a coarse
            // mesh showed that unresolved leading-edge cells lose total pressure ahead of the nose
            // and give negative drag (CD0 = -0.10, e = 0.15 for a light-aircraft wing). Such a
            // polar must never reach the sizing, so the usable `cd0` and `k1` keys are only
            // written when the fit passes basic physical checks.
            let mut why = vec![];
            if !cd0_p.is_finite() || cd0_p < -0.0005 {
                why.push(format!(
                    "the zero-lift pressure drag is negative ({cd0_p:.4}); an Euler solution cannot have thrust"
                ));
            }
            match e {
                Some(e) if (0.4..=1.3).contains(&e) => {}
                Some(e) => why.push(format!(
                    "the fitted Oswald efficiency e = {e:.2} is outside 0.4 to 1.3"
                )),
                None => why.push("the fitted k1 is not positive".into()),
            }
            if why.is_empty() {
                r.extra.insert("k1".into(), k);
                r.extra.insert("cd0".into(), cd0_p + fr);
                r.notes.push(
                    "CD0 = Euler pressure drag at zero lift (includes numerical dissipation) plus an estimated wing skin friction; k1 is the fitted induced-drag factor of the CFD polar".into(),
                );
            } else {
                r.extra.insert("k1_raw".into(), k);
                r.extra.insert("cd0_raw".into(), cd0_p + fr);
                r.extra.insert("polar_rejected".into(), 1.0);
                r.notes.push(format!(
                    "CFD polar NOT used: {}. The mesh is too coarse at the leading edge for an Euler drag (nose cells need to be about 0.2 % of the chord, which a desktop run cannot afford). The lift slope and the raw values are kept as cl_alpha_per_deg, cd0_raw and k1_raw, but no [aero_cfd] block is produced; keep the [aero_buildup] drag, or refine the mesh with [tools.cfd] chord_elements and check again",
                    why.join("; ")
                ));
            }
        }
        None => r.notes.push(
            "fewer than 2 usable angles of attack, so no polar was fitted; CL and CD are the last point".into(),
        ),
    }
    finish_polar(r, dir, m, mach_n)
}

fn finish_polar(
    mut r: ToolResult,
    dir: &Path,
    _m: &AircraftModel,
    mach_n: f64,
) -> Result<ToolResult, ToolError> {
    r.notes.push(format!(
        "Euler solution, half wing with symmetry plane, Mach {mach_n:.3}; no fuselage, tail or nacelles, and no boundary layer"
    ));
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "csv" || x == "su2") {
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
    fn alpha_tags() {
        assert_eq!(alpha_tag(2.0), "a2p00");
        assert_eq!(alpha_tag(-1.5), "am1p50");
    }

    #[test]
    fn history_last_row() {
        let t = "\"Inner_Iter\",  \"rms[Rho]\",  \"CL\",  \"CD\"\n0, -1.0, 0.1, 0.05\n1, -6.5, 0.31, 0.012\n";
        let r = read_history_last(t).unwrap();
        assert_eq!(r["CL"], 0.31);
        assert_eq!(r["rms[Rho]"], -6.5);
    }

    #[test]
    fn polar_fit_recovers_parabola() {
        let pts: Vec<PolarPoint> = [-2.0, 0.0, 2.0, 4.0, 6.0]
            .iter()
            .map(|&a| {
                let cl = 0.1 * a + 0.05;
                PolarPoint {
                    alpha_deg: a,
                    cl,
                    cd: 0.008 + 0.045 * cl * cl,
                    cmy: None,
                }
            })
            .collect();
        let (cd0, k, cla, cl0) = fit_polar(&pts).unwrap();
        assert!((cd0 - 0.008).abs() < 1e-9 && (k - 0.045).abs() < 1e-9);
        assert!((cla - 0.1).abs() < 1e-9 && (cl0 - 0.05).abs() < 1e-9);
    }

    #[test]
    fn deck_has_mesh_then_one_run_per_angle() {
        let m = crate::model::tests::sample();
        let d = Su2.build_deck(&m, &ToolConfig::default()).unwrap();
        assert_eq!(d.steps.len(), 1 + 3);
        assert!(!d.first_incomplete());
        assert!(d
            .files
            .iter()
            .any(|(n, t)| n == GEO && t.contains("ThruSections")));
        let cfg = &d.files.iter().find(|(n, _)| n.ends_with(".cfg")).unwrap().1;
        assert!(cfg.contains("MARKER_EULER= ( wing )") && cfg.contains("REF_AREA= 8.0"));
    }

    /// Writes SU2-style history files for the three default-ish angles and returns the parse.
    fn parse_with(points: &[(f64, f64, f64)]) -> ToolResult {
        let dir = std::env::temp_dir().join(format!(
            "acd-su2-gate-{}-{}",
            std::process::id(),
            points[0].2.to_bits()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let cfd = CfdOptions {
            alphas_deg: points.iter().map(|p| p.0).collect(),
            ..Default::default()
        };
        for (a, cl, cd) in points {
            let csv = format!(
                "\"Inner_Iter\",\"rms[Rho]\",\"CL\",\"CD\"\n0,-1.0,0.0,0.0\n1,-6.5,{cl},{cd}\n"
            );
            std::fs::write(dir.join(format!("history_{}.csv", alpha_tag(*a))), csv).unwrap();
        }
        let m = crate::model::tests::sample();
        let r = parse_polar(&dir, &m, &cfd).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        r
    }

    #[test]
    fn negative_euler_drag_polar_is_rejected() {
        // Values from the first real SU2 8.1 run of the light-aircraft wing on a coarse mesh:
        // CD0 = -0.108 and k1 = 0.27, i.e. spurious thrust from the unresolved nose.
        let r = parse_with(&[
            (0.0, -0.012029, -0.107967),
            (2.0, 0.115524, -0.103886),
            (4.0, 0.247552, -0.090462),
        ]);
        assert_eq!(r.extra.get("polar_rejected"), Some(&1.0));
        assert!(!r.extra.contains_key("cd0") && !r.extra.contains_key("k1"));
        assert!(r.extra.contains_key("cl_alpha_per_deg") && r.extra.contains_key("cd0_raw"));
        assert!(r.notes.iter().any(|n| n.contains("NOT used")));
    }

    #[test]
    fn plausible_polar_is_accepted() {
        let m = crate::model::tests::sample();
        let k = 1.0 / (std::f64::consts::PI * m.aspect_ratio * 0.85);
        let pts: Vec<(f64, f64, f64)> = [0.0, 2.0, 4.0]
            .iter()
            .map(|&a| {
                let cl = 0.09 * a;
                (a, cl, 0.002 + k * cl * cl)
            })
            .collect();
        let r = parse_with(&pts);
        assert!(!r.extra.contains_key("polar_rejected"));
        let cd0 = r.extra["cd0"];
        assert!(cd0 > 0.0 && (r.extra["k1"] - k).abs() < 1e-9, "{cd0}");
        assert!((r.extra["oswald_e"] - 0.85).abs() < 1e-9);
    }

    #[test]
    fn fourier_efficiency_matches_known_series() {
        let hs = 6.0;
        let y: Vec<f64> = (0..20).map(|i| hs * ((i as f64 + 0.5) / 20.0)).collect();
        let loading = |a3: f64| -> Vec<f64> {
            y.iter()
                .map(|&v| {
                    let ph = (v / hs).acos();
                    ph.sin() + a3 * (3.0 * ph).sin()
                })
                .collect()
        };
        let e0 = fourier_efficiency(&y, &loading(0.0), hs).unwrap();
        assert!(
            (e0 - 1.0).abs() < 1e-9,
            "elliptical loading has e = 1: {e0}"
        );
        // delta = 3 (A3/A1)^2 = 0.03 -> e = 1 / 1.03
        let e1 = fourier_efficiency(&y, &loading(0.1), hs).unwrap();
        assert!((e1 - 1.0 / 1.03).abs() < 1e-6, "{e1}");
    }

    #[test]
    fn helmbold_slope_is_close_to_lifting_line() {
        // Glauert lifting-line solution of an untwisted AR 8, taper 0.4 wing (2 pi sections):
        // 0.0869 per deg incompressible; Helmbold with section efficiency 0.95 is within 6 %.
        let a = helmbold_cl_alpha_per_deg(8.0, 0.176, 0.0);
        assert!((a / 0.0869 - 1.0).abs() < 0.06, "{a}");
    }

    #[test]
    fn whole_aircraft_cd0_exceeds_wing_and_is_plausible() {
        let m = crate::model::tests::sample();
        let (total, wing, rest) = whole_aircraft_cd0(&m, 0.2);
        assert!(total > wing && rest > 0.0);
        assert!(total > 0.012 && total < 0.06, "{total}");
    }

    #[test]
    fn friction_is_plausible() {
        let m = crate::model::tests::sample();
        let cf = friction_cd0(&m, 0.2);
        assert!(cf > 0.005 && cf < 0.02, "{cf}");
    }

    /// The Windows SU2 release writes only conservative variables to the surface file; the span
    /// loading must come out the same as from a file with a Pressure column.
    #[test]
    fn span_loading_recovers_pressure_from_conservative_variables() {
        let dir = std::env::temp_dir().join(format!("acd-su2-cons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("wing_a0p00.cfg"),
            "FREESTREAM_PRESSURE= 100000.0\n",
        )
        .unwrap();
        // four points, two wing triangles in the upper and lower surface (z of the centroid > 0 and < 0)
        let mesh = "NPOIN= 4\n0 0 0.1\n1 0 0.1\n0 1 0.1\n0 0 -0.1\nMARKER_TAG= wing\nMARKER_ELEMS= 2\n5 0 1 2\n5 0 3 2\n";
        std::fs::write(dir.join("wing.su2"), mesh).unwrap();
        let p = 105_000.0_f64;
        let (rho, u) = (1.2_f64, 30.0_f64);
        let energy = p / 0.4 + 0.5 * rho * u * u;
        let mut cons = String::from(
            "\"PointID\",\"x\",\"y\",\"z\",\"Density\",\"Momentum_x\",\"Momentum_y\",\"Momentum_z\",\"Energy\"\n",
        );
        let mut direct = String::from("\"PointID\",\"x\",\"y\",\"z\",\"Pressure\"\n");
        for i in 0..4 {
            cons.push_str(&format!(
                "{i}, 0, 0, 0, {rho}, {}, 0, 0, {energy}\n",
                rho * u
            ));
            direct.push_str(&format!("{i}, 0, 0, 0, {p}\n"));
        }
        std::fs::write(dir.join("surface_a0p00.csv"), &cons).unwrap();
        let a = surface_span_loading(&dir, "a0p00", 0.0, 1.0, 4).unwrap();
        std::fs::write(dir.join("surface_a0p00.csv"), &direct).unwrap();
        let b = surface_span_loading(&dir, "a0p00", 0.0, 1.0, 4).unwrap();
        assert!(a.2.abs() > 1.0, "{a:?}");
        assert!((a.2 - b.2).abs() < 1e-6 * b.2.abs(), "{a:?} {b:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
