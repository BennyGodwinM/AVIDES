//! Model import: read an existing AVL (`.avl`), OpenVSP (`.vsp3`) or XFLR5 (plane `.xml`)
//! model into a neutral [`ImportedModel`] and turn it into a starter project file.
//!
//! Verification level per format (see `docs/workflow/import.md`):
//!
//! * AVL: the keyword grammar follows the AVL user guide (`avl_doc.txt`); the repo's own AVL
//!   generator round-trips through the parser (test). No third-party `.avl` file was available
//!   in the build container, so real-world files with exotic features are not covered.
//! * OpenVSP `.vsp3`: EXPERIMENTAL. Parameters are found by name (an element named after the
//!   parameter, or a `Parm` element with a `Name` attribute, both with a `Value` attribute),
//!   written from the documented OpenVSP parameter names. Not checked against a real file.
//! * XFLR5 plane XML (`<explane>`): EXPERIMENTAL. Written from the tag names XFLR5 uses
//!   (`Plane/wing/Sections/Section/y_position`, `Chord`, `xOffset`, `Dihedral`,
//!   `Left_Side_FoilName`). Not checked against a real file.
//!
//! All lengths in [`ImportedModel`] are metres (use [`ImportedModel::scale_lengths`] for files
//! in other units; AVL files are unitless).

use std::fmt::Write;

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("cannot read {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("unknown model file type '{0}' (expected .avl, .vsp3 or .xml)")]
    UnknownFormat(String),
    #[error("{format}: {msg}")]
    Parse { format: &'static str, msg: String },
}

fn perr(format: &'static str, msg: impl Into<String>) -> ImportError {
    ImportError::Parse {
        format,
        msg: msg.into(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelFormat {
    Avl,
    Vsp3,
    Xflr5,
    Cpacs,
}

impl ModelFormat {
    pub fn label(self) -> &'static str {
        match self {
            ModelFormat::Avl => "AVL",
            ModelFormat::Vsp3 => "OpenVSP",
            ModelFormat::Xflr5 => "XFLR5",
            ModelFormat::Cpacs => "CPACS",
        }
    }
}

/// One wing section (metres, half wing from the root outward when the wing is mirrored).
#[derive(Clone, Debug, PartialEq)]
pub struct WingSection {
    pub y: f64,
    pub chord: f64,
    pub x_le: f64,
    pub z: f64,
    pub airfoil: Option<String>,
    /// Section twist (deg, nose up positive) relative to the surface incidence.
    pub twist: f64,
    /// Airfoil as `[thickness ratio, camber, camber position]` (NACA 4-digit parameters) when the
    /// file gives them or the foil is a NACA 4-digit name or a readable coordinate file.
    pub foil: Option<[f64; 3]>,
}

/// What a surface is, found from its geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportedRole {
    Wing,
    Canard,
    HorizontalTail,
    VerticalTail,
    /// A further horizontal surface behind the wing besides the tail.
    RearWing,
    /// A further vertical surface.
    Winglet,
}

/// One lifting surface in aircraft coordinates (metres, x aft, y right, z up). Sections are
/// sorted by span and hold absolute positions: for a vertical surface `y` is constant and the
/// span runs along `z`.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedSurface {
    pub name: String,
    pub role: ImportedRole,
    pub vertical: bool,
    /// Mirrored about y = 0 (the sections then describe one half).
    pub mirrored: bool,
    /// Surface incidence (deg), added to the section twists.
    pub incidence_deg: f64,
    pub sections: Vec<WingSection>,
}

/// A body station: width, height, vertical centre (m).
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedBodySection {
    pub x: f64,
    pub width: f64,
    pub height: f64,
    pub zc: f64,
    /// Superellipse exponent (2 = ellipse).
    pub n: f64,
}

/// A fuselage or other body of revolution-like shape.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedBody {
    pub name: String,
    /// Lateral offset of the axis (m).
    pub y: f64,
    pub sections: Vec<ImportedBodySection>,
}

/// Format-neutral result of an import.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedModel {
    pub name: String,
    pub format: ModelFormat,
    /// True when the importer is not verified against real files of that format.
    pub experimental: bool,
    /// Reference area, span and MAC: the file's own values where it has them, else computed.
    pub ref_area: f64,
    pub ref_span: f64,
    pub ref_mac: f64,
    pub wing_sections: Vec<WingSection>,
    /// Total (takeoff) mass in kg when the file carries mass items (CPACS written by `acd oml`); `None` otherwise.
    pub total_mass_kg: Option<f64>,
    /// Wing aspect ratio span^2 / area (of the planform integrated from the sections).
    pub aspect_ratio: f64,
    pub taper: f64,
    pub sweep_le_deg: f64,
    pub dihedral_deg: f64,
    pub htail_area: Option<f64>,
    pub vtail_area: Option<f64>,
    pub htail_aspect_ratio: Option<f64>,
    pub vtail_aspect_ratio: Option<f64>,
    /// Distance from the wing quarter-MAC to the tail quarter-MAC along x.
    pub tail_arm: Option<f64>,
    /// CG x position, if the file gives one.
    pub cg_x: Option<f64>,
    /// CG as a fraction of the wing MAC from the MAC leading edge.
    pub cg_frac_mac: Option<f64>,
    /// All lifting surfaces with their roles (the wing, tails, canards, winglets).
    pub surfaces: Vec<ImportedSurface>,
    /// Fuselages and other bodies that could be read.
    pub bodies: Vec<ImportedBody>,
    /// Mean thickness ratio of the wing when its airfoils are known.
    pub wing_tc: Option<f64>,
    /// Tip twist of the wing relative to the root (deg, nose up positive; washout is negative).
    pub wing_twist_deg: f64,
    /// Everything that was ignored or assumed.
    pub notes: Vec<String>,
}

impl ImportedModel {
    /// Multiply every length (and area by k^2) by `k`, e.g. 0.3048 for a file in feet.
    pub fn scale_lengths(&mut self, k: f64) {
        for v in [&mut self.ref_span, &mut self.ref_mac] {
            *v *= k;
        }
        self.ref_area *= k * k;
        for s in &mut self.wing_sections {
            s.y *= k;
            s.chord *= k;
            s.x_le *= k;
            s.z *= k;
        }
        for s in self.surfaces.iter_mut().flat_map(|s| s.sections.iter_mut()) {
            s.y *= k;
            s.chord *= k;
            s.x_le *= k;
            s.z *= k;
        }
        for b in &mut self.bodies {
            b.y *= k;
            for q in &mut b.sections {
                q.x *= k;
                q.width *= k;
                q.height *= k;
                q.zc *= k;
            }
        }
        for a in [&mut self.htail_area, &mut self.vtail_area]
            .into_iter()
            .flatten()
        {
            *a *= k * k;
        }
        for a in [&mut self.tail_arm, &mut self.cg_x].into_iter().flatten() {
            *a *= k;
        }
    }

    pub fn htail_volume(&self) -> Option<f64> {
        Some(self.htail_area? * self.tail_arm? / (self.ref_area * self.ref_mac))
    }

    pub fn vtail_volume(&self) -> Option<f64> {
        Some(self.vtail_area? * self.tail_arm? / (self.ref_area * self.ref_span))
    }

    /// Four-digit NACA code of the root section, if that is what the section is.
    pub fn naca4(&self) -> Option<String> {
        let name = self.wing_sections.first()?.airfoil.as_ref()?;
        let digits: String = name
            .to_ascii_uppercase()
            .replace("NACA", "")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        (digits.len() == 4 && digits.chars().all(|c| c.is_ascii_digit())).then_some(digits)
    }

    /// Quarter-chord sweep from the leading-edge sweep: tan(L_c/4) = tan(L_LE) -
    /// (1/AR) (1 - taper)/(1 + taper) (Raymer Eq. 4.x geometry relation for a trapezoid).
    pub fn sweep_quarter_deg(&self) -> f64 {
        let t = self.sweep_le_deg.to_radians().tan()
            - (1.0 / self.aspect_ratio.max(0.1)) * (1.0 - self.taper) / (1.0 + self.taper);
        t.atan().to_degrees()
    }
}

/// Parse a model file's text; `file_name` only selects the format (by extension) and the default
/// model name.
pub fn import_text(file_name: &str, text: &str) -> Result<ImportedModel, ImportError> {
    import_text_with(file_name, text, &|_| None)
}

/// [`import_text`] with a resolver for files the model refers to (AVL `AFILE` and `BFILE`).
pub fn import_text_with(
    file_name: &str,
    text: &str,
    resolve: Resolve,
) -> Result<ImportedModel, ImportError> {
    let lower = file_name.to_ascii_lowercase();
    let stem = std::path::Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imported model");
    if lower.ends_with(".avl") {
        parse_avl_with(text, resolve)
    } else if lower.ends_with(".vsp3") {
        parse_vsp3(text, stem)
    } else if lower.ends_with(".xml") {
        parse_xflr5(text, stem)
    } else if lower.ends_with(".xfl") {
        Err(perr(
            "XFLR5",
            "the binary .xfl project format is not read; in XFLR5 use File > Export > plane as XML \
             (flow5/XFLR5 6.4x), then import the .xml",
        ))
    } else {
        Err(ImportError::UnknownFormat(file_name.to_string()))
    }
}

/// Read and parse a model file from disk.
pub fn import_file(path: &std::path::Path) -> Result<ImportedModel, ImportError> {
    let name = path.to_string_lossy().to_string();
    let bytes = std::fs::read(path).map_err(|e| ImportError::Io {
        path: name.clone(),
        source: e,
    })?;
    let dir = path
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    // Files named in the model are read from the model's own folder only: no absolute paths and
    // no `..`, so an imported file cannot make the importer read elsewhere.
    let resolve = move |f: &str| -> Option<String> {
        let rel = std::path::Path::new(f);
        let safe = rel.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        });
        if !safe || f.is_empty() {
            return None;
        }
        let p = dir.join(rel);
        (std::fs::metadata(&p).ok()?.len() <= 5_000_000)
            .then(|| std::fs::read(&p).ok())
            .flatten()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    };
    import_text_with(&name, &String::from_utf8_lossy(&bytes), &resolve)
}

// ---------------------------------------------------------------------------------------------
// Planform geometry shared by the three parsers

#[derive(Clone, Debug)]
struct Sec {
    x: f64,
    y: f64,
    z: f64,
    chord: f64,
    airfoil: Option<String>,
    twist: f64,
    foil: Option<[f64; 3]>,
}

impl Sec {
    fn new(x: f64, y: f64, z: f64, chord: f64) -> Sec {
        Sec {
            x,
            y,
            z,
            chord,
            airfoil: None,
            twist: 0.0,
            foil: None,
        }
    }
    /// Set the airfoil from a name; a NACA 4-digit name also gives the shape parameters.
    fn set_foil_name(&mut self, name: &str) {
        self.foil = naca4_params(name);
        self.airfoil = Some(name.to_string());
    }
}

/// `[t/c, camber, camber position]` of a NACA 4-digit name ("NACA 2412", "naca2412.dat", "2412").
pub fn naca4_params(name: &str) -> Option<[f64; 3]> {
    let up = name.to_ascii_uppercase();
    let stem = up.rsplit(['/', '\\']).next().unwrap_or(&up);
    let stem = stem.split('.').next().unwrap_or(stem);
    let digits: String = stem
        .replace("NACA", "")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
        .collect();
    if digits.len() != 4 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let d: Vec<f64> = digits.chars().map(|c| f64::from(c as u8 - b'0')).collect();
    let camber = d[0] / 100.0;
    let pos = if camber > 0.0 { d[1] / 10.0 } else { 0.4 };
    Some([(d[2] * 10.0 + d[3]) / 100.0, camber, pos])
}

