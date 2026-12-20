//! CPACS 3.x writer: the airframe as DLR's Common Parametric Aircraft Configuration Schema XML
//! (`vehicles/aircraft/model`), for exchange with CPACS-based MDO tools (TiGL, PrADO, ...).
//!
//! Content:
//! - `header` (name, version, `cpacsVersion` 3.4, creator, timestamp);
//! - `vehicles/aircraft/model` with `reference` (area, length, point of the main wing: planform
//!   area, mean aerodynamic chord and the quarter-chord point of the MAC);
//! - one `wing` per lifting surface: `symmetry="x-z-plane"` when mirrored, a `transformation`
//!   (translation = root leading edge; rotation x = cant, or 90 deg for a fin), `sections` with one
//!   `element` each (`airfoilUID`, scaling = chord, rotation y = twist + incidence, about the
//!   leading edge, with the translation that reproduces the quarter-chord pivot used by the OML),
//!   `positionings` (`length`, `sweepAngle`, `dihedralAngle`, from the previous section) and
//!   `segments`;
//! - one `fuselage` per body (fuselage, nacelle, boom, pylon, pod: CPACS 3.x has no separate
//!   nacelle for a plain pod): `sections` with one `element` each (`profileUID`, scaling y/z =
//!   width/height, translation z = centre height) and `positionings` along x;
//! - `vehicles/profiles/wingAirfoils` (NACA 4-digit outlines, 40 points per side, as `pointList`)
//!   and `fuselageProfiles` (unit superellipses as `pointList`, one per exponent);
//! - `toolspecific/acd`: what CPACS has no place for here (surface and body roles, incidence,
//!   rotors, landing gear, mass items, ground line). Other tools ignore it; [`crate::import::cpacs`]
//!   uses it to restore roles and incidence.
//!
//! Positioning convention (written and read by this crate): with the offset `d = (dx, dy, dz)` from
//! the previous section (or from the wing origin for the first), `length = |d|`,
//! `dihedralAngle = atan2(dz, dy)` and `sweepAngle = atan2(dx, hypot(dy, dz))`, in degrees.
//!
//! Verification level: structure only. The file is well-formed XML, uIDs are unique and the
//! references (`airfoilUID`, `profileUID`, `fromSectionUID`, segment elements) resolve; the tests
//! read it back through the importer. The official CPACS XSD could not be downloaded in the build
//! container (no access to the DLR-SC repositories), and TiGL/TiXI are not installable there
//! (conda-only, no PyPI wheels), so it has NOT been schema-validated or loaded in TiGL. Rotors,
//! gear and engines are not written as CPACS engine/landing-gear elements for that reason (their
//! exact element sets are not checked); they go to `toolspecific`.

use crate::airfoil;
use crate::model::*;
use std::collections::BTreeMap;
use std::fmt::Write;

/// CPACS version stamp written in the header.
pub const CPACS_VERSION: &str = "3.4";
/// Points per airfoil side (cosine spacing).
pub const AIRFOIL_POINTS: usize = 40;
/// Points of a fuselage profile ring (the first point is repeated to close it).
pub const PROFILE_POINTS: usize = 64;
/// Smallest scaling written for a body section, so a pointed nose does not scale to zero.
pub const MIN_SCALE: f64 = 1e-6;

