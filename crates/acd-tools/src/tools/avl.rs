//! AVL (Athena Vortex Lattice, Mark Drela and Harold Youngren, MIT, GPL): extended
//! vortex-lattice method, run as an external program only (no AVL code is copied or linked).
//!
//! The sizing result becomes a wing (NACA section, taper, sweep, dihedral), a horizontal tail
//! and a fin sized from the tail volume coefficients. AVL is driven through its menu on stdin:
//! load the geometry, trim to the cruise lift coefficient, execute, write the stability
//! derivatives (`ST`). The parser reads that file: neutral point, CL_alpha, Cm_alpha, the
//! lateral derivatives and the rotary damping derivatives. The static margin is
//! `(x_np - x_cg) / MAC`.
//!
//! Verification level: Documented. The file and menu formats were checked by running AVL 3.40
//! (built from the MIT source) in the build container; the parser tests use its real output.
//! The geometry has no fuselage (AVL bodies are not generated), which makes the neutral point
//! a little too far aft compared with an aircraft with a destabilising fuselage.

use crate::error::ToolError;
use crate::model::isa_density;
use crate::result::ToolResult;
use crate::tool::{Deck, Program, Step, Tool, Verification};
use crate::tools::su2::{isa_temperature, GAMMA, R_AIR};
use crate::{AircraftModel, ToolConfig, ToolId};
use std::fmt::Write;
use std::path::Path;

