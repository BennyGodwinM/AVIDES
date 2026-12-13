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
    let lower = file_name.to_ascii_lowercase();
    let stem = std::path::Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imported model");
    if lower.ends_with(".avl") {
        parse_avl(text)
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
    import_text(&name, &String::from_utf8_lossy(&bytes))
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
}

/// One lifting surface: sections, whether it is mirrored about y = 0, whether it stands up.
#[derive(Clone, Debug)]
struct Surf {
    name: String,
    secs: Vec<Sec>,
    mirrored: bool,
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
    name: String,
    format: ModelFormat,
    experimental: bool,
    surfs: &[Surf],
    header: Option<(f64, f64, f64)>,
    cg_x: Option<f64>,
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
        .max_by(|a, b| a.1 .1.area.total_cmp(&b.1 .1.area))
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
    for (s, p) in items {
        let slot = if p.vertical { &mut vtail } else { &mut htail };
        let ahead = !p.vertical && quarter(&p) < wq;
        if ahead {
            notes.push(format!(
                "surface '{}' is ahead of the wing (canard): ignored, not used as a horizontal tail",
                s.name
            ));
            continue;
        }
        match slot {
            Some((ps, pp)) if pp.area >= p.area => notes.push(format!(
                "extra {} surface '{}' ({:.3} m2) ignored; '{}' is used",
                if p.vertical { "vertical" } else { "horizontal" },
                s.name,
                p.area,
                ps.name
            )),
            Some((ps, _)) => {
                notes.push(format!(
                    "extra {} surface '{}' ignored; '{}' is used",
                    if p.vertical { "vertical" } else { "horizontal" },
                    ps.name,
                    s.name
                ));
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
            })
            .collect()
    };
    let cg_frac = cg_x.map(|x| (x - wp.x_mac_le) / wp.mac);
    Ok(ImportedModel {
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

/// Parse an AVL geometry file.
///
/// Reads the header (Sref Cref Bref, Xref as the CG), `SURFACE` blocks with `SECTION`,
/// `NACA`/`AFILE`, `YDUPLICATE`, `SCALE`, `TRANSLATE`, `ANGLE` and the header Y-symmetry flag.
/// Bodies, controls, design variables, `CLAF`/`CDCL`, `INDEX`, `COMPONENT`, `NOWAKE`, `NOALBE`,
/// `NOLOAD` and Ainc/section twist are ignored and listed in the notes.
pub fn parse_avl(text: &str) -> Result<ImportedModel, ImportError> {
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
    }
    let mut surfs: Vec<Surf> = Vec::new();
    let mut cur: Option<Cur> = None;
    let mut in_body = false;
    let mut ignored: std::collections::BTreeSet<String> = Default::default();
    let mut next_naca_airfoil: Option<String> = None; // airfoil of the section just read

    fn finish(cur: &mut Option<Cur>, surfs: &mut Vec<Surf>, iysym: i32) {
        if let Some(c) = cur.take() {
            let secs = c
                .secs
                .into_iter()
                .map(|s| Sec {
                    x: s.x * c.scale[0] + c.trans[0],
                    y: s.y * c.scale[1] + c.trans[1],
                    z: s.z * c.scale[2] + c.trans[2],
                    chord: s.chord * c.scale[0],
                    airfoil: s.airfoil,
                })
                .collect();
            surfs.push(Surf {
                name: c.name,
                secs,
                mirrored: c.ydup || iysym != 0,
            });
        }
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
            "SURF" => {
                finish(&mut cur, &mut surfs, iysym);
                in_body = false;
                let nm = it.next().unwrap_or("surface").to_string();
                it.next(); // Nchord Cspace [Nspan Sspace]
                cur = Some(Cur {
                    name: nm,
                    secs: Vec::new(),
                    ydup: false,
                    scale: [1.0; 3],
                    trans: [0.0; 3],
                });
            }
            "BODY" => {
                finish(&mut cur, &mut surfs, iysym);
                in_body = true;
                let nm = it.next().unwrap_or("body");
                notes.push(format!("body '{nm}' ignored (fuselages are not read)"));
            }
            _ if in_body => {}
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
                if v.get(4).is_some_and(|a| a.abs() > 1e-9) {
                    ignored.insert("section Ainc (twist)".into());
                }
                c.secs.push(Sec {
                    x: v[0],
                    y: v[1],
                    z: v[2],
                    chord: v[3],
                    airfoil: None,
                });
                next_naca_airfoil = None;
            }
            "NACA" => {
                let code = it
                    .next()
                    .and_then(|c| c.split_whitespace().next())
                    .unwrap_or("");
                next_naca_airfoil = Some(format!("NACA {code}"));
                if let Some(s) = cur.as_mut().and_then(|c| c.secs.last_mut()) {
                    s.airfoil = next_naca_airfoil.clone();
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
                if let Some(s) = cur.as_mut().and_then(|c| c.secs.last_mut()) {
                    s.airfoil = Some(f.to_string());
                }
            }
            "AIRF" => {
                while it
                    .peek()
                    .is_some_and(|n| !n.chars().next().is_some_and(|c| c.is_alphabetic()))
                {
                    it.next();
                }
                ignored.insert("AIRFOIL coordinate sections".into());
                if let Some(s) = cur.as_mut().and_then(|c| c.secs.last_mut()) {
                    s.airfoil = Some("custom coordinates".into());
                }
            }
            "ANGL" => {
                it.next();
                ignored.insert("ANGLE (surface incidence)".into());
            }
            "CONT" | "DESI" | "CLAF" | "CDCL" | "INDE" | "COMP" | "BFIL" => {
                it.next();
                ignored.insert(
                    match key.as_str() {
                        "CONT" => "CONTROL surfaces",
                        "DESI" => "DESIGN variables",
                        "CLAF" => "CLAF lift-slope factors",
                        "CDCL" => "CDCL drag polars",
                        "INDE" => "INDEX",
                        "COMP" => "COMPONENT",
                        _ => "BFILE",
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
    let _ = next_naca_airfoil;
    finish(&mut cur, &mut surfs, iysym);
    for i in ignored {
        notes.push(format!("ignored: {i}"));
    }
    if surfs.is_empty() {
        return Err(perr(F, "no SURFACE block found"));
    }
    assemble(
        name,
        ModelFormat::Avl,
        false,
        &surfs,
        Some((sref, cref, bref)),
        Some(xref),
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
        if child_num(w, "Tilt_angle").is_some_and(|t| t.abs() > 1e-9) {
            notes.push(format!("wing '{wname}': Tilt_angle ignored"));
        }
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
            if child_num(s, "Twist").is_some_and(|t| t.abs() > 1e-9) {
                notes.push(format!("wing '{wname}': section twist ignored"));
            }
            let foil = child_text(s, "Left_Side_FoilName").filter(|f| !f.is_empty());
            let (y_s, z_s) = if is_fin { (0.0, z + y) } else { (y, z) };
            secs.push(Sec {
                x: px * k + xo,
                y: y_s,
                z: z_s,
                chord,
                airfoil: foil.map(str::to_string),
            });
        }
        if is_fin {
            notes.push(format!("fin '{wname}': span measured upward from its root"));
        }
        surfs.push(Surf {
            name: wname,
            secs,
            mirrored: sym && !is_fin,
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
    if find_desc(plane, "has_body")
        .and_then(|n| n.text())
        .is_some_and(|t| t.trim().eq_ignore_ascii_case("true"))
        || find_desc(plane, "body").is_some()
    {
        notes.push("fuselage body ignored".into());
    }
    notes.push(
        "ignored: polars, analyses, flap/control settings, panel distributions, wing-level inertia"
            .into(),
    );
    assemble(name, ModelFormat::Xflr5, true, &surfs, None, cg_x, notes)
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

/// Parse an OpenVSP `.vsp3` file.
///
/// EXPERIMENTAL. Finds every `Geom` whose type is Wing, reads its section groups (the elements
/// holding `Root_Chord`, `Tip_Chord`, `Span`, `Sweep`, `Sweep_Location`, `Dihedral`), the
/// symmetry flag `Sym_Planar_Flag` (bit 2 = XZ plane), the location `X_Rel_Location` /
/// `Z_Rel_Location` and the rotation `X_Rel_Rotation` (a wing rotated about 90 degrees is a
/// vertical tail). Parameters are found by name, so the exact nesting does not matter. The
/// model length unit `LenUnit` is applied when present.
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
    let mut model_name = default_name.to_string();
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
        let vertical = (45.0..=135.0).contains(&xrot.abs());
        let x0 = vsp_parm_deep(g, "X_Rel_Location")
            .or_else(|| vsp_parm_deep(g, "X_Location"))
            .unwrap_or(0.0)
            * k;
        let z0 = vsp_parm_deep(g, "Z_Rel_Location")
            .or_else(|| vsp_parm_deep(g, "Z_Location"))
            .unwrap_or(0.0)
            * k;
        let first = sections[0];
        let c_root = vsp_parm(first, "Root_Chord").unwrap_or(0.0) * k;
        let mut secs = vec![Sec {
            x: x0,
            y: 0.0,
            z: z0,
            chord: c_root,
            airfoil: None,
        }];
        let (mut s_cum, mut x, mut z, mut c_prev) = (0.0, x0, 0.0, c_root);
        for sec in &sections {
            let span = vsp_parm(*sec, "Span").unwrap_or(0.0) * k;
            let tip = vsp_parm(*sec, "Tip_Chord").unwrap_or(c_prev / k) * k;
            let sweep = vsp_parm(*sec, "Sweep").unwrap_or(0.0).to_radians();
            let sl = vsp_parm(*sec, "Sweep_Location").unwrap_or(0.25);
            let dih = vsp_parm(*sec, "Dihedral").unwrap_or(0.0).to_radians();
            // Span is the panel length in its own plane; the projection onto the span axis is
            // Span cos(dihedral) for a wing (the fin has its dihedral about the same axis)
            let proj = if vertical { span } else { span * dih.cos() };
            x += sl * c_prev + proj * sweep.tan() - sl * tip;
            s_cum += proj;
            z += if vertical { 0.0 } else { span * dih.sin() };
            let (y_s, z_s) = if vertical {
                (0.0, s_cum + z0)
            } else {
                (s_cum, z0 + z)
            };
            secs.push(Sec {
                x,
                y: y_s,
                z: z_s,
                chord: tip,
                airfoil: None,
            });
            c_prev = tip;
        }
        let nsec = secs.len();
        if let Some(a) = vsp_parm_deep(g, "TotalSpan") {
            notes.push(format!(
                "wing '{gname}': file TotalSpan {:.3} (model units); recomputed from the sections",
                a
            ));
        }
        notes.push(format!(
            "wing '{gname}': airfoil shapes (XSecCurve) not read, twist ignored ({nsec} sections)"
        ));
        if gname != "wing" && model_name == default_name {
            model_name = default_name.to_string();
        }
        surfs.push(Surf {
            name: gname,
            secs,
            mirrored: mirrored && !vertical,
        });
    }
    if surfs.is_empty() {
        return Err(perr(F, "no Wing geometry with section parameters found"));
    }
    notes
        .push("ignored: fuselages, pods, propellers, subsurfaces, materials, VSPAERO setup".into());
    notes.push("CG not stored in .vsp3 (set cg_frac_mac yourself)".into());
    assemble(
        model_name,
        ModelFormat::Vsp3,
        true,
        &surfs,
        None,
        None,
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
name = "Takeoff 1500 ft (PLACEHOLDER)"
type = "takeoff_roll"
altitude = "0 ft"
distance = "1500 ft"
mu = 0.04
beta = 1.0

[[constraints]]
name = "Landing 1500 ft (PLACEHOLDER)"
type = "landing_roll"
altitude = "0 ft"
distance = "1500 ft"
decel_g = 0.3
beta = 0.95

[[constraints]]
name = "Stall 55 kt (PLACEHOLDER)"
type = "stall"
altitude = "0 ft"
speed = "55 kt"
beta = 1.0

[[constraints]]
name = "Cruise 135 kt at 8000 ft (PLACEHOLDER)"
type = "cruise"
altitude = "8000 ft"
speed = "135 kt"
beta = 0.95

[[constraints]]
name = "Initial climb 800 ft/min (PLACEHOLDER)"
type = "climb"
altitude = "0 ft"
speed = "75 kt"
rate = "800 ft/min"
beta = 1.0
cdr = 0.012

[[constraints]]
name = "Service ceiling 15 kft (PLACEHOLDER)"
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

/// Starter project text: sizing part copied from `examples/class_light.toml` (all PLACEHOLDER),
/// `[tools.inputs]` and `[stability]` from the imported geometry.
pub fn to_project_toml(m: &ImportedModel) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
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
        assert!(im.notes.iter().any(|n| n.contains("ANGLE")));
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
}