pub(crate) fn num(v: f64) -> String {
    let s = format!("{:.9}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" || s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

fn esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c if c.is_control() => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

/// A uID usable as an XML id: ASCII letters, digits and `_`, unique within the file.
struct Ids(BTreeMap<String, u32>);
impl Ids {
    fn make(&mut self, base: &str) -> String {
        let mut s: String = base
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) {
            s.insert(0, 'n');
        }
        let n = self.0.entry(s.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            format!("{s}_{n}")
        } else {
            s
        }
    }
}

struct X {
    s: String,
    depth: usize,
}

impl X {
    fn ind(&mut self) {
        for _ in 0..self.depth {
            self.s.push_str("  ");
        }
    }
    fn open(&mut self, tag: &str) {
        self.ind();
        let _ = writeln!(self.s, "<{tag}>");
        self.depth += 1;
    }
    fn close(&mut self, tag: &str) {
        self.depth -= 1;
        self.ind();
        let _ = writeln!(self.s, "</{tag}>");
    }
    fn text(&mut self, tag: &str, v: &str) {
        self.ind();
        let _ = writeln!(self.s, "<{tag}>{}</{tag}>", esc(v));
    }
    fn f(&mut self, tag: &str, v: f64) {
        let t = num(v);
        self.text(tag, &t);
    }
    fn xyz(&mut self, tag: &str, v: [f64; 3]) {
        self.open(tag);
        self.f("x", v[0]);
        self.f("y", v[1]);
        self.f("z", v[2]);
        self.close(tag);
    }
    fn vector(&mut self, tag: &str, v: &[f64]) {
        let t: Vec<String> = v.iter().map(|&a| num(a)).collect();
        self.ind();
        let _ = writeln!(self.s, "<{tag} mapType=\"vector\">{}</{tag}>", t.join(";"));
    }
    fn transformation(&mut self, scaling: [f64; 3], rotation: [f64; 3], translation: [f64; 3]) {
        self.open("transformation");
        self.xyz("scaling", scaling);
        self.xyz("rotation", rotation);
        self.xyz("translation", translation);
        self.close("transformation");
    }
}

/// Positioning angles `(length, sweep_deg, dihedral_deg)` of the offset `d` (see the module docs).
pub(crate) fn positioning_of(d: V3) -> (f64, f64, f64) {
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let dih = d[2].atan2(d[1]).to_degrees();
    let sweep = d[0].atan2(d[1].hypot(d[2])).to_degrees();
    (len, sweep, dih)
}

/// Shift of the leading edge when a section of chord `c` is twisted by `tw_deg` (nose up) about
/// its quarter chord instead of its leading edge: `(dx, dz)`.
pub(crate) fn pivot_shift(c: f64, tw_deg: f64) -> (f64, f64) {
    let t = tw_deg.to_radians();
    (0.25 * c * (1.0 - t.cos()), 0.25 * c * t.sin())
}

fn key(v: f64) -> i64 {
    (v * 1e4).round() as i64
}

/// Write the CPACS file. `timestamp` is the ISO 8601 time for the header (the caller supplies it so
/// the output is reproducible).
pub fn cpacs(a: &Airframe, timestamp: &str) -> String {
    let mut ids = Ids(BTreeMap::new());
    let mut x = X {
        s: String::new(),
        depth: 0,
    };
    x.s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    x.open("cpacs");
    x.open("header");
    x.text("name", &a.name);
    x.text("description", "Airframe exported by AVIDES (acd oml)");
    x.text("creator", "AVIDES acd-oml");
    x.text("timestamp", timestamp);
    x.text("version", env!("CARGO_PKG_VERSION"));
    x.text("cpacsVersion", CPACS_VERSION);
    x.close("header");
    x.open("vehicles");

    // Airfoils: one NACA 4-digit per distinct (thickness, camber, camber position).
    let mut airfoils: BTreeMap<(i64, i64, i64), (String, [f64; 3])> = BTreeMap::new();
    // Real airfoils (library, file or NACA 5-digit): one entry per distinct shape.
    let mut real: Vec<(String, airfoil::Profile)> = Vec::new();
    let mut wing_ids = Vec::new();
    for s in &a.surfaces {
        let uid = ids.make(&s.name);
        let mut sec_af = Vec::new();
        for (si, sec) in s.sections.iter().enumerate() {
            if s.profiles.len() == s.sections.len() {
                let p = &s.profiles[si];
                let at = match real.iter().position(|(_, q)| q == p) {
                    Some(i) => i,
                    None => {
                        let slug: String = p
                            .name
                            .chars()
                            .map(|c| {
                                if c.is_alphanumeric() {
                                    c.to_ascii_lowercase()
                                } else {
                                    '_'
                                }
                            })
                            .collect();
                        real.push((
                            format!("airfoil_{:04}_{slug}", airfoils.len() + real.len() + 1),
                            p.clone(),
                        ));
                        real.len() - 1
                    }
                };
                sec_af.push(real[at].0.clone());
                continue;
            }
            let k = (key(sec.tc), key(sec.camber), key(sec.camber_pos));
            let n = airfoils.len();
            let e = airfoils.entry(k).or_insert_with(|| {
                (
                    format!(
                        "naca_{:04}_{}",
                        n + 1,
                        key_name(sec.tc, sec.camber, sec.camber_pos)
                    ),
                    [sec.tc, sec.camber, sec.camber_pos],
                )
            });
            sec_af.push(e.0.clone());
        }
        wing_ids.push((uid, sec_af));
    }
    // uIDs of the airfoils must not collide with other uIDs: reserve them.
    for (uid, _) in airfoils.values() {
        ids.make(uid);
    }
    for (uid, _) in &real {
        ids.make(uid);
    }
    let mut profiles: BTreeMap<i64, (String, f64)> = BTreeMap::new();
    for b in &a.bodies {
        for sec in &b.sections {
            let k = key(sec.n);
            if let std::collections::btree_map::Entry::Vacant(e) = profiles.entry(k) {
                let uid = ids.make(&format!("profile_superellipse_n{}", num(sec.n)));
                e.insert((uid, sec.n));
            }
        }
    }

    x.open("aircraft");
    x.ind();
    let _ = writeln!(x.s, "<model uID=\"{}\">", ids.make("model"));
    x.depth += 1;
    x.text("name", &a.name);
    if let Some(w) = a.surface(SurfaceRole::Wing).or(a.surfaces.first()) {
        let (mac, _, xle) = w.mac();
        x.open("reference");
        x.f("area", w.area());
        x.f("length", mac);
        x.xyz(
            "point",
            [w.root_le[0] + xle + 0.25 * mac, w.root_le[1], w.root_le[2]],
        );
        x.close("reference");
    }

    if !a.bodies.is_empty() {
        x.open("fuselages");
        for b in &a.bodies {
            write_body(&mut x, &mut ids, b, &profiles);
        }
        x.close("fuselages");
    }
    if !a.surfaces.is_empty() {
        x.open("wings");
        for (s, (uid, af)) in a.surfaces.iter().zip(&wing_ids) {
            write_wing(&mut x, &mut ids, s, uid, af);
        }
        x.close("wings");
    }
    x.close("model");
    x.close("aircraft");

    x.open("profiles");
    x.open("wingAirfoils");
    for (uid, [t, m, p]) in airfoils.values() {
        x.ind();
        let _ = writeln!(x.s, "<wingAirfoil uID=\"{uid}\">");
        x.depth += 1;
        x.text("name", &airfoil::designation(*t, *m, *p));
        x.text(
            "description",
            &format!(
                "NACA 4-digit outline, t/c {}, camber {} at {} chord",
                num(*t),
                num(*m),
                num(*p)
            ),
        );
        let pts = airfoil::outline(*t, *m, *p, AIRFOIL_POINTS);
        x.open("pointList");
        x.vector("x", &pts.iter().map(|q| q[0]).collect::<Vec<_>>());
        x.vector("y", &vec![0.0; pts.len()]);
        x.vector("z", &pts.iter().map(|q| q[1]).collect::<Vec<_>>());
        x.close("pointList");
        x.close("wingAirfoil");
    }
    for (uid, p) in &real {
        x.ind();
        let _ = writeln!(x.s, "<wingAirfoil uID=\"{uid}\">");
        x.depth += 1;
        x.text("name", &p.name);
        x.text(
            "description",
            &format!("Section coordinates, t/c {}", num(p.thickness())),
        );
        let pts = p.outline(AIRFOIL_POINTS);
        x.open("pointList");
        x.vector("x", &pts.iter().map(|q| q[0]).collect::<Vec<_>>());
        x.vector("y", &vec![0.0; pts.len()]);
        x.vector("z", &pts.iter().map(|q| q[1]).collect::<Vec<_>>());
        x.close("pointList");
        x.close("wingAirfoil");
    }
    x.close("wingAirfoils");
    if !profiles.is_empty() {
        x.open("fuselageProfiles");
        for (uid, n) in profiles.values() {
            x.ind();
            let _ = writeln!(x.s, "<fuselageProfile uID=\"{uid}\">");
            x.depth += 1;
            x.text("name", &format!("superellipse n={}", num(*n)));
            let ring = superellipse_ring(*n);
            x.open("pointList");
            x.vector("x", &vec![0.0; ring.len()]);
            x.vector("y", &ring.iter().map(|q| q[0]).collect::<Vec<_>>());
            x.vector("z", &ring.iter().map(|q| q[1]).collect::<Vec<_>>());
            x.close("pointList");
            x.close("fuselageProfile");
        }
        x.close("fuselageProfiles");
    }
    x.close("profiles");
    x.close("vehicles");
    write_toolspecific(&mut x, a, &wing_ids);
    x.close("cpacs");
    x.s
}

fn key_name(t: f64, m: f64, p: f64) -> String {
    airfoil::designation(t, m, p)
        .replace(' ', "")
        .to_lowercase()
}

/// Unit-size superellipse ring (width 1, height 1) in (y, z), `PROFILE_POINTS` points plus the
/// first repeated; point `k` is at parameter angle `2 pi k / PROFILE_POINTS`.
pub(crate) fn superellipse_ring(n: f64) -> Vec<[f64; 2]> {
    let e = 2.0 / n.max(1.0);
    let mut v: Vec<[f64; 2]> = (0..PROFILE_POINTS)
        .map(|k| {
            let th = std::f64::consts::TAU * k as f64 / PROFILE_POINTS as f64;
            let (s, c) = th.sin_cos();
            [
                0.5 * c.signum() * c.abs().powf(e),
                0.5 * s.signum() * s.abs().powf(e),
            ]
        })
        .collect();
    v.push(v[0]);
    v
}

fn write_wing(x: &mut X, ids: &mut Ids, s: &Surface, uid: &str, af: &[String]) {
    x.ind();
    let _ = writeln!(
        x.s,
        "<wing uID=\"{uid}\"{}>",
        if s.symmetric {
            " symmetry=\"x-z-plane\""
        } else {
            ""
        }
    );
    x.depth += 1;
    x.text("name", &s.name);
    let rot_x = if s.vertical { 90.0 } else { s.cant_deg };
    x.transformation([1.0, 1.0, 1.0], [rot_x, 0.0, s.yaw_deg], s.root_le);
    let sec_uids: Vec<String> = (0..s.sections.len())
        .map(|i| ids.make(&format!("{uid}_sec{}", i + 1)))
        .collect();
    let el_uids: Vec<String> = (0..s.sections.len())
        .map(|i| ids.make(&format!("{uid}_sec{}_el1", i + 1)))
        .collect();
    x.open("sections");
    for (i, sec) in s.sections.iter().enumerate() {
        x.ind();
        let _ = writeln!(x.s, "<section uID=\"{}\">", sec_uids[i]);
        x.depth += 1;
        x.text("name", &format!("{} section {}", s.name, i + 1));
        x.transformation([1.0; 3], [0.0; 3], [0.0; 3]);
        x.open("elements");
        x.ind();
        let _ = writeln!(x.s, "<element uID=\"{}\">", el_uids[i]);
        x.depth += 1;
        x.text("name", &format!("{} element {}", s.name, i + 1));
        x.text("airfoilUID", &af[i]);
        let tw = sec.twist + s.incidence_deg;
        let (dx, dz) = pivot_shift(sec.chord, tw);
        x.transformation(
            [sec.chord, sec.chord, sec.chord],
            [0.0, tw, 0.0],
            [dx, 0.0, dz],
        );
        x.close("element");
        x.close("elements");
        x.close("section");
    }
    x.close("sections");
    x.open("positionings");
    let mut prev = [0.0; 3];
    for (i, sec) in s.sections.iter().enumerate() {
        let here = [sec.x_le, sec.y, sec.z];
        let d = [here[0] - prev[0], here[1] - prev[1], here[2] - prev[2]];
        let (len, sw, dh) = positioning_of(d);
        x.ind();
        let _ = writeln!(
            x.s,
            "<positioning uID=\"{}\">",
            ids.make(&format!("{uid}_pos{}", i + 1))
        );
        x.depth += 1;
        x.text("name", &format!("{} positioning {}", s.name, i + 1));
        x.f("length", len);
        x.f("sweepAngle", sw);
        x.f("dihedralAngle", dh);
        if i > 0 {
            x.text("fromSectionUID", &sec_uids[i - 1]);
        }
        x.text("toSectionUID", &sec_uids[i]);
        x.close("positioning");
        prev = here;
    }
    x.close("positionings");
    x.open("segments");
    for i in 1..s.sections.len() {
        x.ind();
        let _ = writeln!(
            x.s,
            "<segment uID=\"{}\">",
            ids.make(&format!("{uid}_seg{i}"))
        );
        x.depth += 1;
        x.text("name", &format!("{} segment {i}", s.name));
        x.text("fromElementUID", &el_uids[i - 1]);
        x.text("toElementUID", &el_uids[i]);
        x.close("segment");
    }
    x.close("segments");
    x.close("wing");
}

fn write_body(x: &mut X, ids: &mut Ids, b: &Body, profiles: &BTreeMap<i64, (String, f64)>) {
    let uid = ids.make(&b.name);
    x.ind();
    let _ = writeln!(
        x.s,
        "<fuselage uID=\"{uid}\"{}>",
        if b.symmetric {
            " symmetry=\"x-z-plane\""
        } else {
            ""
        }
    );
    x.depth += 1;
    x.text("name", &b.name);
    x.transformation([1.0; 3], [0.0; 3], [b.x_start(), b.y, 0.0]);
    let sec_uids: Vec<String> = (0..b.sections.len())
        .map(|i| ids.make(&format!("{uid}_sec{}", i + 1)))
        .collect();
    let el_uids: Vec<String> = (0..b.sections.len())
        .map(|i| ids.make(&format!("{uid}_sec{}_el1", i + 1)))
        .collect();
    x.open("sections");
    for (i, sec) in b.sections.iter().enumerate() {
        x.ind();
        let _ = writeln!(x.s, "<section uID=\"{}\">", sec_uids[i]);
        x.depth += 1;
        x.text("name", &format!("{} section {}", b.name, i + 1));
        x.transformation([1.0; 3], [0.0; 3], [0.0; 3]);
        x.open("elements");
        x.ind();
        let _ = writeln!(x.s, "<element uID=\"{}\">", el_uids[i]);
        x.depth += 1;
        x.text("name", &format!("{} element {}", b.name, i + 1));
        x.text("profileUID", &profiles[&key(sec.n)].0);
        x.transformation(
            [1.0, sec.width.max(MIN_SCALE), sec.height.max(MIN_SCALE)],
            [0.0; 3],
            [0.0, 0.0, sec.zc],
        );
        x.close("element");
        x.close("elements");
        x.close("section");
    }
    x.close("sections");
    x.open("positionings");
    let mut prev = b.x_start();
    for (i, sec) in b.sections.iter().enumerate() {
        x.ind();
        let _ = writeln!(
            x.s,
            "<positioning uID=\"{}\">",
            ids.make(&format!("{uid}_pos{}", i + 1))
        );
        x.depth += 1;
        x.text("name", &format!("{} positioning {}", b.name, i + 1));
        // CPACS (and TiGL) measure a positioning like a wing's: sweep from the y axis, so a step
        // along +x is a sweep of 90 degrees
        let (len, sw, dh) = positioning_of([sec.x - prev, 0.0, 0.0]);
        x.f("length", len);
        x.f("sweepAngle", if len > 0.0 { sw } else { 0.0 });
        x.f("dihedralAngle", dh);
        if i > 0 {
            x.text("fromSectionUID", &sec_uids[i - 1]);
        }
        x.text("toSectionUID", &sec_uids[i]);
        x.close("positioning");
        prev = sec.x;
    }
    x.close("positionings");
    x.open("segments");
    for i in 1..b.sections.len() {
        x.ind();
        let _ = writeln!(
            x.s,
            "<segment uID=\"{}\">",
            ids.make(&format!("{uid}_seg{i}"))
        );
        x.depth += 1;
        x.text("name", &format!("{} segment {i}", b.name));
        x.text("fromElementUID", &el_uids[i - 1]);
        x.text("toElementUID", &el_uids[i]);
        x.close("segment");
    }
    x.close("segments");
    x.close("fuselage");
}

fn role_wing(r: SurfaceRole) -> &'static str {
    match r {
        SurfaceRole::Wing => "wing",
        SurfaceRole::Canard => "canard",
        SurfaceRole::HorizontalTail => "horizontal_tail",
        SurfaceRole::VerticalTail => "vertical_tail",
        SurfaceRole::VTail => "v_tail",
        SurfaceRole::RearWing => "rear_wing",
        SurfaceRole::Winglet => "winglet",
    }
}