/// Thickness, camber and camber position from airfoil coordinates (Selig or Lednicer order, any
/// chord length): the thickest point and the mean line of the two surfaces.
pub fn foil_params_from_coords(pts: &[(f64, f64)]) -> Option<[f64; 3]> {
    if pts.len() < 8 {
        return None;
    }
    let (x0, x1) = pts
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
    let c = x1 - x0;
    if c <= 0.0 {
        return None;
    }
    let p: Vec<(f64, f64)> = pts.iter().map(|q| ((q.0 - x0) / c, q.1 / c)).collect();
    let le = p
        .iter()
        .enumerate()
        .min_by(|a, b| a.1 .0.total_cmp(&b.1 .0))?
        .0;
    let (a, b) = (&p[..=le], &p[le..]);
    let at = |br: &[(f64, f64)], x: f64| -> Option<f64> {
        br.windows(2).find_map(|w| {
            let (lo, hi) = (w[0].0.min(w[1].0), w[0].0.max(w[1].0));
            (x >= lo && x <= hi && (w[1].0 - w[0].0).abs() > 1e-12)
                .then(|| w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / (w[1].0 - w[0].0))
        })
    };
    let mean = |br: &[(f64, f64)]| br.iter().map(|q| q.1).sum::<f64>() / br.len() as f64;
    let (up, lo) = if mean(a) >= mean(b) { (a, b) } else { (b, a) };
    let (mut t, mut cam, mut pos) = (0.0_f64, 0.0_f64, 0.4);
    for i in 1..100 {
        let x = f64::from(i) / 100.0;
        if let (Some(u), Some(l)) = (at(up, x), at(lo, x)) {
            t = t.max(u - l);
            if ((u + l) / 2.0).abs() > cam.abs() {
                cam = (u + l) / 2.0;
                pos = x;
            }
        }
    }
    (t > 0.0).then_some([t, cam.max(0.0), if cam > 1e-4 { pos } else { 0.4 }])
}

/// One lifting surface: sections, whether it is mirrored about y = 0, whether it stands up.
#[derive(Clone, Debug)]
struct Surf {
    name: String,
    secs: Vec<Sec>,
    mirrored: bool,
    incidence_deg: f64,
}

/// Derived planform quantities (surface treated as the sum of its trapezoidal panels).
#[derive(Clone, Debug)]
struct Planform {
    vertical: bool,
    area: f64,
    span: f64,
    mac: f64,
    x_mac_le: f64,
    taper: f64,
    sweep_le_deg: f64,
    dihedral_deg: f64,
    aspect: f64,
    n_sections: usize,
}

impl Surf {
    fn vertical(&self) -> bool {
        let rng = |f: &dyn Fn(&Sec) -> f64| {
            let (mn, mx) = self
                .secs
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), s| (a.min(f(s)), b.max(f(s))));
            mx - mn
        };
        rng(&|s| s.z) > rng(&|s| s.y) * 1.0001
    }

    fn planform(&self) -> Option<Planform> {
        if self.secs.len() < 2 {
            return None;
        }
        let vertical = self.vertical();
        let s_of = |s: &Sec| if vertical { s.z } else { s.y };
        let mut secs = self.secs.clone();
        secs.sort_by(|a, b| s_of(a).total_cmp(&s_of(b)));
        let (mut area, mut c2, mut xc) = (0.0, 0.0, 0.0);
        for w in secs.windows(2) {
            let ds = s_of(&w[1]) - s_of(&w[0]);
            let (c1, c2n) = (w[0].chord, w[1].chord);
            area += 0.5 * (c1 + c2n) * ds;
            c2 += ds * (c1 * c1 + c1 * c2n + c2n * c2n) / 3.0;
            xc += ds * (w[0].x * (2.0 * c1 + c2n) + w[1].x * (c1 + 2.0 * c2n)) / 6.0;
        }
        if area <= 0.0 {
            return None;
        }
        let mac = c2 / area;
        let x_mac_le = xc / area;
        // The mirrored half is the same planform, so MAC and x_mac_le do not change.
        let mult = if self.mirrored { 2.0 } else { 1.0 };
        let area_total = area * mult;
        let (root, tip) = {
            let r = secs
                .iter()
                .min_by(|a, b| s_of(a).abs().total_cmp(&s_of(b).abs()))?;
            let t = secs
                .iter()
                .max_by(|a, b| s_of(a).abs().total_cmp(&s_of(b).abs()))?;
            (r.clone(), t.clone())
        };
        let s_min = s_of(&secs[0]);
        let s_max = s_of(&secs[secs.len() - 1]);
        let span = if self.mirrored && !vertical {
            2.0 * s_min.abs().max(s_max.abs())
        } else {
            s_max - s_min
        };
        let ds = s_of(&tip) - s_of(&root);
        let (sweep, dih) = if ds.abs() > 1e-9 {
            (
                ((tip.x - root.x) / ds.abs()).atan().to_degrees(),
                if vertical {
                    0.0
                } else {
                    ((tip.z - root.z) / ds.abs()).atan().to_degrees()
                },
            )
        } else {
            (0.0, 0.0)
        };
        Some(Planform {
            vertical,
            area: area_total,
            span,
            mac,
            x_mac_le,
            taper: if root.chord > 0.0 {
                tip.chord / root.chord
            } else {
                1.0
            },
            sweep_le_deg: sweep,
            dihedral_deg: dih,
            aspect: span * span / area_total,
            n_sections: secs.len(),
        })
    }
}

/// Assemble an [`ImportedModel`] from classified surfaces (the wing is the largest horizontal
/// surface). `header` is the file's own (Sref, Cref, Bref) when it has one.
fn assemble(
    (name, format, experimental): (String, ModelFormat, bool),
    surfs: &[Surf],
    header: Option<(f64, f64, f64)>,
    cg_x: Option<f64>,
    bodies: Vec<ImportedBody>,
    mut notes: Vec<String>,
) -> Result<ImportedModel, ImportError> {
    let fmt = format.label();
    let mut items: Vec<(&Surf, Planform)> = surfs
        .iter()
        .filter_map(|s| s.planform().map(|p| (s, p)))
        .collect();
    for s in surfs {
        if s.planform().is_none() {
            notes.push(format!(
                "surface '{}' has fewer than two usable sections and was ignored",
                s.name
            ));
        }
    }
    // wing: largest horizontal surface
    let wi = items
        .iter()
        .enumerate()
        .filter(|(_, (_, p))| !p.vertical)
        .max_by(|a, b| {
            let (pa, pb) = (&a.1 .1, &b.1 .1);
            // equal areas (box wing, tandem): the forward surface is the wing
            if (pa.area - pb.area).abs() <= 1e-6 * pa.area.max(pb.area) {
                pb.x_mac_le.total_cmp(&pa.x_mac_le)
            } else {
                pa.area.total_cmp(&pb.area)
            }
        })
        .map(|(i, _)| i)
        .ok_or_else(|| {
            perr(
                fmt,
                "no horizontal lifting surface found to use as the wing",
            )
        })?;
    let (wing, wp) = items.remove(wi);
    let quarter = |p: &Planform| p.x_mac_le + 0.25 * p.mac;
    let wq = quarter(&wp);

    let mut htail: Option<(&Surf, Planform)> = None;
    let mut vtail: Option<(&Surf, Planform)> = None;
    // surfaces that are neither the wing nor the chosen tails, with their role
    let mut others: Vec<(&Surf, Planform, ImportedRole)> = Vec::new();
    for (s, p) in items {
        let slot = if p.vertical { &mut vtail } else { &mut htail };
        let ahead = !p.vertical && quarter(&p) < wq;
        if ahead {
            notes.push(format!(
                "surface '{}' is ahead of the wing (canard): ignored for the tail volumes",
                s.name
            ));
            others.push((s, p, ImportedRole::Canard));
            continue;
        }
        let extra_role = if p.vertical {
            ImportedRole::Winglet
        } else {
            ImportedRole::RearWing
        };
        match slot {
            Some((ps, pp)) if pp.area >= p.area => {
                notes.push(format!(
                    "extra {} surface '{}' ({:.3} m2) ignored for the tail volumes; '{}' is used",
                    if p.vertical { "vertical" } else { "horizontal" },
                    s.name,
                    p.area,
                    ps.name
                ));
                others.push((s, p, extra_role));
            }
            Some((ps, pp)) => {
                notes.push(format!(
                    "extra {} surface '{}' ignored for the tail volumes; '{}' is used",
                    if p.vertical { "vertical" } else { "horizontal" },
                    ps.name,
                    s.name
                ));
                others.push((ps, pp.clone(), extra_role));
                *slot = Some((s, p));
            }
            None => *slot = Some((s, p)),
        }
    }
    if let Some((s, p)) = &vtail {
        if s.mirrored {
            notes.push(format!(
                "vertical surface '{}' is mirrored (twin fins): the area counts both fins",
                s.name
            ));
        }
        let _ = p;
    }

    let (area, mac, span) = match header {
        Some((s, c, b)) if s > 0.0 && c > 0.0 && b > 0.0 => {
            if (s - wp.area).abs() / s > 0.05 {
                notes.push(format!(
                    "reference area {:.3} m2 in the file differs from the wing planform {:.3} m2; the file's value is used as the reference",
                    s, wp.area
                ));
            }
            (s, c, b)
        }
        _ => (wp.area, wp.mac, wp.span),
    };

    let tail_ref = htail.as_ref().or(vtail.as_ref()).map(|(_, p)| quarter(p));
    let tail_arm = tail_ref.map(|q| q - wq).filter(|a| *a > 0.0);
    if tail_ref.is_some() && tail_arm.is_none() {
        notes.push(
            "the tail is not behind the wing quarter-MAC: tail arm and tail volumes not derived"
                .into(),
        );
    }
    if wp.n_sections > 2 {
        notes.push(format!(
            "the wing has {} sections: taper, sweep and dihedral are the equivalent single trapezoid from root to tip",
            wp.n_sections
        ));
    }
    let wing_sections = {
        let mut v: Vec<&Sec> = wing.secs.iter().collect();
        v.sort_by(|a, b| a.y.total_cmp(&b.y));
        v.into_iter()
            .map(|s| WingSection {
                y: s.y,
                chord: s.chord,
                x_le: s.x,
                z: s.z,
                airfoil: s.airfoil.clone(),
                twist: s.twist,
                foil: s.foil,
            })
            .collect()
    };
    let cg_frac = cg_x.map(|x| (x - wp.x_mac_le) / wp.mac);
    let to_imported = |sf: &Surf, role: ImportedRole, vertical: bool| {
        let sp = |q: &Sec| if vertical { q.z } else { q.y };
        let mut v: Vec<&Sec> = sf.secs.iter().collect();
        v.sort_by(|a, b| sp(a).total_cmp(&sp(b)));
        ImportedSurface {
            name: sf.name.clone(),
            role,
            vertical,
            mirrored: sf.mirrored,
            incidence_deg: sf.incidence_deg,
            sections: v
                .into_iter()
                .map(|q| WingSection {
                    y: q.y,
                    chord: q.chord,
                    x_le: q.x,
                    z: q.z,
                    airfoil: q.airfoil.clone(),
                    twist: q.twist,
                    foil: q.foil,
                })
                .collect(),
        }
    };
    let mut surfaces = vec![to_imported(wing, ImportedRole::Wing, false)];
    if let Some((sf, p)) = &htail {
        surfaces.push(to_imported(sf, ImportedRole::HorizontalTail, p.vertical));
    }
    if let Some((sf, p)) = &vtail {
        surfaces.push(to_imported(sf, ImportedRole::VerticalTail, p.vertical));
    }
    for (sf, p, role) in &others {
        surfaces.push(to_imported(sf, *role, p.vertical));
    }
    let wing_tc = {
        let t: Vec<f64> = wing
            .secs
            .iter()
            .filter_map(|q| q.foil.map(|f| f[0]))
            .collect();
        (!t.is_empty()).then(|| t.iter().sum::<f64>() / t.len() as f64)
    };
    let wing_twist_deg = {
        let key = |q: &&Sec| q.y.abs();
        let r = wing.secs.iter().min_by(|a, b| key(a).total_cmp(&key(b)));
        let t = wing.secs.iter().max_by(|a, b| key(a).total_cmp(&key(b)));
        match (r, t) {
            (Some(r), Some(t)) => t.twist - r.twist,
            _ => 0.0,
        }
    };
    Ok(ImportedModel {
        total_mass_kg: None,
        surfaces,
        bodies,
        wing_tc,
        wing_twist_deg,
        name,
        format,
        experimental,
        ref_area: area,
        ref_span: span,
        ref_mac: mac,
        wing_sections,
        aspect_ratio: wp.aspect,
        taper: wp.taper,
        sweep_le_deg: wp.sweep_le_deg,
        dihedral_deg: wp.dihedral_deg,
        htail_area: htail.as_ref().map(|(_, p)| p.area),
        vtail_area: vtail.as_ref().map(|(_, p)| p.area),
        htail_aspect_ratio: htail.as_ref().map(|(_, p)| p.aspect),
        vtail_aspect_ratio: vtail.as_ref().map(|(_, p)| p.aspect),
        tail_arm,
        cg_x,
        cg_frac_mac: cg_frac,
        notes,
    })
}

// ---------------------------------------------------------------------------------------------
// AVL

fn nums(line: &str) -> Vec<f64> {
    line.split_whitespace()
        .map_while(|t| t.parse::<f64>().ok())
        .collect()
}