/// The lifting surfaces of the airframe in aircraft axes, as the AVL deck needs them. Built by
/// `acd_oml::export::avl`.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct LatticeCase {
    /// Reference wing of the airframe: area (m2), mean aerodynamic chord and span (m), and x of
    /// the MAC leading edge in aircraft axes. The deck's moment and trim reference use them
    /// (the sizing numbers of the model belong to the sizing wing).
    pub s_ref: f64,
    pub mac: f64,
    pub span: f64,
    pub x_mac_le: f64,
    pub surfaces: Vec<LatticeSurface>,
    /// Airfoil coordinate files the sections refer to (file name, Selig `.dat` text).
    pub airfoil_files: Vec<(String, String)>,
    /// Surfaces left out and why (for the result notes).
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct LatticeSurface {
    pub name: String,
    /// Mirrored about y = 0 (AVL `YDUPLICATE`).
    pub symmetric: bool,
    pub sections: Vec<LatticeSection>,
    pub controls: Vec<LatticeControl>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct LatticeSection {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub chord: f64,
    /// Incidence of the section, deg (twist plus the surface incidence).
    pub twist_deg: f64,
    pub airfoil: LatticeAirfoil,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub enum LatticeAirfoil {
    /// NACA 4-digit code (`AVL NACA`).
    Naca(String),
    /// A file of [`LatticeCase::airfoil_files`] (`AVL AFILE`).
    File(String),
}

/// A hinged control. `y0` and `y1` are positions along the section axis (`LatticeSection::y`
/// for a wing, `z` for a fin); sections are inserted there.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct LatticeControl {
    pub name: String,
    pub y0: f64,
    pub y1: f64,
    /// Hinge position as a fraction of the chord from the leading edge.
    pub hinge: f64,
    /// 1 deflects both halves the same way (flap, elevator), -1 oppositely (aileron).
    pub sign_dup: f64,
}

pub struct Avl;
pub const GEOMETRY: &str = "aircraft.avl";
pub const STABILITY: &str = "stability.txt";

impl Tool for Avl {
    fn id(&self) -> ToolId {
        ToolId::Avl
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["avl", "avl3.40", "avl3.35"]
    }
    fn verification(&self) -> Verification {
        Verification::Documented
    }

    fn build_deck(&self, m: &AircraftModel, cfg: &ToolConfig) -> Result<Deck, ToolError> {
        let geometry = super::primary_input(m, cfg, || avl_geometry(m))?;
        let mut files = vec![(GEOMETRY.to_string(), geometry)];
        if let Some(l) = &m.lattice {
            files.extend(l.airfoil_files.iter().cloned());
        }
        Ok(Deck {
            files,
            steps: vec![Step {
                label: "avl (stability)".into(),
                program: Program::Main,
                args: vec![],
                stdin: Some(commands(m)),
            }],
        })
    }

    fn parse_results(
        &self,
        dir: &Path,
        _log: &[String],
        m: &AircraftModel,
    ) -> Result<ToolResult, ToolError> {
        let text = std::fs::read_to_string(dir.join(STABILITY))
            .map_err(|e| ToolError::io("reading the AVL stability file", e))?;
        let st = parse_stability(&text).ok_or_else(|| ToolError::Parse {
            tool: ToolId::Avl,
            msg: "the AVL file holds no stability derivatives (did the run fail?)".into(),
        })?;
        let mut r = ToolResult::new(ToolId::Avl);
        r.cl = Some(st.cl);
        r.cd = Some(st.cd_induced);
        r.artifacts.push(dir.join(STABILITY));
        let cg = m.cg_stability_x();
        let sm = (st.x_np - cg) / ref_dims(m).1;
        let put = |r: &mut ToolResult, k: &str, v: f64| {
            r.extra.insert(k.to_string(), v);
        };
        put(&mut r, "neutral_point_x_m", st.x_np);
        put(&mut r, "cg_x_m", cg);
        put(&mut r, "static_margin", sm);
        put(&mut r, "alpha_deg", st.alpha_deg);
        put(&mut r, "cl_alpha_per_rad", st.cla);
        put(&mut r, "cm_alpha_per_rad", st.cma);
        put(&mut r, "cy_beta_per_rad", st.cyb);
        put(&mut r, "cl_beta_per_rad", st.clb);
        put(&mut r, "cn_beta_per_rad", st.cnb);
        put(&mut r, "cl_p", st.clp);
        put(&mut r, "cm_q", st.cmq);
        put(&mut r, "cn_r", st.cnr);
        put(&mut r, "cl_q", st.clq);
        if let Some(e) = st.oswald {
            put(&mut r, "oswald_e", e);
        }
        if let Some(s) = st.spiral {
            put(&mut r, "spiral_criterion", s);
        }
        if let Some(l) = &m.lattice {
            r.notes.push(format!(
                "AVL deck built from the {} lifting surfaces of the AVIDES airframe (real airfoils and control surfaces)",
                l.surfaces.len()
            ));
            for t in &l.skipped {
                r.notes.push(format!("not in the AVL deck: {t}"));
            }
        }
        r.notes.push(
            "AVL model has wing and tails only (no fuselage): inviscid, so drag is induced drag only"
                .into(),
        );
        Ok(r)
    }
}

/// Cruise lift coefficient of the model: n W / (q S).
pub fn cruise_cl(m: &AircraftModel) -> f64 {
    let q = 0.5 * isa_density(m.altitude_m) * m.speed_ms * m.speed_ms;
    (m.load_factor.max(0.1) * m.weight_n() / (q * ref_dims(m).0)).clamp(0.05, 1.8)
}

/// Reference (area, MAC, span) of the deck: the airframe's reference wing when the model carries
/// a [`LatticeCase`], else the sizing wing.
pub fn ref_dims(m: &AircraftModel) -> (f64, f64, f64) {
    match &m.lattice {
        Some(l) if l.s_ref > 0.0 => (l.s_ref, l.mac, l.span),
        _ => (m.area, m.mac, m.span),
    }
}

/// Mach number at the model's cruise condition (capped below 0.85, AVL is subcritical).
pub fn mach(m: &AircraftModel) -> f64 {
    (m.speed_ms / (GAMMA * R_AIR * isa_temperature(m.altitude_m)).sqrt()).min(0.85)
}

/// Menu commands: load, trim to the cruise CL at zero sideslip, execute, write ST.
pub fn commands(m: &AircraftModel) -> String {
    let mut s = String::new();
    // PLOP / G F: no graphics (otherwise AVL tries to open an X window).
    s.push_str("PLOP\nG F\n\n");
    let _ = writeln!(s, "LOAD {GEOMETRY}");
    s.push_str("OPER\n");
    let _ = writeln!(s, "A C {:.5}", cruise_cl(m));
    s.push_str("X\n");
    let _ = writeln!(s, "ST\n{STABILITY}");
    s.push_str("\nQUIT\n");
    s
}

fn section(s: &mut String, x: f64, y: f64, z: f64, chord: f64, naca: Option<&str>) {
    let _ = writeln!(s, "SECTION\n{x:.5} {y:.5} {z:.5} {chord:.5} 0.0");
    if let Some(n) = naca {
        let _ = writeln!(s, "NACA\n{n}");
    }
}

fn avl_name(s: &str) -> String {
    let n: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    if n.is_empty() {
        "x".into()
    } else {
        n
    }
}

/// One lattice surface: stations at every section and at the edges of its controls, with the
/// real airfoil of each station and the CONTROL lines of the controls that span it.
fn lattice_surface(s: &mut String, sf: &LatticeSurface) {
    let vertical = sf
        .sections
        .windows(2)
        .all(|w| (w[1].y - w[0].y).abs() < 1e-9);
    // Axis position of a section: y for a wing, z for a fin.
    let ax = |q: &LatticeSection| if vertical { q.z } else { q.y };
    let mut cuts: Vec<f64> = sf.sections.iter().map(ax).collect();
    for k in &sf.controls {
        cuts.push(k.y0);
        cuts.push(k.y1);
    }
    cuts.sort_by(|a, b| a.total_cmp(b));
    cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let _ = writeln!(s, "SURFACE\n{}\n12 1.0 20 -1.5", avl_name(&sf.name));
    if sf.symmetric && !vertical {
        let _ = writeln!(s, "YDUPLICATE\n0.0");
    }
    for a in cuts {
        // The section at axis position `a`: interpolated between its neighbours.
        let k = sf
            .sections
            .iter()
            .position(|q| ax(q) >= a - 1e-9)
            .unwrap_or(sf.sections.len() - 1);
        let (lo, hi) = if k == 0 {
            (&sf.sections[0], &sf.sections[0])
        } else {
            (&sf.sections[k - 1], &sf.sections[k])
        };
        let t = if (ax(hi) - ax(lo)).abs() < 1e-12 {
            0.0
        } else {
            ((a - ax(lo)) / (ax(hi) - ax(lo))).clamp(0.0, 1.0)
        };
        let l = |u: f64, v: f64| u + (v - u) * t;
        let _ = writeln!(
            s,
            "SECTION\n{:.5} {:.5} {:.5} {:.5} {:.4}",
            l(lo.x, hi.x),
            l(lo.y, hi.y),
            l(lo.z, hi.z),
            l(lo.chord, hi.chord),
            l(lo.twist_deg, hi.twist_deg)
        );
        // The airfoil of the nearer defining section.
        match if t < 0.5 { &lo.airfoil } else { &hi.airfoil } {
            LatticeAirfoil::Naca(n) => {
                let _ = writeln!(s, "NACA\n{n}");
            }
            LatticeAirfoil::File(f) => {
                let _ = writeln!(s, "AFILE\n{f}");
            }
        }
        for c in &sf.controls {
            if a >= c.y0 - 1e-6 && a <= c.y1 + 1e-6 {
                let _ = writeln!(
                    s,
                    "CONTROL\n{} 1.0 {:.4} 0.0 0.0 0.0 {:.1}",
                    avl_name(&c.name),
                    c.hinge,
                    c.sign_dup
                );
            }
        }
    }
}

/// The AVL geometry file: wing, horizontal tail, fin (or, with a [`LatticeCase`], every lifting
/// surface of the airframe).
pub fn avl_geometry(m: &AircraftModel) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "{}", m.name);
    let _ = writeln!(s, "{:.5}", mach(m));
    let _ = writeln!(s, "0 0 0.0");
    let (a, c, b) = ref_dims(m);
    let _ = writeln!(s, "{a:.5} {c:.5} {b:.5}");
    let _ = writeln!(s, "{:.5} 0.0 0.0", m.cg_stability_x());
    let _ = writeln!(s, "0.0");
    if let Some(l) = &m.lattice {
        for sf in &l.surfaces {
            lattice_surface(&mut s, sf);
        }
        return s;
    }
    let half = m.span / 2.0;
    let tan_le = m.sweep_le_deg.to_radians().tan();
    let dz = half * m.dihedral_deg.to_radians().tan();
    // wing
    let _ = writeln!(s, "SURFACE\nWing\n14 1.0 24 -1.5\nYDUPLICATE\n0.0");
    section(&mut s, 0.0, 0.0, 0.0, m.root_chord, Some(&m.airfoil_naca));
    section(
        &mut s,
        half * tan_le,
        half,
        dz,
        m.tip_chord,
        Some(&m.airfoil_naca),
    );
    // horizontal tail, quarter chord a tail arm behind the wing quarter-MAC
    let xq = m.x_mac_le() + 0.25 * m.mac + m.tail_arm;
    if m.htail_area > 0.0 {
        let b = (m.htail_aspect_ratio * m.htail_area).sqrt();
        let cr = 2.0 * m.htail_area / (b * (1.0 + m.tail_taper));
        let ct = cr * m.tail_taper;
        let _ = writeln!(s, "SURFACE\nHtail\n8 1.0 10 1.0\nYDUPLICATE\n0.0");
        section(&mut s, xq - 0.25 * cr, 0.0, 0.0, cr, None);
        section(&mut s, xq - 0.25 * ct, b / 2.0, 0.0, ct, None);
    }
    if m.vtail_area > 0.0 {
        let h = (m.vtail_aspect_ratio * m.vtail_area).sqrt();
        let cr = 2.0 * m.vtail_area / (h * (1.0 + m.tail_taper));
        let ct = cr * m.tail_taper;
        let _ = writeln!(s, "SURFACE\nVtail\n8 1.0 10 1.0");
        section(&mut s, xq - 0.25 * cr, 0.0, 0.0, cr, None);
        section(&mut s, xq - 0.25 * ct, 0.0, h, ct, None);
    }
    s
}

