//! OpenVSP `.vsp3` writer: the airframe as an OpenVSP 3 XML geometry file that OpenVSP can open
//! directly (File > Open), in place of running the [`super::vsp`] script.
//!
//! One `Geom` per lifting surface (`Wing`), body (`Fuselage`) and rotor (`Propeller`), written
//! with the same parameter names and values the `.vspscript` sets: `XForm` (`X_Rel_Location`,
//! `Y_Rel_Rotation`, ...), `Sym` (`Sym_Planar_Flag`), one `XSec_i` group per wing panel
//! (`Span`, `Root_Chord`, `Tip_Chord`, `Sweep`, `Sweep_Location`, `Dihedral`, `Twist`,
//! `Twist_Location`, `ProjectedSpan` (`Span` is the length in the panel's own plane), plus the derived `Area`, `Aspect`, `Taper` so any driver group gives the same
//! panel), `XSecCurve_i` groups for the airfoil (`ThickChord`, `Camber`, `CamberLoc`) and the body
//! sections (`Super_Width`, `Super_Height`, `Super_M`, `Super_N`, `Ellipse_Width`,
//! `Ellipse_Height`, `XLocPercent`, `ZLocPercent`, `Length`). Every parameter is an element named
//! after the parameter with `Value`, `Type="Parm"` and a 10-letter `ID` attribute, as in files
//! written by OpenVSP. Lengths are metres (`LenUnit` 2), angles degrees.
//!
//! Verification level: structure only. The file is well-formed XML, ids are unique, and the
//! values are checked against the model in the tests; the acd importer reads it back. It has
//! NOT been opened in OpenVSP (not installable in the build container), so the exact element
//! nesting, the version stamp and the enumerations (`Type`/driver group/airfoil shape ids, which
//! are written as names, not OpenVSP's internal ids) follow the public documentation and the
//! structure of files seen in the OpenVSP examples as far as known. If OpenVSP refuses the file,
//! run the `.vspscript` instead (it uses the documented scripting API) and let OpenVSP write the
//! `.vsp3` itself. With blade data the blade distributions are written as XML comments inside the
//! Propeller geom (not as OpenVSP curve elements); the script carries them as `SetPCurve` calls.
//! Landing gear, compartments and mass items have no geometry here.

use crate::airfoil;
use crate::model::*;
use std::fmt::Write;