/// Resolves a file name referenced from a model (AVL `AFILE`, `BFILE`) to its text.
pub type Resolve<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Numbers of every line of an airfoil/body coordinate file that holds exactly two (a name line
/// and a Lednicer point-count line are skipped).
fn coord_pairs(text: &str) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = Vec::new();
    for l in text.lines() {
        let n: Vec<f64> = l
            .split_whitespace()
            .filter_map(|t| t.parse().ok())
            .collect();
        if n.len() == 2 && l.split_whitespace().count() == 2 {
            let count_line = v.is_empty() && n[0] >= 3.0 && n[1] >= 3.0 && n[0].fract() == 0.0;
            if !count_line {
                v.push((n[0], n[1]));
            }
        }
    }
    v
}

/// Diameter profile (x, width) of an AVL body from its outline file, at `n` stations.
fn body_profile(pts: &[(f64, f64)], n: usize) -> Vec<(f64, f64)> {
    if pts.len() < 3 {
        return Vec::new();
    }
    let (x0, x1) = pts
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
    let one_sided = pts.iter().all(|p| p.1 >= -1e-9);
    (0..n)
        .map(|i| {
            let x = x0 + (x1 - x0) * i as f64 / (n - 1) as f64;
            let ys: Vec<f64> = pts
                .windows(2)
                .filter_map(|w| {
                    let (lo, hi) = (w[0].0.min(w[1].0), w[0].0.max(w[1].0));
                    (x >= lo && x <= hi).then(|| {
                        if (w[1].0 - w[0].0).abs() < 1e-12 {
                            w[0].1
                        } else {
                            w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / (w[1].0 - w[0].0)
                        }
                    })
                })
                .collect();
            let (mx, mn) = (
                ys.iter().cloned().fold(f64::MIN, f64::max),
                ys.iter().cloned().fold(f64::MAX, f64::min),
            );
            let ext = if one_sided { 2.0 * mx } else { mx - mn };
            (x, if ys.is_empty() { 0.0 } else { ext.max(0.0) })
        })
        .collect()
}

/// Parse an AVL geometry file (no external files are read: see [`parse_avl_with`]).
pub fn parse_avl(text: &str) -> Result<ImportedModel, ImportError> {
    parse_avl_with(text, &|_| None)
}

/// Parse an AVL geometry file.
///
/// Reads the header (Sref Cref Bref, Xref as the CG), `SURFACE` blocks with `SECTION` (Xle Yle Zle
/// Chord Ainc), `NACA`, `AFILE`, `YDUPLICATE`, `SCALE`, `TRANSLATE`, `ANGLE` and the header
/// Y-symmetry flag, and `BODY` blocks with `BFILE`. `resolve` supplies the text of the files named
/// by `AFILE` (the thickness and camber are taken from the coordinates) and `BFILE` (the body
/// outline gives its diameter along x); without it those are noted and skipped. Controls, design
/// variables, `CLAF`/`CDCL`, `INDEX`, `COMPONENT`, `NOWAKE`, `NOALBE` and `NOLOAD` are ignored
/// and listed in the notes.
pub fn parse_avl_with(text: &str, resolve: Resolve) -> Result<ImportedModel, ImportError> {
    const F: &str = "AVL";
    // significant lines: strip comments (# and !), blanks
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.split(['#', '!']).next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .collect();
    let mut it = lines.iter().copied().peekable();
    let name = it
        .next()
        .ok_or_else(|| perr(F, "the file is empty"))?
        .to_string();
    let mut hdr: Vec<Vec<f64>> = Vec::new();
    // header numeric lines: Mach, symmetry, Sref Cref Bref, Xref Yref Zref, [CDp]
    while let Some(l) = it.peek() {
        let n = nums(l);
        if n.is_empty() || l.chars().next().is_some_and(|c| c.is_alphabetic()) {
            break;
        }
        hdr.push(n);
        it.next();
    }
    if hdr.len() < 4 || hdr[2].len() < 3 || hdr[3].is_empty() || hdr[1].is_empty() {
        return Err(perr(
            F,
            "the header must hold Mach, symmetry flags, 'Sref Cref Bref' and 'Xref Yref Zref'",
        ));
    }
    let iysym = hdr[1][0] as i32;
    let (sref, cref, bref) = (hdr[2][0], hdr[2][1], hdr[2][2]);
    let xref = hdr[3][0];
    let mut notes: Vec<String> = Vec::new();
    notes.push(
        "AVL files are unitless: lengths are taken as metres (use --scale for other units)".into(),
    );
    notes.push(format!("Xref = {xref} is taken as the CG x position"));
    if iysym != 0 {
        notes.push(format!(
            "header symmetry flag iYsym = {iysym}: all surfaces treated as mirrored about y = 0"
        ));
    }

    struct Cur {
        name: String,
        secs: Vec<Sec>,
        ydup: bool,
        scale: [f64; 3],
        trans: [f64; 3],
        angle: f64,
        /// BODY block: BFILE name
        bfile: Option<String>,
        body: bool,
    }
    let mut surfs: Vec<Surf> = Vec::new();
    let mut bodies: Vec<ImportedBody> = Vec::new();
    let mut cur: Option<Cur> = None;
    let mut ignored: std::collections::BTreeSet<String> = Default::default();

    fn finish(
        cur: &mut Option<Cur>,
        surfs: &mut Vec<Surf>,
        bodies: &mut Vec<ImportedBody>,
        iysym: i32,
        resolve: Resolve,
        notes: &mut Vec<String>,
    ) {
        let Some(c) = cur.take() else { return };
        if c.body {
            let pts = c
                .bfile
                .as_deref()
                .and_then(resolve)
                .map(|t| coord_pairs(&t))
                .unwrap_or_default();
            let prof = body_profile(&pts, 13);
            if prof.iter().all(|p| p.1 <= 0.0) {
                notes.push(format!(
                    "body '{}' has no readable BFILE outline{}: not imported",
                    c.name,
                    c.bfile
                        .as_deref()
                        .map(|f| format!(" ({f})"))
                        .unwrap_or_default()
                ));
                return;
            }
            let secs = prof
                .into_iter()
                .map(|(x, d)| ImportedBodySection {
                    x: x * c.scale[0] + c.trans[0],
                    width: d * c.scale[1],
                    height: d * c.scale[2],
                    zc: c.trans[2],
                    n: 2.0,
                })
                .collect();
            bodies.push(ImportedBody {
                name: c.name,
                y: c.trans[1],
                sections: secs,
            });
            return;
        }
        let secs = c
            .secs
            .into_iter()
            .map(|s| Sec {
                x: s.x * c.scale[0] + c.trans[0],
                y: s.y * c.scale[1] + c.trans[1],
                z: s.z * c.scale[2] + c.trans[2],
                chord: s.chord * c.scale[0],
                ..s
            })
            .collect();
        surfs.push(Surf {
            name: c.name,
            secs,
            mirrored: c.ydup || iysym != 0,
            incidence_deg: c.angle,
        });
    }

    while let Some(l) = it.next() {
        let key: String = l
            .split_whitespace()
            .next()
            .unwrap_or("")
            .chars()
            .take(4)
            .collect::<String>()
            .to_ascii_uppercase();
        let is_kw = l.chars().next().is_some_and(|c| c.is_alphabetic());
        if !is_kw {
            continue; // stray data (airfoil coordinates etc.)
        }
        match key.as_str() {
            "SURF" | "BODY" => {
                finish(
                    &mut cur,
                    &mut surfs,
                    &mut bodies,
                    iysym,
                    resolve,
                    &mut notes,
                );
                let nm = it.next().unwrap_or("surface").to_string();
                it.next(); // Nchord Cspace [Nspan Sspace] / Nbody Bspace
                cur = Some(Cur {
                    name: nm,
                    secs: Vec::new(),
                    ydup: false,
                    scale: [1.0; 3],
                    trans: [0.0; 3],
                    angle: 0.0,
                    bfile: None,
                    body: key == "BODY",
                });
            }
            "BFIL" => {
                let f = it.next().unwrap_or("").to_string();
                if let Some(c) = cur.as_mut().filter(|c| c.body) {
                    c.bfile = Some(f);
                }
            }
            "YDUP" => {
                let y = it.next().map(nums).unwrap_or_default();
                if let Some(c) = cur.as_mut() {
                    c.ydup = true;
                    if y.first().is_some_and(|v| v.abs() > 1e-9) {
                        notes.push(format!(
                            "surface '{}' is duplicated about y = {}, not 0: treated as mirrored about y = 0",
                            c.name, y[0]
                        ));
                    }
                }
            }
            "SCAL" => {
                let v = it.next().map(nums).unwrap_or_default();
                if let (Some(c), true) = (cur.as_mut(), v.len() >= 3) {
                    c.scale = [v[0], v[1], v[2]];
                }
            }
            "TRAN" => {
                let v = it.next().map(nums).unwrap_or_default();
                if let (Some(c), true) = (cur.as_mut(), v.len() >= 3) {
                    c.trans = [v[0], v[1], v[2]];
                }
            }
            "ANGL" => {
                let v = it.next().map(nums).unwrap_or_default();
                if let (Some(c), Some(a)) = (cur.as_mut(), v.first()) {
                    c.angle = *a;
                }
            }
            _ if cur.as_ref().is_some_and(|c| c.body) => {}
            "SECT" => {
                let v = it.next().map(nums).unwrap_or_default();
                let c = cur
                    .as_mut()
                    .ok_or_else(|| perr(F, "SECTION outside a SURFACE"))?;
                if v.len() < 4 {
                    return Err(perr(
                        F,
                        format!("SECTION in '{}' needs 'Xle Yle Zle Chord'", c.name),
                    ));
                }
                let mut sec = Sec::new(v[0], v[1], v[2], v[3]);
                sec.twist = v.get(4).copied().unwrap_or(0.0);
                c.secs.push(sec);
            }
            "NACA" => {
                let code = it
                    .next()
                    .and_then(|c| c.split_whitespace().next())
                    .unwrap_or("");
                if let Some(s) = cur.as_mut().and_then(|c| c.secs.last_mut()) {
                    s.set_foil_name(&format!("NACA {code}"));
                }
            }
            "AFIL" => {
                // optional 'x1 x2' line then the file name; the name starts with a letter or ./
                let mut f = it.next().unwrap_or("");
                if !f.is_empty()
                    && f.chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_digit() || c == '-' || c == '.')
                    && nums(f).len() >= 2
                {
                    f = it.next().unwrap_or("");
                }
                let f = f.trim_matches('"');
                if let Some(s) = cur.as_mut().and_then(|c| c.secs.last_mut()) {
                    s.set_foil_name(f);
                    if s.foil.is_none() {
                        s.foil = resolve(f).and_then(|t| foil_params_from_coords(&coord_pairs(&t)));
                    }
                    if s.foil.is_none() {
                        ignored.insert(format!("airfoil file '{f}' (not found or not readable)"));
                    }
                }
            }
            "AIRF" => {
                let mut pts: Vec<(f64, f64)> = Vec::new();
                while it
                    .peek()
                    .is_some_and(|n| !n.chars().next().is_some_and(|c| c.is_alphabetic()))
                {
                    let n = nums(it.next().unwrap_or(""));
                    if n.len() >= 2 {
                        pts.push((n[0], n[1]));
                    }
                }
                if let Some(s) = cur.as_mut().and_then(|c| c.secs.last_mut()) {
                    s.airfoil = Some("custom coordinates".into());
                    s.foil = foil_params_from_coords(&pts);
                }
            }
            "CONT" | "DESI" | "CLAF" | "CDCL" | "INDE" | "COMP" => {
                it.next();
                ignored.insert(
                    match key.as_str() {
                        "CONT" => "CONTROL surfaces",
                        "DESI" => "DESIGN variables",
                        "CLAF" => "CLAF lift-slope factors",
                        "CDCL" => "CDCL drag polars",
                        "INDE" => "INDEX",
                        _ => "COMPONENT",
                    }
                    .into(),
                );
            }
            "NOWA" | "NOAL" | "NOLO" => {
                ignored.insert(format!("{key} flags"));
            }
            _ => {
                ignored.insert(format!(
                    "unrecognised keyword '{}'",
                    l.split_whitespace().next().unwrap_or("")
                ));
            }
        }
    }
    finish(
        &mut cur,
        &mut surfs,
        &mut bodies,
        iysym,
        resolve,
        &mut notes,
    );
    if surfs.iter().any(|s| s.secs.iter().any(|q| q.twist != 0.0)) {
        notes.push(
            "section Ainc is read as the section twist (nose up positive); the exact AVL rotation centre is not modelled".into(),
        );
    }
    for i in ignored {
        notes.push(format!("ignored: {i}"));
    }
    if surfs.is_empty() {
        return Err(perr(F, "no SURFACE block found"));
    }
    assemble(
        (name, ModelFormat::Avl, false),
        &surfs,
        Some((sref, cref, bref)),
        Some(xref),
        bodies,
        notes,
    )
}

