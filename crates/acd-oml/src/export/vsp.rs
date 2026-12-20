//! OpenVSP export: an AngelScript `.vspscript` that rebuilds the airframe.
//!
//! Run it with OpenVSP's command-line script runner (`vspscript -script airframe.vspscript`, or
//! Tools > Run Script in the GUI). The script adds one `WING` per lifting surface, one `FUSELAGE`
//! per body and one `PROP` per rotor, sets every section, chord, sweep, dihedral, twist and
//! airfoil, calls `Update()` and writes `<name>.vsp3`.
//!
//! Verification level: Partial. The API names (`AddGeom`, `SetParmVal`, `InsertXSec`,
//! `ChangeXSecShape`, `SetDriverGroup`, `WriteVSPFile`, parm groups `XSec_i`, `XSecCurve_i`,
//! `XForm`, `Sym`, `Design`) follow the public OpenVSP scripting documentation, but OpenVSP is not
//! installed in the build environment, so the script has not been executed. [`super::vsp3`]
//! writes the `.vsp3` XML directly (structure only, also not opened in OpenVSP); running this script
//! lets OpenVSP write the `.vsp3` itself through the documented API, which is the safer route.
//!
//! With blade data (`Airframe::blades`) each propeller and tilting-rotor `PROP` also gets its blade
//! chord (c/R), twist and thickness distributions through `SetPCurve` (`PROP_CHORD`, `PROP_TWIST`,
//! `PROP_THICKNESS`, `PCURV_LINEAR`; not run against OpenVSP, like the rest), and the station table
//! is written as comments. A tilt pivot appears as a comment.
//!
//! Landing gear, compartments and mass items have no OpenVSP geometry here and appear as comments.

use crate::airfoil;
use crate::model::*;
use std::fmt::Write;