fn num(v: f64) -> String {
    let s = format!("{:.9}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" || s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

fn xml(s: &str) -> String {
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

struct X {
    s: String,
    depth: usize,
    ids: u64,
}

impl X {
    fn ind(&mut self) {
        for _ in 0..self.depth {
            self.s.push('\t');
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
        let _ = writeln!(self.s, "<{tag}>{}</{tag}>", xml(v));
    }
    /// Next unique 10-letter id (A-Z), a fixed scramble of a counter.
    fn id(&mut self) -> String {
        self.ids += 1;
        let mut v = self
            .ids
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .rotate_left(17)
            .wrapping_add(self.ids);
        let mut o = String::with_capacity(10);
        for _ in 0..10 {
            o.push((b'A' + (v % 26) as u8) as char);
            v /= 26;
        }
        o
    }
    fn parm(&mut self, name: &str, v: f64) {
        let id = self.id();
        self.ind();
        let _ = writeln!(
            self.s,
            "<{name} Value=\"{}\" Type=\"Parm\" ID=\"{id}\"/>",
            num(v)
        );
    }
    fn parm_group(&mut self, group: &str, parms: &[(&str, f64)]) {
        self.open(group);
        for (n, v) in parms {
            self.parm(n, *v);
        }
        self.close(group);
    }
    fn geom(&mut self, name: &str, type_name: &str, f: impl FnOnce(&mut X)) {
        self.open("Geom");
        self.open("ParmContainer");
        let id = self.id();
        self.text("ID", &id);
        self.text("Name", name);
        self.open("GeomBase");
        self.text("TypeName", type_name);
        self.text("ParentID", "NONE");
        self.close("GeomBase");
        f(self);
        self.close("ParmContainer");
        self.close("Geom");
    }
}

fn xform(x: &mut X, loc: V3, rot: [f64; 3]) {
    x.parm_group(
        "XForm",
        &[
            ("X_Rel_Location", loc[0]),
            ("Y_Rel_Location", loc[1]),
            ("Z_Rel_Location", loc[2]),
            ("X_Rel_Rotation", rot[0]),
            ("Y_Rel_Rotation", rot[1]),
            ("Z_Rel_Rotation", rot[2]),
        ],
    );
}

fn wing(x: &mut X, sf: &Surface) {
    let ns = sf.sections.len();
    x.geom(&sf.name, "Wing", |x| {
        // A vertical fin is a wing rolled 90 degrees about x; a V-tail is rolled by its cant.
        let roll = if sf.vertical { 90.0 } else { sf.cant_deg };
        xform(x, sf.root_le, [roll, sf.incidence_deg, sf.yaw_deg]);
        let sym = if sf.symmetric && !sf.vertical {
            2.0
        } else {
            0.0
        };
        x.parm_group("Sym", &[("Sym_Planar_Flag", sym)]);
        x.open("XSecSurf");
        for i in 1..ns {
            let (a, b) = (&sf.sections[i - 1], &sf.sections[i]);
            let dy = (b.y - a.y).max(1e-6);
            let sweep = ((b.x_le - a.x_le) / dy).atan().to_degrees();
            let dih = if sf.cant_deg.abs() > 1e-9 || sf.vertical {
                0.0
            } else {
                ((b.z - a.z) / dy).atan().to_degrees()
            };
            let area = 0.5 * (a.chord + b.chord) * dy;
            // Span is the length of the panel in its own plane, ProjectedSpan its extent along y
            let span = dy / dih.to_radians().cos().max(1e-6);
            x.parm_group(
                &format!("XSec_{i}"),
                &[
                    ("Span", span),
                    ("ProjectedSpan", dy),
                    ("Root_Chord", a.chord),
                    ("Tip_Chord", b.chord),
                    ("Area", area),
                    ("Aspect", dy * dy / area.max(1e-12)),
                    ("Taper", b.chord / a.chord.max(1e-12)),
                    ("Sweep", sweep),
                    ("Sweep_Location", 0.0),
                    ("Dihedral", dih),
                    ("Twist", b.twist),
                    ("Twist_Location", 0.25),
                ],
            );
        }
        for (i, sec) in sf.sections.iter().enumerate() {
            x.open(&format!("XSecCurve_{i}"));
            x.text("ShapeType", "XS_FOUR_SERIES");
            x.text(
                "Designation",
                &airfoil::designation(sec.tc, sec.camber, sec.camber_pos),
            );
            x.parm("ThickChord", sec.tc);
            x.parm("Camber", sec.camber);
            x.parm("CamberLoc", sec.camber_pos);
            x.close(&format!("XSecCurve_{i}"));
        }
        x.close("XSecSurf");
    });
}

fn fuselage(x: &mut X, b: &Body) {
    let len = b.length().max(1e-6);
    let x0 = b.x_start();
    x.geom(&b.name, "Fuselage", |x| {
        xform(x, [x0, b.y, 0.0], [0.0; 3]);
        let sym = if b.symmetric && b.y.abs() > 1e-9 {
            2.0
        } else {
            0.0
        };
        x.parm_group("Sym", &[("Sym_Planar_Flag", sym)]);
        x.parm_group("Design", &[("Length", len)]);
        x.open("XSecSurf");
        for (i, s) in b.sections.iter().enumerate() {
            x.parm_group(
                &format!("XSec_{i}"),
                &[
                    ("XLocPercent", (s.x - x0) / len),
                    ("ZLocPercent", s.zc / len),
                ],
            );
        }
        for (i, s) in b.sections.iter().enumerate() {
            let point = s.width < 1e-4 || s.height < 1e-4;
            let g = format!("XSecCurve_{i}");
            x.open(&g);
            if point {
                x.text("ShapeType", "XS_POINT");
            } else if (s.n - 2.0).abs() < 1e-6 {
                x.text("ShapeType", "XS_ELLIPSE");
                x.parm("Ellipse_Width", s.width);
                x.parm("Ellipse_Height", s.height);
            } else {
                x.text("ShapeType", "XS_SUPER_ELLIPSE");
                x.parm("Super_Width", s.width);
                x.parm("Super_Height", s.height);
                x.parm("Super_M", s.n);
                x.parm("Super_N", s.n);
            }
            x.close(&g);
        }
        x.close("XSecSurf");
    });
}

fn propeller(x: &mut X, r: &Rotor, blades: Option<&crate::blades::BladeSet>) {
    let a = r.axis();
    let phi = -a[2].atan2(a[0].abs().max(1e-12)).to_degrees();
    x.geom(&r.name, "Propeller", |x| {
        xform(x, r.hub, [0.0, phi, 0.0]);
        x.parm_group(
            "Design",
            &[("Diameter", 2.0 * r.radius), ("NumBlade", r.blades as f64)],
        );
        if let (Some(set), true) = (
            blades,
            matches!(r.kind, RotorKind::Propeller | RotorKind::Tilting),
        ) {
            // The blade distributions go in as an XML comment: the PCurve element layout of a
            // Propeller geom is not reproduced here (see the module notes), the values are.
            x.ind();
            let _ = writeln!(
                x.s,
                "<!-- blade r/R, chord/R, twist_deg, t/c ({} stations, tip radius {} m): {} -->",
                set.sections.len(),
                num(set.tip_r()),
                set.nondimensional()
                    .iter()
                    .map(|(a, b, c, d)| format!(
                        "[{}; {}; {}; {}]",
                        num(*a),
                        num(*b),
                        num(*c),
                        num(*d)
                    ))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        if let (Some(pv), Some(ax)) = (r.pivot, r.tilt_axis) {
            x.ind();
            let _ = writeln!(
                x.s,
                "<!-- tilt pivot ({}, {}, {}) m, axis ({}, {}, {}) -->",
                num(pv[0]),
                num(pv[1]),
                num(pv[2]),
                num(ax[0]),
                num(ax[1]),
                num(ax[2])
            );
        }
    });
}

/// The `.vsp3` XML text.
pub fn vsp3(af: &Airframe) -> String {
    let mut x = X {
        s: String::new(),
        depth: 0,
        ids: 0,
    };
    x.s.push_str("<?xml version=\"1.0\"?>\n");
    x.open("Vsp_Geometry");
    x.text("Version", "3");
    x.text("MinorVersion", "9");
    x.text("UpMinorVersion", "0");
    x.open("Vehicle");
    x.open("ParmContainer");
    let id = x.id();
    x.text("ID", &id);
    x.text("Name", "Vehicle");
    x.parm_group("Settings", &[("LenUnit", 2.0)]);
    x.close("ParmContainer");
    for s in &af.surfaces {
        if s.sections.len() >= 2 {
            wing(&mut x, s);
        }
    }
    for b in &af.bodies {
        if b.sections.len() >= 2 {
            fuselage(&mut x, b);
        }
    }
    for r in &af.rotors {
        propeller(&mut x, r, af.blades.as_ref());
    }
    x.close("Vehicle");
    x.close("Vsp_Geometry");
    x.s
}