// ---------------------------------------------------------------------------------------------
// XML helpers

fn child_text<'a>(n: roxmltree::Node<'a, '_>, tag: &str) -> Option<&'a str> {
    n.children()
        .find(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case(tag))
        .and_then(|c| c.text())
        .map(str::trim)
}

fn find_desc<'a, 'i>(n: roxmltree::Node<'a, 'i>, tag: &str) -> Option<roxmltree::Node<'a, 'i>> {
    n.descendants()
        .find(|d| d.is_element() && d.tag_name().name().eq_ignore_ascii_case(tag))
}

fn child_num(n: roxmltree::Node<'_, '_>, tag: &str) -> Option<f64> {
    child_text(n, tag)?.parse().ok()
}

// ---------------------------------------------------------------------------------------------
// XFLR5

/// Parse an XFLR5 plane XML file (`<explane>`).
///
/// EXPERIMENTAL. Structure used (XFLR5 6.4x "export plane as XML"):
/// `explane/Units/length_unit_to_meter`, `Plane/Name`, `Plane/Inertia/Point_Mass/{Mass,
/// coordinates}`, and per wing `Plane/wing/{Name, Type, Position, Tilt_angle, Symetric,
/// Sections/Section/{y_position, Chord, xOffset, Dihedral, Twist, Left_Side_FoilName}}` with
/// `Type` one of MAINWING, SECONDWING, ELEVATOR, FIN. Tag names are matched case-insensitively.
pub fn parse_xflr5(text: &str, default_name: &str) -> Result<ImportedModel, ImportError> {
    const F: &str = "XFLR5";
    let doc =
        roxmltree::Document::parse(text).map_err(|e| perr(F, format!("not valid XML: {e}")))?;
    let root = doc.root_element();
    if !root.tag_name().name().eq_ignore_ascii_case("explane") {
        return Err(perr(
            F,
            format!(
                "root element is <{}>, expected <explane> (export the plane as XML from XFLR5)",
                root.tag_name().name()
            ),
        ));
    }
    let k = find_desc(root, "length_unit_to_meter")
        .and_then(|n| n.text())
        .and_then(|t| t.trim().parse::<f64>().ok())
        .filter(|k| *k > 0.0)
        .unwrap_or(1.0);
    let mut notes = vec![
        "EXPERIMENTAL importer: the XFLR5 plane XML structure was written from the documented tag names, not checked against a file written by XFLR5".to_string(),
    ];
    let plane = find_desc(root, "Plane").unwrap_or(root);
    let name = child_text(plane, "Name")
        .filter(|s| !s.is_empty())
        .unwrap_or(default_name)
        .to_string();

    let mut surfs: Vec<Surf> = Vec::new();
    for w in plane
        .children()
        .filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("wing"))
    {
        let wname = child_text(w, "Name").unwrap_or("wing").to_string();
        let kind = child_text(w, "Type").unwrap_or("").to_ascii_uppercase();
        let is_fin =
            kind == "FIN" || child_text(w, "isFin").is_some_and(|t| t.eq_ignore_ascii_case("true"));
        let sym = child_text(w, "Symetric")
            .or_else(|| child_text(w, "Symmetric"))
            .is_none_or(|t| !t.eq_ignore_ascii_case("false"));
        let pos: Vec<f64> = child_text(w, "Position")
            .map(|p| p.split(',').filter_map(|v| v.trim().parse().ok()).collect())
            .unwrap_or_default();
        let (px, pz) = (
            pos.first().copied().unwrap_or(0.0),
            pos.get(2).copied().unwrap_or(0.0),
        );
        let tilt = child_num(w, "Tilt_angle").unwrap_or(0.0);
        let Some(sections) = child_text_node(w, "Sections") else {
            notes.push(format!("wing '{wname}' has no Sections and was ignored"));
            continue;
        };
        let (mut secs, mut z, mut prev_y, mut prev_dih) = (Vec::new(), pz * k, 0.0, 0.0_f64);
        for s in sections
            .children()
            .filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("section"))
        {
            let y = child_num(s, "y_position").unwrap_or(0.0) * k;
            let chord = child_num(s, "Chord")
                .ok_or_else(|| perr(F, format!("a section of '{wname}' has no Chord")))?
                * k;
            let xo = child_num(s, "xOffset").unwrap_or(0.0) * k;
            // XFLR5 applies a section's dihedral to the panel outboard of it; accumulate z
            z += (y - prev_y) * prev_dih.to_radians().tan();
            prev_y = y;
            prev_dih = child_num(s, "Dihedral").unwrap_or(0.0);
            let foil = child_text(s, "Left_Side_FoilName").filter(|f| !f.is_empty());
            let (y_s, z_s) = if is_fin { (0.0, z + y) } else { (y, z) };
            let mut sec = Sec::new(px * k + xo, y_s, z_s, chord);
            sec.twist = child_num(s, "Twist").unwrap_or(0.0);
            if let Some(f) = foil {
                sec.set_foil_name(f);
            }
            secs.push(sec);
        }
        if is_fin {
            notes.push(format!("fin '{wname}': span measured upward from its root"));
        }
        surfs.push(Surf {
            name: wname,
            secs,
            mirrored: sym && !is_fin,
            incidence_deg: tilt,
        });
    }
    if surfs.is_empty() {
        return Err(perr(
            F,
            "no <wing> element with sections found under <Plane>",
        ));
    }

    // CG from the plane-level point masses
    let mut m_tot = 0.0;
    let mut mx = 0.0;
    if let Some(inertia) = child_text_node(plane, "Inertia") {
        for pm in inertia
            .descendants()
            .filter(|d| d.is_element() && d.tag_name().name().eq_ignore_ascii_case("Point_Mass"))
        {
            let m = child_num(pm, "Mass").unwrap_or(0.0);
            let x = child_text(pm, "coordinates")
                .and_then(|c| {
                    c.split(',')
                        .next()
                        .and_then(|v| v.trim().parse::<f64>().ok())
                })
                .unwrap_or(0.0);
            m_tot += m;
            mx += m * x * k;
        }
    }
    let cg_x = (m_tot > 0.0).then_some(mx / m_tot);
    if cg_x.is_none() {
        notes.push("no point masses in the plane inertia: CG not available".into());
    } else {
        notes.push(
            "CG is the mass-weighted x of the plane-level point masses (wing inertia not included)"
                .into(),
        );
    }
    let mut bodies = Vec::new();
    if let Some(b) = child_text_node(plane, "body") {
        match xflr5_body(b, k) {
            Some(body) => bodies.push(body),
            None => notes.push(
                "the plane has a body but no readable frames (<frame> with <Position> and <Point>): fuselage not imported".into(),
            ),
        }
    }
    notes.push(
        "ignored: polars, analyses, flap/control settings, panel distributions, wing-level inertia"
            .into(),
    );
    assemble(
        (name, ModelFormat::Xflr5, true),
        &surfs,
        None,
        cg_x,
        bodies,
        notes,
    )
}

/// Fuselage of an XFLR5 plane: one `frame` per station with its `Position` (x first) and the
/// contour `Point`s ("y,z" or "x,y,z"; XFLR5 stores the right half of the contour).
fn xflr5_body(b: roxmltree::Node<'_, '_>, k: f64) -> Option<ImportedBody> {
    let nums = |t: &str| -> Vec<f64> {
        t.split([',', ' ', '\t', '\n'])
            .filter_map(|v| v.trim().parse().ok())
            .collect()
    };
    let mut secs: Vec<ImportedBodySection> = Vec::new();
    for f in b
        .descendants()
        .filter(|d| d.is_element() && d.tag_name().name().eq_ignore_ascii_case("frame"))
    {
        let x = nums(child_text(f, "Position")?).first().copied()? * k;
        let pts: Vec<(f64, f64)> = f
            .children()
            .filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("point"))
            .filter_map(|c| {
                let v = nums(c.text()?);
                (v.len() >= 2).then(|| (v[v.len() - 2], v[v.len() - 1]))
            })
            .collect();
        if pts.is_empty() {
            continue;
        }
        let ext = |g: &dyn Fn(&(f64, f64)) -> f64| {
            pts.iter()
                .fold((f64::MAX, f64::MIN), |(a, c), p| (a.min(g(p)), c.max(g(p))))
        };
        let (y0, y1) = ext(&|p| p.0);
        let (z0, z1) = ext(&|p| p.1);
        let width = if y0 >= -1e-9 { 2.0 * y1 } else { y1 - y0 };
        secs.push(ImportedBodySection {
            x,
            width: width * k,
            height: (z1 - z0) * k,
            zc: (z0 + z1) / 2.0 * k,
            n: 2.0,
        });
    }
    secs.sort_by(|a, b| a.x.total_cmp(&b.x));
    (secs.len() >= 2).then(|| ImportedBody {
        name: child_text(b, "Name").unwrap_or("body").to_string(),
        y: 0.0,
        sections: secs,
    })
}

fn child_text_node<'a, 'i>(
    n: roxmltree::Node<'a, 'i>,
    tag: &str,
) -> Option<roxmltree::Node<'a, 'i>> {
    n.children()
        .find(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case(tag))
}

// ---------------------------------------------------------------------------------------------
// OpenVSP

/// Value of the parameter `name` directly inside `n`: either a child element named `name` with a
/// `Value` attribute, or a `Parm` child whose `Name` attribute is `name`.
fn vsp_parm(n: roxmltree::Node<'_, '_>, name: &str) -> Option<f64> {
    n.children().filter(|c| c.is_element()).find_map(|c| {
        let hit = c.tag_name().name() == name
            || (c.tag_name().name() == "Parm" && c.attribute("Name") == Some(name));
        hit.then(|| c.attribute("Value").and_then(|v| v.parse().ok()))
            .flatten()
    })
}

/// Same, searching the whole subtree (first match in document order).
fn vsp_parm_deep(n: roxmltree::Node<'_, '_>, name: &str) -> Option<f64> {
    n.descendants()
        .filter(|d| d.is_element())
        .find_map(|d| vsp_parm(d, name))
}

/// Descendants of `g` that stand for the airfoil/profile of one cross section, in document
/// order: elements named `XSecCurve...`, else the elements holding any of `probe` directly.
fn vsp_curves<'a, 'i>(g: roxmltree::Node<'a, 'i>, probe: &[&str]) -> Vec<roxmltree::Node<'a, 'i>> {
    let named: Vec<_> = g
        .descendants()
        .filter(|d| d.is_element() && d.tag_name().name().starts_with("XSecCurve"))
        .filter(|d| {
            // an XSecCurve may wrap a same-named child: keep the innermost
            !d.children()
                .any(|c| c.is_element() && c.tag_name().name().starts_with("XSecCurve"))
        })
        .collect();
    if !named.is_empty() {
        return named;
    }
    g.descendants()
        .filter(|d| d.is_element() && probe.iter().any(|p| vsp_parm(*d, p).is_some()))
        .collect()
}

/// The shape type of a curve element as text (`ShapeType`, or `Type`).
fn vsp_shape(n: roxmltree::Node<'_, '_>) -> Option<String> {
    n.descendants()
        .filter(|d| d.is_element())
        .find(|d| matches!(d.tag_name().name(), "ShapeType" | "Type"))
        .and_then(|d| d.text())
        .map(|t| t.trim().to_string())
}