/// The derivatives AVL prints in the `ST` file.
#[derive(Clone, Debug, PartialEq)]
pub struct Stability {
    pub alpha_deg: f64,
    pub cl: f64,
    pub cd_induced: f64,
    pub oswald: Option<f64>,
    pub cla: f64,
    pub cyb: f64,
    pub clb: f64,
    pub cma: f64,
    pub cnb: f64,
    pub clp: f64,
    pub clq: f64,
    pub cmq: f64,
    pub cnr: f64,
    pub x_np: f64,
    pub spiral: Option<f64>,
}

/// Value following `key =` on the line, e.g. `CLa =   8.506020`.
fn after(line: &str, key: &str) -> Option<f64> {
    let mut rest = line;
    while let Some(i) = rest.find(key) {
        let tail = &rest[i + key.len()..];
        // the key must be a whole token followed by optional spaces and '='
        let boundary = rest[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric() && c != '\'');
        let t = tail.trim_start();
        if boundary && t.starts_with('=') {
            let num = t[1..].trim_start();
            let end = num
                .find(|c: char| !(c.is_ascii_digit() || "+-.eE".contains(c)))
                .unwrap_or(num.len());
            return num[..end].parse().ok();
        }
        rest = tail;
    }
    None
}

fn find(text: &str, key: &str) -> Option<f64> {
    text.lines().find_map(|l| after(l, key))
}