fn role_body(r: BodyRole) -> &'static str {
    match r {
        BodyRole::Fuselage => "fuselage",
        BodyRole::Nacelle => "nacelle",
        BodyRole::Boom => "boom",
        BodyRole::Pylon => "pylon",
        BodyRole::Pod => "pod",
    }
}

fn write_toolspecific(x: &mut X, a: &Airframe, wings: &[(String, Vec<String>)]) {
    x.open("toolspecific");
    x.open("acd");
    x.f("groundZ", a.ground_z);
    x.open("surfaces");
    for (s, (uid, _)) in a.surfaces.iter().zip(wings) {
        x.ind();
        let _ = writeln!(
            x.s,
            "<surface wing=\"{uid}\" role=\"{}\" incidenceDeg=\"{}\" vertical=\"{}\"/>",
            role_wing(s.role),
            num(s.incidence_deg),
            s.vertical
        );
    }
    x.close("surfaces");
    x.open("bodies");
    // Body uIDs were made in order from the names; recompute them the same way is not possible
    // without the registry, so the body is keyed by name (unique per airframe in practice).
    for b in &a.bodies {
        x.ind();
        let _ = writeln!(
            x.s,
            "<body name=\"{}\" role=\"{}\"/>",
            esc(&b.name),
            role_body(b.role)
        );
    }
    x.close("bodies");
    x.open("rotors");
    for r in &a.rotors {
        x.ind();
        let _ = writeln!(
            x.s,
            "<rotor name=\"{}\" radius=\"{}\" blades=\"{}\" hub=\"{};{};{}\" axisHover=\"{};{};{}\" axisCruise=\"{};{};{}\"/>",
            esc(&r.name), num(r.radius), r.blades,
            num(r.hub[0]), num(r.hub[1]), num(r.hub[2]),
            num(r.axis_hover[0]), num(r.axis_hover[1]), num(r.axis_hover[2]),
            num(r.axis_cruise[0]), num(r.axis_cruise[1]), num(r.axis_cruise[2]),
        );
    }
    x.close("rotors");
    x.open("gear");
    for g in &a.gear {
        x.ind();
        let _ = writeln!(
            x.s,
            "<leg name=\"{}\" attach=\"{};{};{}\" wheel=\"{};{};{}\" tireDiameter=\"{}\" tireWidth=\"{}\" wheels=\"{}\" symmetric=\"{}\"/>",
            esc(&g.name),
            num(g.attach[0]), num(g.attach[1]), num(g.attach[2]),
            num(g.wheel[0]), num(g.wheel[1]), num(g.wheel[2]),
            num(g.tire_diameter), num(g.tire_width), g.wheels, g.symmetric
        );
    }
    x.close("gear");
    x.open("masses");
    for m in &a.masses {
        x.ind();
        let _ = writeln!(
            x.s,
            "<item name=\"{}\" group=\"{}\" mass=\"{}\" x=\"{}\" y=\"{}\" z=\"{}\"/>",
            esc(&m.name),
            esc(&m.group),
            num(m.mass),
            num(m.x),
            num(m.y),
            num(m.z)
        );
    }
    x.close("masses");
    x.close("acd");
    x.close("toolspecific");
}