/// Parse an OpenVSP `.vsp3` file.
///
/// EXPERIMENTAL. Finds every `Geom` of type Wing or Fuselage. A wing is read from its section
/// groups (the elements holding `Root_Chord` and `Span`, with `Tip_Chord`, `Sweep`,
/// `Sweep_Location`, `Dihedral`, `Twist`, optionally `ProjectedSpan`), the airfoils from the
/// `XSecCurve` elements (`ThickChord`, `Camber`, `CamberLoc`), the symmetry flag `Sym_Planar_Flag`
/// (bit 2 = XZ plane), the location `X_Rel_Location` / `Y_Rel_Location` / `Z_Rel_Location` and the
/// rotations `X_Rel_Rotation` (about 90 degrees: a vertical tail; less: added dihedral) and
/// `Y_Rel_Rotation` (incidence). A fuselage is read from `XLocPercent`, `ZLocPercent`, `Length`
/// and the profile widths and heights (`Ellipse_*`, `Super_*`, `RoundedRect_*`, `Circle_Diameter`).
/// Parameters are found by name, so the exact nesting does not matter. The model length unit
/// `LenUnit` is applied when present, and the VSPAERO reference values `Sref`, `bref`, `cref`,
/// `Xcg` when the file has them.
pub fn parse_vsp3(text: &str, default_name: &str) -> Result<ImportedModel, ImportError> {
    const F: &str = "OpenVSP";
    let doc =
        roxmltree::Document::parse(text).map_err(|e| perr(F, format!("not valid XML: {e}")))?;
    let root = doc.root_element();
    let mut notes = vec![
        "EXPERIMENTAL importer: the .vsp3 structure was written from the documented OpenVSP parameter names, not checked against files written by OpenVSP".to_string(),
    ];
    // model length unit: 0 mm, 1 cm, 2 m, 3 in, 4 ft, 5 yd; absent or other: assume metres
    let k = match vsp_parm_deep(root, "LenUnit").map(|v| v as i32) {
        Some(0) => 0.001,
        Some(1) => 0.01,
        Some(3) => 0.0254,
        Some(4) => 0.3048,
        Some(5) => 0.9144,
        Some(2) => 1.0,
        _ => {
            notes.push(
                "no length unit found in the file: lengths taken as metres (use --scale otherwise)"
                    .into(),
            );
            1.0
        }
    };
    let mut surfs: Vec<Surf> = Vec::new();
    let mut bodies: Vec<ImportedBody> = Vec::new();
    let model_name = default_name.to_string();
    for g in root
        .descendants()
        .filter(|d| d.is_element() && d.tag_name().name() == "Geom")
    {
        let type_name = g
            .descendants()
            .find(|d| d.is_element() && d.tag_name().name() == "TypeName")
            .and_then(|d| d.text())
            .map(str::trim)
            .unwrap_or("");
        let gname = g
            .descendants()
            .find(|d| d.is_element() && d.tag_name().name() == "Name")
            .and_then(|d| d.text())
            .map(str::trim)
            .unwrap_or("wing")
            .to_string();
        let sections: Vec<_> = g
            .descendants()
            .filter(|d| {
                d.is_element()
                    && vsp_parm(*d, "Root_Chord").is_some()
                    && vsp_parm(*d, "Span").is_some()
            })
            .collect();
        let loc = |axis: &str| {
            vsp_parm_deep(g, &format!("{axis}_Rel_Location"))
                .or_else(|| vsp_parm_deep(g, &format!("{axis}_Location")))
                .unwrap_or(0.0)
                * k
        };
        if type_name == "Fuselage" {
            let len = vsp_parm_deep(g, "Length").unwrap_or(0.0) * k;
            let locs: Vec<_> = g
                .descendants()
                .filter(|d| d.is_element() && vsp_parm(*d, "XLocPercent").is_some())
                .collect();
            let curves = vsp_curves(
                g,
                &[
                    "Ellipse_Width",
                    "Super_Width",
                    "RoundedRect_Width",
                    "Circle_Diameter",
                ],
            );
            if len <= 0.0 || locs.len() < 2 || curves.len() < locs.len() {
                notes.push(format!(
                    "fuselage '{gname}': needs Length, XLocPercent and one profile per station; not imported"
                ));
                continue;
            }
            let (x0, y0, z0) = (loc("X"), loc("Y"), loc("Z"));
            let mut secs = Vec::new();
            for (l, c) in locs.iter().zip(&curves) {
                let pair = |w: &str, h: &str| Some((vsp_parm_deep(*c, w)?, vsp_parm_deep(*c, h)?));
                let (w, h, n) = if let Some((w, h)) = pair("Super_Width", "Super_Height") {
                    (w, h, vsp_parm_deep(*c, "Super_M").unwrap_or(2.0).max(1.0))
                } else if let Some((w, h)) = pair("Ellipse_Width", "Ellipse_Height") {
                    (w, h, 2.0)
                } else if let Some((w, h)) = pair("RoundedRect_Width", "RoundedRect_Height") {
                    (w, h, 4.0)
                } else if let Some(d) = vsp_parm_deep(*c, "Circle_Diameter") {
                    (d, d, 2.0)
                } else {
                    (0.0, 0.0, 2.0) // a point (nose or tail tip)
                };
                secs.push(ImportedBodySection {
                    x: x0 + vsp_parm(*l, "XLocPercent").unwrap_or(0.0) * len,
                    width: w * k,
                    height: h * k,
                    zc: z0 + vsp_parm(*l, "ZLocPercent").unwrap_or(0.0) * len,
                    n,
                });
            }
            bodies.push(ImportedBody {
                name: gname,
                y: y0,
                sections: secs,
            });
            continue;
        }
        if type_name != "Wing" && !(type_name.is_empty() && !sections.is_empty()) {
            if !type_name.is_empty() {
                notes.push(format!("ignored geometry '{gname}' of type {type_name}"));
            }
            continue;
        }
        if sections.is_empty() {
            notes.push(format!(
                "wing '{gname}' has no section groups with Root_Chord and Span: ignored"
            ));
            continue;
        }
        let planar = vsp_parm_deep(g, "Sym_Planar_Flag")
            .map(|v| v as i64)
            .unwrap_or(0);
        let mirrored = planar & 2 != 0;
        let xrot = vsp_parm_deep(g, "X_Rel_Rotation")
            .or_else(|| vsp_parm_deep(g, "X_Rotation"))
            .unwrap_or(0.0);
        let vertical = (60.0..=120.0).contains(&xrot.abs());
        let cant = if vertical || xrot.abs() < 1e-9 {
            0.0
        } else {
            xrot
        };
        let incidence = vsp_parm_deep(g, "Y_Rel_Rotation")
            .or_else(|| vsp_parm_deep(g, "Y_Rotation"))
            .unwrap_or(0.0);
        let (x0, y0, z0) = (loc("X"), loc("Y"), loc("Z"));
        let first = sections[0];
        let c_root = vsp_parm(first, "Root_Chord").unwrap_or(0.0) * k;
        let mut secs = vec![Sec::new(x0, y0, z0, c_root)];
        let (mut s_cum, mut x, mut z, mut c_prev) = (0.0, x0, 0.0, c_root);
        for sec in &sections {
            let span = vsp_parm(*sec, "Span").unwrap_or(0.0) * k;
            let tip = vsp_parm(*sec, "Tip_Chord").unwrap_or(c_prev / k) * k;
            let sweep = vsp_parm(*sec, "Sweep").unwrap_or(0.0).to_radians();
            let sl = vsp_parm(*sec, "Sweep_Location").unwrap_or(0.25);
            let dih = (vsp_parm(*sec, "Dihedral").unwrap_or(0.0) + cant).to_radians();
            // Span is the panel length in its own plane; the projection onto the span axis is
            // Span cos(dihedral) for a wing (the fin has its dihedral about the same axis)
            let proj = match vsp_parm(*sec, "ProjectedSpan") {
                Some(p) if p > 0.0 => p * k,
                _ if vertical => span,
                _ => span * dih.cos(),
            };
            x += sl * c_prev + proj * sweep.tan() - sl * tip;
            s_cum += proj;
            z += if vertical { 0.0 } else { proj * dih.tan() };
            let (y_s, z_s) = if vertical {
                (y0, s_cum + z0)
            } else {
                (s_cum + y0, z0 + z)
            };
            let mut q = Sec::new(x, y_s, z_s, tip);
            q.twist = vsp_parm(*sec, "Twist").unwrap_or(0.0);
            secs.push(q);
            c_prev = tip;
        }
        // airfoils: one XSecCurve per section, in order
        let curves = vsp_curves(g, &["ThickChord", "Thick_Chord"]);
        if curves.len() == secs.len() {
            for (q, c) in secs.iter_mut().zip(&curves) {
                let tc =
                    vsp_parm_deep(*c, "ThickChord").or_else(|| vsp_parm_deep(*c, "Thick_Chord"));
                if let Some(tc) = tc {
                    let cam = vsp_parm_deep(*c, "Camber").unwrap_or(0.0);
                    let pos = vsp_parm_deep(*c, "CamberLoc").unwrap_or(0.4);
                    q.foil = Some([tc, cam, pos]);
                    q.airfoil = Some(format!(
                        "NACA {}{}{:02}",
                        (cam * 100.0).round() as i32,
                        (pos * 10.0).round() as i32,
                        (tc * 100.0).round() as i32
                    ));
                } else if let Some(sh) = vsp_shape(*c) {
                    q.airfoil = Some(sh);
                }
            }
        } else if !curves.is_empty() {
            notes.push(format!(
                "wing '{gname}': {} airfoil curves for {} sections: airfoils not read",
                curves.len(),
                secs.len()
            ));
        }
        let nsec = secs.len();
        if let Some(a) = vsp_parm_deep(g, "TotalSpan") {
            notes.push(format!(
                "wing '{gname}': file TotalSpan {:.3} (model units); recomputed from the sections",
                a
            ));
        }
        notes.push(format!(
            "wing '{gname}': {nsec} sections; airfoils other than four-series are not read"
        ));
        surfs.push(Surf {
            name: gname,
            secs,
            mirrored: mirrored && !vertical,
            incidence_deg: incidence,
        });
    }
    if surfs.is_empty() {
        return Err(perr(F, "no Wing geometry with section parameters found"));
    }
    notes.push("ignored: pods, propellers, subsurfaces, materials, VSPAERO setup other than the reference values".into());
    // VSPAERO reference values when the file has them
    // (only when the reference is set by hand: RefFlag 0; a wing-derived reference is recomputed)
    let manual = vsp_parm_deep(root, "RefFlag").is_none_or(|f| f == 0.0);
    let reff = |n: &str| vsp_parm_deep(root, n).filter(|v| *v > 0.0 && manual);
    let header = match (reff("Sref"), reff("cref"), reff("bref")) {
        (Some(s), Some(c), Some(b)) => Some((s * k * k, c * k, b * k)),
        _ => None,
    };
    let cg_x = reff("Xcg").map(|v| v * k);
    if cg_x.is_none() {
        notes.push("CG not stored in the file (set cg_frac_mac yourself)".into());
    }
    assemble(
        (model_name, ModelFormat::Vsp3, true),
        &surfs,
        header,
        cg_x,
        bodies,
        notes,
    )
}

// ---------------------------------------------------------------------------------------------
// Starter project

const SIZING_TEMPLATE: &str = r#"units = "imperial"
objective = "takeoff_weight"

[aero]
cd0 = 0.025                 # PLACEHOLDER
k1 = 0.075                  # PLACEHOLDER
cl_max_clean = 1.4          # PLACEHOLDER
cl_max_takeoff = 1.7        # PLACEHOLDER
cl_max_landing = 2.0        # PLACEHOLDER
delta_cd0_takeoff = 0.012   # PLACEHOLDER

[propulsion]
kind = "propeller"
eta = 0.8
lapse = "piston"

[masses]
payload = "400 kg"          # PLACEHOLDER
fixed_fraction = 0.30       # PLACEHOLDER
wing_mass_per_area = 12.0   # PLACEHOLDER kg/m2
engine_specific = 75.0      # PLACEHOLDER installed piston P/W, W/N
fuel_reserve_factor = 1.10  # PLACEHOLDER

[[mission]]
type = "fixed"
name = "Start, taxi, takeoff"
fraction = 0.9900           # Roskam Table 2.1 single-engine

[[mission]]
type = "fixed"
name = "Climb"
fraction = 0.992

[[mission]]
type = "cruise"
name = "Cruise"
range = "500 nmi"           # PLACEHOLDER
altitude = "8000 ft"
speed = "130 kt"            # PLACEHOLDER
sfc = "0.19 1/h"

[[mission]]
type = "loiter"
name = "Reserve loiter"
endurance = "45 min"        # PLACEHOLDER
sfc = "0.15 1/h"

[[mission]]
type = "fixed"
name = "Descent, landing, shutdown"
fraction = 0.9860

[[constraints]]
name = "Takeoff 1500 ft (typical, no source)"
type = "takeoff_roll"
altitude = "0 ft"
distance = "1500 ft"
mu = 0.04
beta = 1.0

[[constraints]]
name = "Landing 1500 ft (typical, no source)"
type = "landing_roll"
altitude = "0 ft"
distance = "1500 ft"
decel_g = 0.3
beta = 0.95

[[constraints]]
name = "Stall 55 kt (typical, no source)"
type = "stall"
altitude = "0 ft"
speed = "55 kt"
beta = 1.0