pub fn parse_stability(text: &str) -> Option<Stability> {
    Some(Stability {
        alpha_deg: find(text, "Alpha")?,
        cl: find(text, "CLtot")?,
        cd_induced: find(text, "CDind").unwrap_or(0.0),
        oswald: find(text, "e").filter(|e| *e > 0.0 && *e < 5.0),
        cla: find(text, "CLa")?,
        cyb: find(text, "CYb")?,
        clb: find(text, "Clb")?,
        cma: find(text, "Cma")?,
        cnb: find(text, "Cnb")?,
        clp: find(text, "Clp")?,
        clq: find(text, "CLq")?,
        cmq: find(text, "Cmq")?,
        cnr: find(text, "Cnr")?,
        x_np: find(text, "Xnp")?,
        spiral: text
            .lines()
            .find(|l| l.contains("Clb Cnr / Clr Cnb"))
            .and_then(|l| l.split('=').nth(1))
            .and_then(|r| r.split_whitespace().next())
            .and_then(|v| v.parse().ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::sample;

    /// Real output of AVL 3.40 (trimmed to the parsed parts).
    const SAMPLE: &str = include_str!("../../tests/golden/avl_stability.txt");

    #[test]
    fn parses_real_avl_output() {
        let s = parse_stability(SAMPLE).unwrap();
        assert!((s.cla - 8.506020).abs() < 1e-9);
        assert!((s.cma + 0.696192).abs() < 1e-9);
        assert!((s.cnb - 0.107746).abs() < 1e-9);
        assert!((s.clb + 0.045933).abs() < 1e-9);
        assert!((s.cmq + 9.494287).abs() < 1e-9);
        assert!((s.x_np - 0.655509).abs() < 1e-9);
        assert!((s.cl - 0.73101).abs() < 1e-9);
        assert!((s.alpha_deg - 3.0).abs() < 1e-9);
        assert!((s.spiral.unwrap() - 0.097739).abs() < 1e-9);
        assert!(s.oswald.is_some());
    }

    #[test]
    fn geometry_has_three_surfaces_and_valid_header() {
        let g = avl_geometry(&sample());
        assert_eq!(g.matches("SURFACE").count(), 3);
        assert!(g.contains("NACA\n0012"));
        let l: Vec<&str> = g.lines().collect();
        assert_eq!(l[0], "Sample");
        assert_eq!(l[2], "0 0 0.0");
    }

    #[test]
    fn tail_volumes_are_met() {
        let m = sample();
        let ch = m.htail_area * m.tail_arm / (m.area * m.mac);
        let cv = m.vtail_area * m.tail_arm / (m.area * m.span);
        assert!((ch - 0.7).abs() < 1e-9 && (cv - 0.05).abs() < 1e-9);
    }

    #[test]
    fn commands_trim_and_write_the_file() {
        let c = commands(&sample());
        assert!(c.contains("LOAD aircraft.avl") && c.contains("ST\nstability.txt"));
        assert!(c.starts_with("PLOP\nG F"));
    }
}