/// Current UTC time as ISO 8601 (`2026-12-13T17:25:00Z`) for the CPACS header.
pub fn iso_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// What the TiGL hook needs from an airframe: the CPACS file ([`cpacs`]) and the AVIDES numbers
/// to compare TiGL's geometry with. Surfaces and bodies are listed in the order the CPACS file
/// writes its `wing` and `fuselage` elements, which is the order TiGL numbers them in.
pub fn geometry_case(a: &Airframe, timestamp: &str) -> acd_tools::tools::tigl::GeometryCase {
    use acd_tools::tools::tigl::{BodyRef, GeometryCase, SurfaceRef};
    GeometryCase {
        cpacs_xml: cpacs(a, timestamp),
        surfaces: a
            .surfaces
            .iter()
            .map(|s| SurfaceRef {
                name: s.name.clone(),
                symmetric: s.symmetric,
                // AVIDES's area is the projected area of the lateral span `y` (wings, tails); a
                // fin or a canted V-tail measures `y` along the surface itself
                true_area: s.vertical || s.cant_deg.abs() > 1e-9,
                area_m2: s.area(),
                span_m: s.span(),
            })
            .collect(),
        bodies: a
            .bodies
            .iter()
            .map(|b| BodyRef {
                name: b.name.clone(),
                length_m: b.length(),
                volume_m3: b.volume(),
            })
            .collect(),
    }
}

/// Lay out the airframe of a solved project like `acd oml` does and return its
/// [`geometry_case`] (the `[oml]` table of the project applies; the header time is now).
pub fn project_geometry_case(
    p: &acd_core::Project,
    sol: &acd_core::Solution,
) -> Result<acd_tools::tools::tigl::GeometryCase, String> {
    let ov = crate::Overrides::from_project(p)?;
    let inp = crate::OmlInputs::from_solution(p, sol, ov).ok_or(
        "no feasible design point: cannot lay out an airframe for the TiGL export (run `acd run` for details)",
    )?;
    let d = crate::design::design(&inp);
    Ok(geometry_case(&d.airframe, &iso_now()))
}