[[constraints]]
name = "Cruise 135 kt at 8000 ft (typical, no source)"
type = "cruise"
altitude = "8000 ft"
speed = "135 kt"
beta = 0.95

[[constraints]]
name = "Initial climb 800 ft/min (typical, no source)"
type = "climb"
altitude = "0 ft"
speed = "75 kt"
rate = "800 ft/min"
beta = 1.0
cdr = 0.012

[[constraints]]
name = "Service ceiling 15 kft (typical, no source)"
type = "climb"
altitude = "15000 ft"
speed = "90 kt"
rate = "100 ft/min"
beta = 0.9

[sweep]
ws_min = "8 psf"
ws_max = "40 psf"
n_ws = 400
n_loading = 100
"#;

fn toml_str(s: &str) -> String {
    let esc: String = s.chars().filter(|c| !c.is_control()).collect();
    format!("\"{}\"", esc.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The `[oml]` table: the imported planform as designer overrides for `acd oml`, so the layout
/// keeps the imported aspect ratio, taper, sweep, dihedral, twist, thickness, tail volumes and
/// fuselage length. The wing area still comes from the sizing (the placeholders above), and the
/// aircraft class is left to `acd oml` (`--class`).
fn oml_table(s: &mut String, m: &ImportedModel) {
    let _ = writeln!(
        s,
        "\n# Designer overrides for `acd oml`: the imported planform. The wing AREA comes from the sizing\n# (this file's placeholders, imported S = {:.3} m2); size to that area or edit the constraints.\n# Set `class = \"...\"` here or pass `acd oml --class`. The exact imported surfaces are in the --airframe file.\n[oml]",
        m.ref_area
    );
    let _ = writeln!(s, "aspect_ratio = {:.4}", m.aspect_ratio);
    let _ = writeln!(s, "taper = {:.4}", m.taper);
    let _ = writeln!(
        s,
        "sweep_deg = {:.3}   # quarter chord",
        m.sweep_quarter_deg()
    );
    let _ = writeln!(s, "dihedral_deg = {:.3}", m.dihedral_deg);
    if let Some(t) = m.wing_tc {
        let _ = writeln!(s, "tc = {t:.4}");
    }
    if m.wing_twist_deg.abs() > 1e-6 {
        let _ = writeln!(
            s,
            "twist_deg = {:.3}   # tip relative to root",
            m.wing_twist_deg
        );
    }
    if let Some(v) = m.htail_volume() {
        let _ = writeln!(s, "horizontal_tail_volume = {v:.4}");
    }
    if let Some(v) = m.vtail_volume() {
        let _ = writeln!(s, "vertical_tail_volume = {v:.4}");
    }
    let len = |b: &ImportedBody| match (b.sections.first(), b.sections.last()) {
        (Some(a), Some(z)) => z.x - a.x,
        _ => 0.0,
    };
    if let Some(b) = m.bodies.iter().max_by(|a, b| len(a).total_cmp(&len(b))) {
        let l = len(b);
        if l > 0.0 {
            let _ = writeln!(
                s,
                "fuselage_length = {l:.3}   # '{}'",
                b.name.replace(['\n', '"'], " ")
            );
        }
    }
}

/// Starter project text: sizing part copied from `examples/class_light.toml` (all PLACEHOLDER),
/// `[tools.inputs]` and `[stability]` from the imported geometry.
fn light_project_toml(m: &ImportedModel) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "# STARTER PROJECT imported from a {} model{}.\n# The sizing part (aero, masses, mission, constraints) is the light-aircraft class preset\n# with every value a PLACEHOLDER: edit it for your aircraft. The geometry sections below\n# ([tools.inputs], [stability]) come from the imported model.",
        m.format.label(),
        if m.experimental { " (EXPERIMENTAL importer)" } else { "" }
    );
    let _ = writeln!(
        s,
        "# Imported reference geometry: S = {:.3} m2, b = {:.3} m, MAC = {:.3} m (wing loading check: compare\n# with the constraint diagram's design point).",
        m.ref_area, m.ref_span, m.ref_mac
    );
    for n in &m.notes {
        let _ = writeln!(s, "# NOTE: {}", n.replace('\n', " "));
    }
    let _ = writeln!(s, "name = {}", toml_str(&format!("{} (imported)", m.name)));
    s.push_str(SIZING_TEMPLATE);

    let _ = writeln!(
        s,
        "\n# Geometry used by the external tool hooks (AVL, OpenVSP, ...).\n[tools.inputs]"
    );
    let _ = writeln!(s, "aspect_ratio = {:.4}", m.aspect_ratio);
    let _ = writeln!(s, "taper = {:.4}", m.taper);
    let _ = writeln!(s, "sweep_le_deg = {:.3}", m.sweep_le_deg);
    let _ = writeln!(s, "dihedral_deg = {:.3}", m.dihedral_deg);
    if let Some(v) = m.htail_volume() {
        let _ = writeln!(s, "htail_volume = {v:.4}");
    }
    if let Some(v) = m.vtail_volume() {
        let _ = writeln!(s, "vtail_volume = {v:.4}");
    }
    if let (Some(a), true) = (m.tail_arm, m.ref_span > 0.0) {
        let _ = writeln!(s, "tail_arm_span_frac = {:.4}", a / m.ref_span);
    }
    if let Some(a) = m.htail_aspect_ratio {
        let _ = writeln!(s, "htail_aspect_ratio = {a:.3}");
    }
    if let Some(a) = m.vtail_aspect_ratio {
        let _ = writeln!(s, "vtail_aspect_ratio = {a:.3}");
    }
    if let Some(c) = m.naca4() {
        let _ = writeln!(s, "airfoil_naca = \"{c}\"");
    }
    match m.cg_frac_mac {
        Some(c) => {
            let _ = writeln!(s, "cg_frac_mac = {c:.4}");
        }
        None => {
            let _ = writeln!(
                s,
                "# cg_frac_mac = 0.25   # PLACEHOLDER: the file gives no CG"
            );
        }
    }

    oml_table(&mut s, m);

    let _ = writeln!(
        s,
        "\n# Design-level static stability (report only), filled with the imported geometry.\n# class selects the textbook margin band: PLACEHOLDER, pick the class of your aircraft."
    );
    let _ = writeln!(
        s,
        "[stability]\nclass = \"ga_single\"            # PLACEHOLDER"
    );
    let _ = writeln!(s, "aspect_ratio = {:.4}", m.aspect_ratio);
    let _ = writeln!(s, "taper = {:.4}", m.taper);
    let _ = writeln!(s, "sweep_quarter_deg = {:.3}", m.sweep_quarter_deg());
    let _ = writeln!(s, "dihedral_deg = {:.3}", m.dihedral_deg);
    if let Some(v) = m.htail_volume() {
        let _ = writeln!(s, "htail_volume = {v:.4}");
    }
    if let Some(v) = m.vtail_volume() {
        let _ = writeln!(s, "vtail_volume = {v:.4}");
    }
    if let Some(a) = m.htail_aspect_ratio {
        let _ = writeln!(s, "htail_aspect_ratio = {a:.3}");
    }
    if let Some(a) = m.vtail_aspect_ratio {
        let _ = writeln!(s, "vtail_aspect_ratio = {a:.3}");
    }
    if let Some(a) = m.tail_arm {
        // the stability model takes the arm as a fraction of the fuselage length, which
        // defaults to 0.75 b: choose the fraction that reproduces the imported arm
        let f = a / (0.75 * m.ref_span);
        let fc = f.clamp(0.11, 0.99);
        if (f - fc).abs() > 1e-9 {
            let _ = writeln!(
                s,
                "# NOTE: imported tail arm {a:.3} m is outside the model's fraction range; clamped"
            );
        }
        let _ = writeln!(s, "tail_arm_fuselage_frac = {fc:.4}   # arm {a:.3} m over the default fuselage length 0.75 b");
    }
    if let Some(c) = m.cg_frac_mac {
        let _ = writeln!(s, "cg_mac = {c:.4}");
    } else {
        let _ = writeln!(
            s,
            "cg_mac = 0.25                   # PLACEHOLDER: the file gives no CG"
        );
    }
    s
}

/// The aircraft-class preset that best fits the imported planform (a rule of thumb on wing area,
/// aspect ratio and leading-edge sweep: PLACEHOLDER thresholds, stated in the starter's header).
pub fn suggest_class(m: &ImportedModel) -> acd_core::library::AircraftClass {
    use acd_core::library::AircraftClass as C;
    let (s, ar, sw) = (m.ref_area, m.aspect_ratio, m.sweep_le_deg.abs());
    if ar >= 16.0 {
        C::UasHale
    } else if ar >= 11.0 && s < 60.0 {
        C::UasMale
    } else if sw >= 24.0 && ar <= 4.5 {
        if s < 75.0 {
            C::Fighter
        } else {
            C::Bomber
        }
    } else if s >= 90.0 && sw >= 18.0 {
        C::Transport
    } else if s >= 60.0 && ar >= 7.0 {
        C::Patrol
    } else if sw >= 20.0 && s < 90.0 && ar <= 6.5 {
        C::Trainer
    } else if s < 8.0 && ar >= 8.0 {
        C::UasTactical
    } else {
        C::Light
    }
}