fn n(v: f64) -> String {
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" || s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

/// A name safe inside an AngelScript string literal and a file name.
fn clean(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let t = t.trim().to_string();
    if t.is_empty() {
        "airframe".into()
    } else {
        t
    }
}

/// File name used for the `.vsp3` the script writes.
pub fn vsp3_name(af: &Airframe) -> String {
    format!("{}.vsp3", clean(&af.name).replace(' ', "_"))
}

fn set(s: &mut String, id: &str, parm: &str, group: &str, v: f64) {
    let _ = writeln!(
        s,
        "    SetParmVal( {id}, \"{parm}\", \"{group}\", {} );",
        n(v)
    );
}

fn surface(s: &mut String, k: usize, sf: &Surface) {
    let id = format!("g{k}");
    let name = clean(&sf.name);
    let ns = sf.sections.len();
    let _ = writeln!(s, "    // ---- {} ({})", name, sf.role.label());
    let _ = writeln!(s, "    string {id} = AddGeom( \"WING\", \"\" );");
    let _ = writeln!(s, "    SetGeomName( {id}, \"{name}\" );");
    if ns < 2 {
        let _ = writeln!(
            s,
            "    // surface has fewer than two sections: left as the default wing"
        );
        return;
    }
    // A vertical fin is a wing rolled 90 degrees about x; a V-tail is rolled by its cant.
    let roll = if sf.vertical { 90.0 } else { sf.cant_deg };
    set(s, &id, "X_Rel_Location", "XForm", sf.root_le[0]);
    set(s, &id, "Y_Rel_Location", "XForm", sf.root_le[1]);
    set(s, &id, "Z_Rel_Location", "XForm", sf.root_le[2]);
    set(s, &id, "X_Rel_Rotation", "XForm", roll);
    set(s, &id, "Y_Rel_Rotation", "XForm", sf.incidence_deg);
    set(s, &id, "Z_Rel_Rotation", "XForm", sf.yaw_deg);
    let sym = if sf.symmetric && !sf.vertical {
        "SYM_XZ"
    } else {
        "0"
    };
    let _ = writeln!(
        s,
        "    SetParmVal( {id}, \"Sym_Planar_Flag\", \"Sym\", {sym} );"
    );
    let _ = writeln!(s, "    string xs{k} = GetXSecSurf( {id}, 0 );");
    // Default wing has one section (two xsecs): add one per further section.
    let _ = writeln!(s, "    ResizeWing( {id}, xs{k}, {} );", ns - 1);
    for i in 1..ns {
        let (a, b) = (&sf.sections[i - 1], &sf.sections[i]);
        let dy = (b.y - a.y).max(1e-6);
        let sweep = ((b.x_le - a.x_le) / dy).atan().to_degrees();
        // A canted surface carries its dihedral in the roll; a flat one in the section offsets.
        let dih = if sf.cant_deg.abs() > 1e-9 || sf.vertical {
            0.0
        } else {
            ((b.z - a.z) / dy).atan().to_degrees()
        };
        let grp = format!("XSec_{i}");
        let _ = writeln!(
            s,
            "    SetDriverGroup( {id}, {i}, SPAN_WSECT_DRIVER, ROOTC_WSECT_DRIVER, TIPC_WSECT_DRIVER );"
        );
        // the panel length in its own plane (OpenVSP derives the projected span from it)
        set(s, &id, "Span", &grp, dy / dih.to_radians().cos().max(1e-6));
        if i == 1 {
            set(s, &id, "Root_Chord", &grp, a.chord);
        }
        set(s, &id, "Tip_Chord", &grp, b.chord);
        set(s, &id, "Sweep_Location", &grp, 0.0);
        set(s, &id, "Sweep", &grp, sweep);
        set(s, &id, "Dihedral", &grp, dih);
        set(s, &id, "Twist_Location", &grp, 0.25);
        set(s, &id, "Twist", &grp, b.twist);
    }
    // Airfoil (NACA 4-digit) at every section.
    for (i, sec) in sf.sections.iter().enumerate() {
        let grp = format!("XSecCurve_{i}");
        let _ = writeln!(s, "    ChangeXSecShape( xs{k}, {i}, XS_FOUR_SERIES );");
        set(s, &id, "ThickChord", &grp, sec.tc);
        set(s, &id, "Camber", &grp, sec.camber);
        set(s, &id, "CamberLoc", &grp, sec.camber_pos);
    }
    let sec = &sf.sections[0];
    let _ = writeln!(
        s,
        "    // root airfoil {}; root twist {} deg is applied through the geometry pitch",
        airfoil::designation(sec.tc, sec.camber, sec.camber_pos),
        n(sec.twist)
    );
    let _ = writeln!(s, "    Update();");
}

fn body(s: &mut String, k: usize, b: &Body) {
    let id = format!("b{k}");
    let name = clean(&b.name);
    let _ = writeln!(s, "    // ---- {} ({:?})", name, b.role);
    let _ = writeln!(s, "    string {id} = AddGeom( \"FUSELAGE\", \"\" );");
    let _ = writeln!(s, "    SetGeomName( {id}, \"{name}\" );");
    if b.sections.len() < 2 {
        return;
    }
    let len = b.length().max(1e-6);
    let x0 = b.x_start();
    set(s, &id, "X_Rel_Location", "XForm", x0);
    set(s, &id, "Y_Rel_Location", "XForm", b.y);
    set(s, &id, "Z_Rel_Location", "XForm", 0.0);
    set(s, &id, "Length", "Design", len);
    if b.symmetric && b.y.abs() > 1e-9 {
        let _ = writeln!(
            s,
            "    SetParmVal( {id}, \"Sym_Planar_Flag\", \"Sym\", SYM_XZ );"
        );
    }
    let _ = writeln!(s, "    string xs_{id} = GetXSecSurf( {id}, 0 );");
    let _ = writeln!(s, "    ResizeBody( {id}, xs_{id}, {} );", b.sections.len());
    for (i, sec) in b.sections.iter().enumerate() {
        let point = sec.width < 1e-4 || sec.height < 1e-4;
        let shape = if point {
            "XS_POINT"
        } else if (sec.n - 2.0).abs() < 1e-6 {
            "XS_ELLIPSE"
        } else {
            "XS_SUPER_ELLIPSE"
        };
        let _ = writeln!(s, "    ChangeXSecShape( xs_{id}, {i}, {shape} );");
        let xg = format!("XSec_{i}");
        let cg = format!("XSecCurve_{i}");
        set(s, &id, "XLocPercent", &xg, (sec.x - x0) / len);
        set(s, &id, "ZLocPercent", &xg, sec.zc / len);
        if !point {
            if shape == "XS_ELLIPSE" {
                set(s, &id, "Ellipse_Width", &cg, sec.width);
                set(s, &id, "Ellipse_Height", &cg, sec.height);
            } else {
                set(s, &id, "Super_Width", &cg, sec.width);
                set(s, &id, "Super_Height", &cg, sec.height);
                set(s, &id, "Super_M", &cg, sec.n);
                set(s, &id, "Super_N", &cg, sec.n);
            }
        }
    }
    let _ = writeln!(s, "    Update();");
}

/// Blade chord, twist and thickness distributions of a PROP: the station table as comments, and
/// the OpenVSP propeller curves (`SetPCurve`, parameter r/R, chord as c/R, twist in degrees,
/// thickness as t/c) so the PROP carries the lofted blade instead of the default one.
fn blade_curves(s: &mut String, id: &str, set: &crate::blades::BladeSet) {
    let t = set.nondimensional();
    let _ = writeln!(
        s,
        "    // blade stations from the propeller design ({} stations, hub radius {} m, tip radius {} m):",
        t.len(),
        n(set.hub_radius),
        n(set.tip_r())
    );
    let _ = writeln!(s, "    //   r/R      chord/R   twist_deg  t/c");
    for (r, c, b, tc) in &t {
        let _ = writeln!(
            s,
            "    //   {:<8} {:<9} {:<10} {}",
            n(*r),
            n(*c),
            n(*b),
            n(*tc)
        );
    }
    let list = |col: usize| {
        t.iter()
            .map(|q| n([q.0, q.1, q.2, q.3][col]))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let _ = writeln!(s, "    array<double> {id}_r = {{ {} }};", list(0));
    for (curve, name, col) in [
        ("PROP_CHORD", "c", 1),
        ("PROP_TWIST", "tw", 2),
        ("PROP_THICKNESS", "th", 3),
    ] {
        let _ = writeln!(s, "    array<double> {id}_{name} = {{ {} }};", list(col));
        let _ = writeln!(
            s,
            "    SetPCurve( {id}, {curve}, {id}_r, {id}_{name}, PCURV_LINEAR );"
        );
    }
}

fn rotor(s: &mut String, k: usize, r: &Rotor, blades: Option<&crate::blades::BladeSet>) {
    let id = format!("r{k}");
    let name = clean(&r.name);
    let a = r.axis();
    let phi = -a[2].atan2(a[0].abs().max(1e-12)).to_degrees();
    let _ = writeln!(
        s,
        "    // ---- {} ({:?}, {} blades, disk shown as a propeller)",
        name, r.kind, r.blades
    );
    let _ = writeln!(s, "    string {id} = AddGeom( \"PROP\", \"\" );");
    let _ = writeln!(s, "    SetGeomName( {id}, \"{name}\" );");
    set(s, &id, "X_Rel_Location", "XForm", r.hub[0]);
    set(s, &id, "Y_Rel_Location", "XForm", r.hub[1]);
    set(s, &id, "Z_Rel_Location", "XForm", r.hub[2]);
    set(s, &id, "Y_Rel_Rotation", "XForm", phi);
    set(s, &id, "Diameter", "Design", 2.0 * r.radius);
    set(s, &id, "NumBlade", "Design", r.blades as f64);
    if let (Some(set_), true) = (
        blades,
        matches!(r.kind, RotorKind::Propeller | RotorKind::Tilting),
    ) {
        blade_curves(s, &id, set_);
    }
    if let (Some(pv), Some(ax)) = (r.pivot, r.tilt_axis) {
        let _ = writeln!(
            s,
            "    // tilt pivot ({}, {}, {}) m about axis ({}, {}, {}), current tilt {} deg{}",
            n(pv[0]),
            n(pv[1]),
            n(pv[2]),
            n(ax[0]),
            n(ax[1]),
            n(ax[2]),
            n(r.tilt_deg),
            r.tilt_range_deg
                .map(|t| format!(", range {} to {} deg", n(t[0]), n(t[1])))
                .unwrap_or_default()
        );
    }
    let _ = writeln!(s, "    Update();");
}

/// The script text. `name` of the airframe sets the geometry names and the `.vsp3` file name.
pub fn script(af: &Airframe) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "// OpenVSP script written by acd-oml for \"{}\".",
        clean(&af.name)
    );
    let _ = writeln!(
        s,
        "// Units: metres, degrees. x aft from the nose, y starboard, z up (same as OpenVSP)."
    );
    let _ = writeln!(
        s,
        "// Run: vspscript -script {}.vspscript   (or Tools > Run Script in OpenVSP)",
        clean(&af.name).replace(' ', "_")
    );
    let cg = af.cg();
    let _ = writeln!(
        s,
        "// Mass {:.1} kg, CG ({}, {}, {}) m. Not modelled in OpenVSP geometry: landing gear, compartments, masses.",
        af.total_mass(),
        n(cg[0]),
        n(cg[1]),
        n(cg[2])
    );
    for g in &af.gear {
        let _ = writeln!(
            s,
            "// gear {}: wheel at ({}, {}, {}) m, tire {} x {} m",
            clean(&g.name),
            n(g.wheel[0]),
            n(g.wheel[1]),
            n(g.wheel[2]),
            n(g.tire_diameter),
            n(g.tire_width)
        );
    }
    for c in &af.compartments {
        let _ = writeln!(
            s,
            "// compartment {}: x {} to {} m, {} m3",
            clean(&c.name),
            n(c.x0),
            n(c.x1),
            n(c.volume)
        );
    }
    s.push_str(
        r#"
// Make the default wing (one section) have `sections` sections.
void ResizeWing( const string &in geom, const string &in xsec_surf, int sections )
{
    while ( GetNumXSec( xsec_surf ) < sections + 1 )
    {
        InsertXSec( geom, GetNumXSec( xsec_surf ) - 1, XS_FOUR_SERIES );
    }
    while ( GetNumXSec( xsec_surf ) > sections + 1 )
    {
        CutXSec( geom, GetNumXSec( xsec_surf ) - 1 );
    }
}

// Make the default fuselage have `count` cross sections.
void ResizeBody( const string &in geom, const string &in xsec_surf, int count )
{
    while ( GetNumXSec( xsec_surf ) < count )
    {
        InsertXSec( geom, GetNumXSec( xsec_surf ) - 2, XS_ELLIPSE );
    }
    while ( GetNumXSec( xsec_surf ) > count )
    {
        CutXSec( geom, GetNumXSec( xsec_surf ) - 2 );
    }
}

void main()
{
"#,
    );
    for (k, sf) in af.surfaces.iter().enumerate() {
        surface(&mut s, k, sf);
    }
    for (k, b) in af.bodies.iter().enumerate() {
        body(&mut s, k, b);
    }
    for (k, r) in af.rotors.iter().enumerate() {
        rotor(&mut s, k, r, af.blades.as_ref());
    }
    let _ = writeln!(s, "    Update();");
    let _ = writeln!(s, "    WriteVSPFile( \"{}\", SET_ALL );", vsp3_name(af));
    s.push_str("}\n");
    s
}