/// Starter project text. The sizing part comes from the aircraft-class preset that fits the model
/// ([`suggest_class`]) with its payload scaled until the sized wing area is close to the imported
/// one (every value a PLACEHOLDER); `[tools.inputs]`, `[oml]` and `[stability]` come from the
/// imported geometry.
pub fn to_project_toml(m: &ImportedModel) -> String {
    use acd_core::library::{self, Params};
    let base = light_project_toml(m);
    let class = suggest_class(m);
    let Ok(geo) = base.parse::<toml::Table>() else {
        return base;
    };
    let build = |payload_kg: Option<f64>| {
        let params = Params {
            payload_kg,
            ..Default::default()
        };
        library::instantiate(class, &params)
    };
    let Ok(preset) = build(None) else {
        return base;
    };
    // Scale the payload so the sized wing area matches the imported one (W0 is nearly proportional
    // to payload for a fixed class); a few fixed-point steps are enough.
    let mut payload = preset.masses.payload.0;
    let mut matched = false;
    for _ in 0..8 {
        let Ok(p) = build(Some(payload)) else { break };
        let sol = acd_core::solve::solve(&p);
        let Some(d) = sol.design else { break };
        // With a known mass fit the takeoff mass (the file's own number); otherwise the wing area.
        let r = match m.total_mass_kg {
            Some(w0) => w0 / d.sized.w0,
            None => m.ref_area / d.wing_area,
        };
        if (r - 1.0).abs() < 0.005 {
            matched = true;
            break;
        }
        payload *= r;
    }
    let Ok(mut p) = build(Some(payload)) else {
        return base;
    };
    p.name = format!("{} (imported)", m.name);
    let Ok(text) = toml::to_string(&p) else {
        return base;
    };
    let Ok(mut t) = text.parse::<toml::Table>() else {
        return base;
    };
    for k in ["tools", "oml"] {
        if let Some(v) = geo.get(k) {
            t.insert(k.into(), v.clone());
        }
    }
    if let (Some(toml::Value::Table(g)), true) = (geo.get("stability"), t.contains_key("stability"))
    {
        if let Some(toml::Value::Table(c)) = t.get_mut("stability") {
            for (k, v) in g {
                if k != "class" {
                    c.insert(k.clone(), v.clone());
                }
            }
        }
    } else if let Some(v) = geo.get("stability") {
        t.insert("stability".into(), v.clone());
    }
    let verb = if matched {
        "matches"
    } else {
        "approaches (did not converge to)"
    };
    let fit = match m.total_mass_kg {
        Some(w0) => format!(
            "the sized takeoff mass {verb} the {w0:.0} kg of the file's mass items (the imported wing area {:.2} m2 implies {:.0} N/m2; the class's own wing loading may differ)",
            m.ref_area,
            w0 * 9.80665 / m.ref_area.max(1e-9)
        ),
        None => format!("the sized wing area {verb} the imported {:.2} m2", m.ref_area),
    };
    let mut out = format!(
        "# STARTER PROJECT imported from a {} model{}.\n# Class preset chosen from the planform: {} (S = {:.1} m2, AR {:.1}, LE sweep {:.0} deg; a rule of thumb, change it with `acd new --class`).\n# The sizing part (aero, masses, mission, constraints) is that preset with every value a PLACEHOLDER; the payload was scaled to {:.0} kg so {}.\n# The geometry sections ([tools.inputs], [oml], [stability]) come from the imported model. SI numbers below.\n",
        m.format.label(),
        if m.experimental { " (EXPERIMENTAL importer)" } else { "" },
        class.label(),
        m.ref_area,
        m.aspect_ratio,
        m.sweep_le_deg.abs(),
        payload,
        fit,
    );
    for n in &m.notes {
        let _ = writeln!(out, "# NOTE: {}", n.replace('\n', " "));
    }
    out.push_str(&toml::to_string(&t).unwrap_or_default());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    fn planform(area: f64, ar: f64, sweep: f64) -> ImportedModel {
        let mut m = parse_avl(include_str!("../tests/data/trainer.avl")).expect("fixture");
        m.ref_area = area;
        m.aspect_ratio = ar;
        m.sweep_le_deg = sweep;
        m
    }

    #[test]
    fn class_follows_the_planform_and_the_sized_wing_matches() {
        use acd_core::library::AircraftClass as C;
        for (s, ar, sw, want) in [
            (122.0, 9.5, 27.0, C::Transport),
            (28.0, 3.2, 42.0, C::Fighter),
            (16.0, 7.0, 3.0, C::Light),
            (120.0, 7.5, 3.0, C::Patrol),
            (40.0, 20.0, 5.0, C::UasHale),
        ] {
            let m = planform(s, ar, sw);
            assert_eq!(suggest_class(&m), want, "S {s} AR {ar} sweep {sw}");
            let p = acd_core::project::Project::from_toml(&to_project_toml(&m)).expect("loads");
            let d = acd_core::solve::solve(&p).design.expect("feasible");
            approx(d.wing_area, s, 0.05 * s);
        }
    }

    #[test]
    fn avl_roundtrip_of_the_generator() {
        let inp = crate::ModelInputs {
            aspect_ratio: 8.0,
            taper: 0.5,
            sweep_le_deg: 10.0,
            dihedral_deg: 3.0,
            airfoil_naca: "2412".into(),
            ..Default::default()
        };
        let m = crate::AircraftModel::new("Round trip", 16.0, 1000.0, &inp).expect("model");
        let text = crate::tools::avl::avl_geometry(&m);
        let im = parse_avl(&text).expect("parse");
        approx(im.ref_area, m.area, 1e-3);
        approx(im.ref_span, m.span, 1e-3);
        approx(im.aspect_ratio, m.aspect_ratio, 5e-3);
        approx(im.sweep_le_deg, 10.0, 0.05);
        approx(im.dihedral_deg, 3.0, 0.05);
        approx(im.taper, m.tip_chord / m.root_chord, 1e-3);
        assert_eq!(im.naca4().as_deref(), Some("2412"));
        let a = im.htail_area.expect("htail");
        approx(a, m.htail_area, 1e-2 * m.htail_area);
        approx(
            im.vtail_area.expect("vtail"),
            m.vtail_area,
            1e-2 * m.vtail_area,
        );
        approx(im.tail_arm.expect("arm"), m.tail_arm, 1e-3);
        approx(
            im.htail_volume().unwrap_or(0.0),
            m.htail_area * m.tail_arm / (m.area * m.mac),
            1e-3,
        );
        let cg = im.cg_frac_mac.expect("cg");
        approx(cg, (m.cg_stability_x() - m.x_mac_le()) / m.mac, 5e-3);
        // the project it writes is parseable
        let toml = to_project_toml(&im);
        assert!(acd_core::Project::from_toml(&toml).is_ok());
        assert!(crate::ToolSettings::from_project_toml(&toml).is_ok());
    }

    const SAMPLE_AVL: &str = "\
Simple Test
0.0
0   0   0.0
20.0  2.0  10.0
0.5  0.0  0.0
! comment line
SURFACE
Wing
10 1.0 20 1.0
YDUPLICATE
0.0
ANGLE
2.0
SECTION
0.0 0.0 0.0 2.5 0.0
AFILE
sd7037.dat
SECTION
1.0 5.0 0.2 1.5 0.0
NACA
4412
CONTROL
aileron 1.0 0.7 0 0 0 1.0
SURFACE
Stab
8 1.0
YDUPLICATE
0.0
TRANSLATE
6.0 0.0 0.0
SECTION
0.0 0.0 0.0 1.0 0.0
SECTION
0.2 2.0 0.0 0.6 0.0
SURFACE
Fin
SCALE
1.0 1.0 1.0
TRANSLATE
6.0 0.0 0.0
SECTION
0.0 0.0 0.0 1.2 0.0
SECTION
0.4 0.0 1.5 0.6 0.0
BODY
Fuse
12 1.0
BFILE
fuse.dat
";

    #[test]
    fn avl_sample_with_scale_translate_and_ignored_items() {
        let im = parse_avl(SAMPLE_AVL).expect("parse");
        assert_eq!(im.name, "Simple Test");
        approx(im.ref_area, 20.0, 1e-9);
        approx(im.wing_sections[1].chord, 1.5, 1e-9);
        assert_eq!(im.wing_sections[0].airfoil.as_deref(), Some("sd7037.dat"));
        assert_eq!(im.wing_sections[1].airfoil.as_deref(), Some("NACA 4412"));
        approx(im.aspect_ratio, 100.0 / 20.0, 1e-9); // planform 2*5*2 = 20
        approx(im.sweep_le_deg, (1.0f64 / 5.0).atan().to_degrees(), 1e-9);
        // htail: 2 * 2 * 0.8 = 3.2 m2; translated 6 m aft
        approx(im.htail_area.unwrap_or(0.0), 3.2, 1e-9);
        approx(im.vtail_area.unwrap_or(0.0), 1.5 * 0.9, 1e-9);
        assert!(im.tail_arm.unwrap_or(0.0) > 5.0);
        assert!(im.notes.iter().any(|n| n.contains("body 'Fuse'")));
        assert!(im.notes.iter().any(|n| n.contains("CONTROL")));
        approx(im.surfaces[0].incidence_deg, 2.0, 1e-12);
        approx(im.cg_x.unwrap_or(0.0), 0.5, 1e-12);
    }

    #[test]
    fn avl_header_of_the_golden_stability_file_matches_the_reference_quantities() {
        // the real AVL 3.40 output in tests/golden echoes the geometry reference quantities
        let t = include_str!("../tests/golden/avl_stability.txt");
        assert!(t.contains("Sref =  16.000") && t.contains("Bref =  8.4000"));
        // geometry that produced it (the crate's own generator at the same reference values)
        let m =
            crate::AircraftModel::new("Test", 16.0, 1000.0, &Default::default()).expect("model");
        let im = parse_avl(&crate::tools::avl::avl_geometry(&m)).expect("parse");
        approx(im.ref_area, 16.0, 1e-3);
    }

    #[test]
    fn avl_errors_are_reported_not_panicked() {
        assert!(parse_avl("").is_err());
        assert!(parse_avl("Name\n0.0\n0 0 0\n").is_err());
        assert!(parse_avl("Name\n0.0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n1 1\n").is_err());
    }

    const XFLR5: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<explane version="1.0">
 <Units><length_unit_to_meter>1</length_unit_to_meter><mass_unit_to_kg>1</mass_unit_to_kg></Units>
 <Plane>
  <Name>Test plane</Name>
  <Inertia><Point_Mass><Tag>pilot</Tag><Mass>2.0</Mass><coordinates>0.30,0,0</coordinates></Point_Mass>
           <Point_Mass><Tag>batt</Tag><Mass>1.0</Mass><coordinates>0.0,0,0</coordinates></Point_Mass></Inertia>
  <wing>
   <Name>Main wing</Name><Type>MAINWING</Type><Position>0,0,0</Position><Tilt_angle>0</Tilt_angle>
   <Symetric>true</Symetric>
   <Sections>
    <Section><y_position>0</y_position><Chord>0.30</Chord><xOffset>0</xOffset><Dihedral>3</Dihedral><Twist>0</Twist><Left_Side_FoilName>NACA 2412</Left_Side_FoilName></Section>
    <Section><y_position>1.0</y_position><Chord>0.20</Chord><xOffset>0.05</xOffset><Dihedral>0</Dihedral><Twist>0</Twist><Left_Side_FoilName>NACA 2412</Left_Side_FoilName></Section>
   </Sections>
  </wing>
  <wing>
   <Name>Elevator</Name><Type>ELEVATOR</Type><Position>0.9,0,0</Position><Symetric>true</Symetric>
   <Sections>
    <Section><y_position>0</y_position><Chord>0.15</Chord><xOffset>0</xOffset><Dihedral>0</Dihedral><Left_Side_FoilName>NACA 0009</Left_Side_FoilName></Section>
    <Section><y_position>0.3</y_position><Chord>0.10</Chord><xOffset>0.02</xOffset><Dihedral>0</Dihedral><Left_Side_FoilName>NACA 0009</Left_Side_FoilName></Section>
   </Sections>
  </wing>
  <wing>
   <Name>Fin</Name><Type>FIN</Type><Position>0.9,0,0</Position><Symetric>false</Symetric><isFin>true</isFin>
   <Sections>
    <Section><y_position>0</y_position><Chord>0.15</Chord><xOffset>0</xOffset><Dihedral>0</Dihedral></Section>
    <Section><y_position>0.25</y_position><Chord>0.10</Chord><xOffset>0.05</xOffset><Dihedral>0</Dihedral></Section>
   </Sections>
  </wing>
 </Plane>
</explane>"#;

    #[test]
    fn xflr5_plane() {
        let im = parse_xflr5(XFLR5, "x").expect("parse");
        assert_eq!(im.name, "Test plane");
        assert!(im.experimental);
        approx(im.ref_span, 2.0, 1e-9);
        approx(im.ref_area, 2.0 * 0.5 * 0.5 * 1.0, 1e-9);
        approx(im.taper, 0.2 / 0.3, 1e-9);
        // XFLR5: a section's dihedral applies to the panel outboard of it (root: 3 deg)
        approx(im.dihedral_deg, 3.0, 1e-9);
        approx(im.htail_area.unwrap_or(0.0), 2.0 * 0.5 * 0.25 * 0.3, 1e-9);
        approx(im.vtail_area.unwrap_or(0.0), 0.5 * 0.25 * 0.25, 1e-9);
        assert_eq!(im.naca4().as_deref(), Some("2412"));
        approx(im.cg_x.unwrap_or(0.0), 0.2, 1e-9);
        assert!(im.tail_arm.unwrap_or(0.0) > 0.5);
        assert!(acd_core::Project::from_toml(&to_project_toml(&im)).is_ok());
    }

    #[test]
    fn xflr5_wrong_root_is_an_error() {
        assert!(parse_xflr5("<foo/>", "x").is_err());
        assert!(parse_xflr5("not xml", "x").is_err());
    }

    const VSP3: &str = r#"<?xml version="1.0"?>
<Vsp_Geometry>
 <Version>3</Version>
 <Vehicle>
  <ParmContainer><Name>Vehicle</Name><Settings><LenUnit Value="2" Type="Parm" ID="A"/></Settings></ParmContainer>
  <Geom>
   <ParmContainer><ID>W1</ID><Name>MainWing</Name>
    <GeomBase><TypeName>Wing</TypeName></GeomBase>
    <XForm><X_Rel_Location Value="2.0" ID="a"/><Z_Rel_Location Value="0" ID="b"/><X_Rel_Rotation Value="0" ID="c"/></XForm>
    <Sym><Sym_Planar_Flag Value="2" ID="d"/></Sym>
    <XSec><Root_Chord Value="1.5"/><Tip_Chord Value="0.75"/><Span Value="5.0"/><Sweep Value="10"/><Sweep_Location Value="0"/><Dihedral Value="0"/></XSec>
   </ParmContainer>
  </Geom>
  <Geom>
   <ParmContainer><ID>W2</ID><Name>Htail</Name>
    <GeomBase><TypeName>Wing</TypeName></GeomBase>
    <XForm><X_Rel_Location Value="6.0"/><X_Rel_Rotation Value="0"/></XForm>
    <Sym><Parm Name="Sym_Planar_Flag" Value="2"/></Sym>
    <XSec><Root_Chord Value="0.8"/><Tip_Chord Value="0.4"/><Span Value="1.5"/><Sweep Value="5"/><Sweep_Location Value="0"/><Dihedral Value="0"/></XSec>
   </ParmContainer>
  </Geom>
  <Geom>
   <ParmContainer><ID>W3</ID><Name>Vtail</Name>
    <GeomBase><TypeName>Wing</TypeName></GeomBase>
    <XForm><X_Rel_Location Value="6.0"/><X_Rel_Rotation Value="90"/></XForm>
    <Sym><Sym_Planar_Flag Value="0"/></Sym>
    <XSec><Root_Chord Value="1.0"/><Tip_Chord Value="0.5"/><Span Value="1.2"/><Sweep Value="20"/><Sweep_Location Value="0"/><Dihedral Value="0"/></XSec>
   </ParmContainer>
  </Geom>
  <Geom><ParmContainer><Name>Fuselage</Name><GeomBase><TypeName>Fuselage</TypeName></GeomBase></ParmContainer></Geom>
 </Vehicle>
</Vsp_Geometry>"#;

    #[test]
    fn vsp3_wings_found_by_parameter_name() {
        let im = parse_vsp3(VSP3, "vsp").expect("parse");
        assert!(im.experimental);
        approx(im.ref_span, 10.0, 1e-9);
        approx(im.ref_area, 2.0 * 5.0 * 0.5 * (1.5 + 0.75), 1e-9);
        approx(im.taper, 0.5, 1e-9);
        approx(im.sweep_le_deg, 10.0, 1e-9);
        approx(im.htail_area.unwrap_or(0.0), 2.0 * 1.5 * 0.5 * 1.2, 1e-9);
        approx(im.vtail_area.unwrap_or(0.0), 1.2 * 0.5 * 1.5, 1e-9);
        assert!(im.tail_arm.unwrap_or(0.0) > 3.0);
        assert!(im.notes.iter().any(|n| n.contains("Fuselage")));
        assert!(acd_core::Project::from_toml(&to_project_toml(&im)).is_ok());
    }

    #[test]
    fn format_selection_and_xfl_message() {
        assert!(matches!(
            import_text("a.dat", ""),
            Err(ImportError::UnknownFormat(_))
        ));
        let e = import_text("a.xfl", "").err().map(|e| e.to_string());
        assert!(e.is_some_and(|s| s.contains("XML")));
    }

    #[test]
    fn scaling_lengths() {
        let mut im = parse_avl(SAMPLE_AVL).expect("parse");
        let a = im.ref_area;
        im.scale_lengths(0.5);
        approx(im.ref_area, a * 0.25, 1e-12);
    }

    #[test]
    fn naca_names_and_coordinates() {
        assert_eq!(naca4_params("NACA 2412"), Some([0.12, 0.02, 0.4]));
        assert_eq!(naca4_params("naca0009.dat"), Some([0.09, 0.0, 0.4]));
        assert_eq!(naca4_params("sd7037.dat"), None);
        assert_eq!(naca4_params("NACA 23012"), None);
        // NACA 2412 coordinates from the thickness and camber formulas (Selig order)
        let (t, m, p) = (0.12, 0.02, 0.4);
        let mut up = Vec::new();
        let mut lo = Vec::new();
        for i in 0..=40 {
            let x = (1.0 - (std::f64::consts::PI * f64::from(i) / 40.0).cos()) / 2.0;
            let yt = 5.0
                * t
                * (0.2969 * x.sqrt() - 0.126 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
                    - 0.1036 * x.powi(4));
            let (yc, dy) = if x < p {
                (
                    m / (p * p) * (2.0 * p * x - x * x),
                    2.0 * m / (p * p) * (p - x),
                )
            } else {
                (
                    m / (1.0 - p).powi(2) * (1.0 - 2.0 * p + 2.0 * p * x - x * x),
                    2.0 * m / (1.0 - p).powi(2) * (p - x),
                )
            };
            let th = dy.atan();
            up.push((x - yt * th.sin(), yc + yt * th.cos()));
            lo.push((x + yt * th.sin(), yc - yt * th.cos()));
        }
        up.reverse();
        let pts: Vec<(f64, f64)> = up.into_iter().chain(lo.into_iter().skip(1)).collect();
        let f = foil_params_from_coords(&pts).expect("params");
        approx(f[0], 0.12, 0.004);
        approx(f[1], 0.02, 0.004);
        approx(f[2], 0.4, 0.2);
    }

    #[test]
    fn avl_twist_airfoil_file_and_body_file() {
        let avl = "Twisted\n0.0\n0 0 0.0\n10.0 1.0 10.0\n0.3 0 0\nSURFACE\nWing\n8 1.0\nYDUPLICATE\n0.0\nSECTION\n0 0 0 1.2 2.0\nAFILE\nfoil.dat\nSECTION\n0.2 5 0 0.8 -1.0\nNACA\n0012\nBODY\nFuse\n12 1.0\nBFILE\nfuse.dat\n";
        let files = |n: &str| -> Option<String> {
            match n {
                "foil.dat" => Some(
                    // flat plate with 10 % thickness: a rectangle outline
                    "FOIL\n1 0.05\n0.75 0.05\n0.5 0.05\n0.25 0.05\n0 0.05\n0 -0.05\n0.25 -0.05\n0.5 -0.05\n0.75 -0.05\n1 -0.05\n".to_string(),
                ),
                "fuse.dat" => Some("FUSE\n0 0\n1 0.2\n4 0.5\n8 0.5\n9 0.2\n10 0\n9 -0.2\n8 -0.5\n4 -0.5\n1 -0.2\n0 0\n".to_string()),
                _ => None,
            }
        };
        let im = parse_avl_with(avl, &files).expect("parse");
        let w = &im.surfaces[0];
        assert_eq!(w.role, ImportedRole::Wing);
        approx(w.sections[0].twist, 2.0, 1e-12);
        approx(w.sections[1].twist, -1.0, 1e-12);
        approx(im.wing_twist_deg, -3.0, 1e-12);
        assert_eq!(w.sections[1].foil, Some([0.12, 0.0, 0.4]));
        assert!(w.sections[0].foil.is_some(), "AFILE coordinates were read");
        assert_eq!(im.bodies.len(), 1);
        let b = &im.bodies[0];
        approx(b.sections[0].x, 0.0, 1e-9);
        approx(b.sections.last().unwrap().x, 10.0, 1e-9);
        let mid = &b.sections[6];
        approx(mid.width, 1.0, 1e-6);
        // without the files: noted, not an error
        let im = parse_avl(avl).expect("parse");
        assert!(im.bodies.is_empty());
        assert!(im.notes.iter().any(|n| n.contains("no readable BFILE")));
    }

    #[test]
    fn vsp3_wing_with_airfoils_twist_and_fuselage() {
        let x = r#"<?xml version="1.0"?>
<Vsp_Geometry><Version>3</Version><Vehicle>
<ParmContainer><Name>Vehicle</Name><Settings><LenUnit Value="2" Type="Parm" ID="A"/></Settings></ParmContainer>
<Geom><ParmContainer><Name>MainWing</Name><GeomBase><TypeName>Wing</TypeName></GeomBase>
<XForm><X_Rel_Location Value="2.0"/><Y_Rel_Rotation Value="1.5"/></XForm>
<Sym><Sym_Planar_Flag Value="2"/></Sym>
<XSecSurf>
<XSec_1><Span Value="4"/><Root_Chord Value="2"/><Tip_Chord Value="1"/><Sweep Value="0"/><Sweep_Location Value="0.25"/><Dihedral Value="0"/><Twist Value="-2"/></XSec_1>
<XSecCurve_0><ThickChord Value="0.12"/><Camber Value="0.02"/><CamberLoc Value="0.4"/></XSecCurve_0>
<XSecCurve_1><ThickChord Value="0.09"/><Camber Value="0"/><CamberLoc Value="0.4"/></XSecCurve_1>
</XSecSurf></ParmContainer></Geom>
<Geom><ParmContainer><Name>Body</Name><GeomBase><TypeName>Fuselage</TypeName></GeomBase>
<XForm><X_Rel_Location Value="0"/></XForm><Design><Length Value="8"/></Design>
<XSecSurf>
<XSec_0><XLocPercent Value="0"/><ZLocPercent Value="0"/></XSec_0>
<XSec_1><XLocPercent Value="0.5"/><ZLocPercent Value="0.01"/></XSec_1>
<XSec_2><XLocPercent Value="1"/><ZLocPercent Value="0"/></XSec_2>
<XSecCurve_0><ShapeType>XS_POINT</ShapeType></XSecCurve_0>
<XSecCurve_1><ShapeType>XS_ELLIPSE</ShapeType><Ellipse_Width Value="1.2"/><Ellipse_Height Value="1.4"/></XSecCurve_1>
<XSecCurve_2><ShapeType>XS_POINT</ShapeType></XSecCurve_2>
</XSecSurf></ParmContainer></Geom>
</Vehicle></Vsp_Geometry>"#;
        let m = parse_vsp3(x, "t").expect("parse");
        approx(m.ref_span, 8.0, 1e-9);
        approx(m.ref_area, 2.0 * 4.0 * 1.5, 1e-9);
        let w = &m.surfaces[0];
        approx(w.incidence_deg, 1.5, 1e-12);
        approx(m.wing_twist_deg, -2.0, 1e-12);
        approx(m.wing_tc.unwrap(), 0.105, 1e-9);
        assert_eq!(w.sections[0].airfoil.as_deref(), Some("NACA 2412"));
        assert_eq!(m.bodies.len(), 1);
        let b = &m.bodies[0];
        assert_eq!(b.sections.len(), 3);
        approx(b.sections[1].x, 4.0, 1e-9);
        approx(b.sections[1].width, 1.2, 1e-9);
        approx(b.sections[0].width, 0.0, 1e-9);
    }

    #[test]
    fn vsp3_projected_span_and_reference_values() {
        let x = r#"<Vsp_Geometry><Vehicle>
<ParmContainer><Settings><LenUnit Value="2"/></Settings></ParmContainer>
<ParmContainer><VSPAEROSettings><RefFlag Value="0"/><Sref Value="12"/><bref Value="8"/><cref Value="1.5"/><Xcg Value="2.2"/></VSPAEROSettings></ParmContainer>
<Geom><ParmContainer><Name>W</Name><GeomBase><TypeName>Wing</TypeName></GeomBase>
<Sym><Sym_Planar_Flag Value="2"/></Sym>
<XSec_1><Span Value="4.1231"/><ProjectedSpan Value="4"/><Root_Chord Value="2"/><Tip_Chord Value="1"/><Sweep Value="0"/><Sweep_Location Value="0.25"/><Dihedral Value="14.036"/></XSec_1>
</ParmContainer></Geom></Vehicle></Vsp_Geometry>"#;
        let m = parse_vsp3(x, "t").expect("parse");
        approx(m.ref_span, 8.0, 1e-9);
        approx(m.ref_area, 12.0, 1e-9);
        approx(m.ref_mac, 1.5, 1e-12);
        approx(m.cg_x.unwrap(), 2.2, 1e-12);
        approx(m.surfaces[0].sections[1].z, 1.0, 1e-3);
        approx(m.dihedral_deg, 14.036, 1e-2);
    }

    #[test]
    fn xflr5_twist_foil_tilt_and_body() {
        let x = r#"<explane version="1.0"><Units><length_unit_to_meter>1</length_unit_to_meter></Units>
<Plane><Name>P</Name>
<wing><Name>Main Wing</Name><Type>MAINWING</Type><Position>0,0,0</Position><Tilt_angle>2.0</Tilt_angle><Symetric>true</Symetric>
<Sections>
<Section><y_position>0</y_position><Chord>1.0</Chord><xOffset>0</xOffset><Dihedral>0</Dihedral><Twist>1.0</Twist><Left_Side_FoilName>NACA 2412</Left_Side_FoilName></Section>
<Section><y_position>3</y_position><Chord>0.6</Chord><xOffset>0.2</xOffset><Dihedral>5</Dihedral><Twist>-1.5</Twist><Left_Side_FoilName>NACA 0012</Left_Side_FoilName></Section>
</Sections></wing>
<body><Name>Fuse</Name>
<NURBS_Body>
<frame><Position>0,0,0</Position><Point>0,0</Point><Point>0,0</Point></frame>
<frame><Position>1.0,0,0</Position><Point>0,0.2</Point><Point>0.2,0</Point><Point>0,-0.2</Point></frame>
<frame><Position>3.0,0,0</Position><Point>0,0.3</Point><Point>0.3,0</Point><Point>0,-0.3</Point></frame>
</NURBS_Body></body>
</Plane></explane>"#;
        let m = parse_xflr5(x, "t").expect("parse");
        let w = &m.surfaces[0];
        approx(w.incidence_deg, 2.0, 1e-12);
        approx(m.wing_twist_deg, -2.5, 1e-12);
        approx(m.wing_tc.unwrap(), 0.12, 1e-9);
        assert_eq!(m.bodies.len(), 1);
        approx(m.bodies[0].sections[2].width, 0.6, 1e-9);
        approx(m.bodies[0].sections[2].height, 0.6, 1e-9);
    }
}
