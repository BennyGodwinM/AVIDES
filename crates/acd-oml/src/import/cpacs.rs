//! CPACS 3.x reader: the wings and fuselages of a CPACS file as an [`Airframe`] (surfaces and
//! bodies), the inverse of [`crate::export::cpacs`].
//!
//! Read: `vehicles/aircraft/model` (the first one), `wings/wing` (name, `symmetry`, transformation
//! translation and rotation x, `sections` with `elements`, `positionings`, `segments`),
//! `fuselages/fuselage` (the same), and `vehicles/profiles` (`wingAirfoils` and `fuselageProfiles`
//! given as `pointList`). The `toolspecific/acd` block written by the exporter restores surface and
//! body roles and incidence, and the rotors, gear and masses; without it roles are guessed (the
//! largest horizontal surface is the wing, a smaller one the horizontal tail, a vertical one the
//! vertical tail; the longest centred fuselage is the fuselage).
//!
//! Not read: airfoils given by `airfoilUID` only without a `pointList`, wing scaling and section
//! rotations other than element rotation y (twist), element rotations x and z, `parentUID`
//! attachments, component segments, control surfaces, engines, landing gear and mass data of the
//! CPACS schema. Airfoils are reduced to the NACA 4-digit parameters (thickness, camber, camber
//! position) the OML model carries; a fuselage profile is reduced to its width, height and
//! superellipse exponent. Positionings use the convention of the exporter (see its module docs).

use crate::model::*;
use roxmltree::{Document, Node};
use std::collections::HashMap;

fn child<'a, 'b>(n: Node<'a, 'b>, name: &str) -> Option<Node<'a, 'b>> {
    n.children()
        .find(|c| c.is_element() && c.has_tag_name(name))
}

fn children<'a, 'b>(n: Node<'a, 'b>, name: &'static str) -> impl Iterator<Item = Node<'a, 'b>> {
    n.children()
        .filter(move |c| c.is_element() && c.has_tag_name(name))
}

fn path<'a, 'b>(n: Node<'a, 'b>, p: &[&str]) -> Option<Node<'a, 'b>> {
    p.iter().try_fold(n, |n, t| child(n, t))
}

fn text_of(n: Node, name: &str) -> Option<String> {
    child(n, name)
        .and_then(|c| c.text())
        .map(|t| t.trim().to_string())
}

fn f64_of(n: Node, name: &str) -> Option<f64> {
    text_of(n, name)?.parse().ok()
}

fn xyz(n: Option<Node>, default: f64) -> [f64; 3] {
    match n {
        Some(n) => [
            f64_of(n, "x").unwrap_or(default),
            f64_of(n, "y").unwrap_or(default),
            f64_of(n, "z").unwrap_or(default),
        ],
        None => [default; 3],
    }
}

/// `scaling`, `rotation` and `translation` of a `transformation` child of `n`.
fn transformation(n: Node) -> ([f64; 3], [f64; 3], [f64; 3]) {
    match child(n, "transformation") {
        Some(t) => (
            xyz(child(t, "scaling"), 1.0),
            xyz(child(t, "rotation"), 0.0),
            xyz(child(t, "translation"), 0.0),
        ),
        None => ([1.0; 3], [0.0; 3], [0.0; 3]),
    }
}

fn vector(n: Node, name: &str) -> Result<Vec<f64>, String> {
    let t = text_of(n, name).ok_or_else(|| format!("pointList has no <{name}>"))?;
    t.split(';')
        .map(|v| {
            v.trim()
                .parse::<f64>()
                .map_err(|_| format!("bad number `{v}` in pointList <{name}>"))
        })
        .collect()
}

fn point_list(n: Node) -> Result<[Vec<f64>; 3], String> {
    let pl = child(n, "pointList").ok_or("profile without pointList")?;
    let v = [vector(pl, "x")?, vector(pl, "y")?, vector(pl, "z")?];
    if v[0].len() != v[1].len() || v[0].len() != v[2].len() || v[0].len() < 4 {
        return Err("pointList x, y, z differ in length or hold fewer than 4 points".into());
    }
    Ok(v)
}

/// NACA 4-digit parameters `(t/c, camber, camber position)` of an airfoil outline given as
/// `(x, z)` points that run from the trailing edge over the leading edge back to the trailing edge.
pub fn naca_params(x: &[f64], z: &[f64]) -> (f64, f64, f64) {
    let n = x.len();
    let le = (0..n).min_by(|&a, &b| x[a].total_cmp(&x[b])).unwrap_or(0);
    let (x0, x1) = (x[le], x.iter().cloned().fold(f64::MIN, f64::max));
    let c = (x1 - x0).max(1e-12);
    // Two sides as functions of x/c: the side that is higher near mid-chord is the upper one.
    let mut s1: Vec<(f64, f64)> = (0..=le).map(|i| ((x[i] - x0) / c, z[i] / c)).collect();
    let mut s2: Vec<(f64, f64)> = (le..n).map(|i| ((x[i] - x0) / c, z[i] / c)).collect();
    s1.sort_by(|a, b| a.0.total_cmp(&b.0));
    s2.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = |s: &[(f64, f64)], q: f64| -> f64 {
        if s.is_empty() {
            return 0.0;
        }
        if q <= s[0].0 {
            return s[0].1;
        }
        for w in s.windows(2) {
            if q <= w[1].0 {
                let t = (q - w[0].0) / (w[1].0 - w[0].0).max(1e-12);
                return w[0].1 * (1.0 - t) + w[1].1 * t;
            }
        }
        s[s.len() - 1].1
    };
    let (mut tmax, mut mmax, mut pmax) = (0.0f64, 0.0f64, 0.4);
    let m = 200;
    for i in 1..m {
        let q = i as f64 / m as f64;
        let (a, b) = (at(&s1, q), at(&s2, q));
        let (up, lo) = (a.max(b), a.min(b));
        tmax = tmax.max(up - lo);
        let mid = 0.5 * (up + lo);
        if mid > mmax {
            mmax = mid;
            pmax = q;
        }
    }
    // The vertical gap between the sides is larger than the thickness normal to the camber line
    // by 1/cos(slope); the correction is below 1 % for the usual cambers and is left out.
    if mmax < 1e-4 {
        (tmax, 0.0, 0.4)
    } else {
        (tmax, mmax, pmax)
    }
}

/// Width, height, centre height and superellipse exponent of a fuselage profile ring `(y, z)`.
fn profile_shape(y: &[f64], z: &[f64]) -> (f64, f64, f64, f64) {
    let (y0, y1) = min_max(y);
    let (z0, z1) = min_max(z);
    let (w, h) = ((y1 - y0).max(1e-12), (z1 - z0).max(1e-12));
    let (yc, zc) = (0.5 * (y0 + y1), 0.5 * (z0 + z1));
    // Point nearest the diagonal in the first quadrant: |y/a|^n + |z/b|^n = 1 with y/a = z/b = t
    // gives n = ln 2 / -ln t.
    let mut best = (f64::MAX, std::f64::consts::FRAC_1_SQRT_2);
    for i in 0..y.len() {
        let (u, v) = ((y[i] - yc) / (0.5 * w), (z[i] - zc) / (0.5 * h));
        if u > 0.05 && v > 0.05 {
            let d = (u - v).abs();
            if d < best.0 {
                best = (d, 0.5 * (u + v));
            }
        }
    }
    let t = best.1.clamp(0.05, 0.9999);
    let n = (std::f64::consts::LN_2 / -t.ln()).clamp(1.0, 20.0);
    (w, h, zc, n)
}

fn min_max(v: &[f64]) -> (f64, f64) {
    (
        v.iter().cloned().fold(f64::MAX, f64::min),
        v.iter().cloned().fold(f64::MIN, f64::max),
    )
}

struct Pos {
    from: Option<String>,
    to: String,
    len: f64,
    sweep: f64,
    dih: f64,
}

/// Ordered `(section uID, element)` chain of a wing or fuselage: by segments when present, else by
/// document order.
fn element_order<'a, 'b>(
    obj: Node<'a, 'b>,
) -> Result<Vec<(String, Node<'a, 'b>, Node<'a, 'b>)>, String> {
    let secs = path(obj, &["sections"]).ok_or("no <sections>")?;
    // element uID -> (section uID, section node, element node)
    let mut by_el: HashMap<String, usize> = HashMap::new();
    let mut all: Vec<(String, Node, Node)> = Vec::new();
    for s in children(secs, "section") {
        let suid = s.attribute("uID").unwrap_or("").to_string();
        let el = path(s, &["elements"])
            .and_then(|e| child(e, "element"))
            .ok_or_else(|| format!("section {suid} has no element"))?;
        by_el.insert(el.attribute("uID").unwrap_or("").to_string(), all.len());
        all.push((suid, s, el));
    }
    let mut order: Vec<usize> = Vec::new();
    if let Some(segs) = child(obj, "segments") {
        for sg in children(segs, "segment") {
            let (Some(a), Some(b)) = (text_of(sg, "fromElementUID"), text_of(sg, "toElementUID"))
            else {
                continue;
            };
            let (Some(&ia), Some(&ib)) = (by_el.get(&a), by_el.get(&b)) else {
                return Err(format!("segment refers to unknown element {a} or {b}"));
            };
            if order.is_empty() {
                order.push(ia);
            }
            if *order.last().unwrap() != ia {
                return Err("segments do not form one chain".into());
            }
            order.push(ib);
        }
    }
    if order.is_empty() {
        order = (0..all.len()).collect();
    }
    Ok(order
        .into_iter()
        .map(|i| (all[i].0.clone(), all[i].1, all[i].2))
        .collect())
}

fn positionings(obj: Node) -> HashMap<String, Pos> {
    let mut m = HashMap::new();
    if let Some(ps) = child(obj, "positionings") {
        for p in children(ps, "positioning") {
            if let Some(to) = text_of(p, "toSectionUID") {
                m.insert(
                    to.clone(),
                    Pos {
                        from: text_of(p, "fromSectionUID").filter(|s| !s.is_empty()),
                        to,
                        len: f64_of(p, "length").unwrap_or(0.0),
                        sweep: f64_of(p, "sweepAngle").unwrap_or(0.0),
                        dih: f64_of(p, "dihedralAngle").unwrap_or(0.0),
                    },
                );
            }
        }
    }
    m
}

/// Offset vector of a positioning (the inverse of the exporter's decomposition).
fn offset(p: &Pos) -> V3 {
    let (sw, dh) = (p.sweep.to_radians(), p.dih.to_radians());
    [
        p.len * sw.sin(),
        p.len * sw.cos() * dh.cos(),
        p.len * sw.cos() * dh.sin(),
    ]
}

/// Absolute section origins (in the object's frame) for the ordered sections. A section with a
/// positioning gets `origin(from) + offset`; one without keeps its previous section's origin
/// (or the origin for the first) plus its own transformation translation.
fn origins(order: &[(String, Node, Node)], pos: &HashMap<String, Pos>) -> Result<Vec<V3>, String> {
    let mut map: HashMap<&str, V3> = HashMap::new();
    let mut out = Vec::new();
    let mut prev = [0.0; 3];
    for (suid, sec, _) in order {
        let mut o = match pos.get(suid.as_str()) {
            Some(p) => {
                let base = match &p.from {
                    Some(f) => *map
                        .get(f.as_str())
                        .ok_or_else(|| format!("positioning from unknown section {f}"))?,
                    None => [0.0; 3],
                };
                let d = offset(p);
                [base[0] + d[0], base[1] + d[1], base[2] + d[2]]
            }
            None => prev,
        };
        let (_, _, t) = transformation(*sec);
        for k in 0..3 {
            o[k] += t[k];
        }
        map.insert(suid.as_str(), o);
        out.push(o);
        prev = o;
    }
    Ok(out)
}

struct Profiles {
    wing: HashMap<String, (f64, f64, f64)>,
    fuse: HashMap<String, (f64, f64, f64, f64)>,
}

fn read_profiles(root: Node) -> Result<Profiles, String> {
    let mut p = Profiles {
        wing: HashMap::new(),
        fuse: HashMap::new(),
    };
    let Some(pr) = path(root, &["vehicles", "profiles"]) else {
        return Ok(p);
    };
    if let Some(w) = child(pr, "wingAirfoils") {
        for a in children(w, "wingAirfoil") {
            let uid = a.attribute("uID").unwrap_or("").to_string();
            let pl = point_list(a).map_err(|e| format!("airfoil {uid}: {e}"))?;
            p.wing.insert(uid, naca_params(&pl[0], &pl[2]));
        }
    }
    if let Some(w) = child(pr, "fuselageProfiles") {
        for a in children(w, "fuselageProfile") {
            let uid = a.attribute("uID").unwrap_or("").to_string();
            let pl = point_list(a).map_err(|e| format!("profile {uid}: {e}"))?;
            p.fuse.insert(uid, profile_shape(&pl[1], &pl[2]));
        }
    }
    Ok(p)
}

fn symmetric(n: Node) -> bool {
    n.attribute("symmetry")
        .is_some_and(|s| s.contains("x-z-plane"))
}

fn parse_wing(
    w: Node,
    prof: &Profiles,
    roles: &HashMap<String, (SurfaceRole, f64)>,
) -> Result<Surface, String> {
    let uid = w.attribute("uID").unwrap_or("").to_string();
    let name = text_of(w, "name").unwrap_or_else(|| uid.clone());
    let wrap = |e: String| format!("wing {name}: {e}");
    let (_, rot, tr) = transformation(w);
    let vertical = (rot[0].abs() - 90.0).abs() < 1e-6;
    let order = element_order(w).map_err(wrap)?;
    let pos = positionings(w);
    let org = origins(&order, &pos).map_err(wrap)?;
    let (role_hint, incidence) = roles.get(&uid).copied().unwrap_or((SurfaceRole::Wing, 0.0));
    let mut sections = Vec::new();
    for ((_, _, el), o) in order.iter().zip(&org) {
        let (sc, rt, et) = transformation(*el);
        let chord = sc[0];
        let af =
            text_of(*el, "airfoilUID").ok_or_else(|| wrap("element without airfoilUID".into()))?;
        let (tc, camber, camber_pos) = *prof
            .wing
            .get(&af)
            .ok_or_else(|| wrap(format!("airfoil {af} has no pointList in wingAirfoils")))?;
        let tw = rt[1];
        // The OML twists about the quarter chord: its leading edge sits where the CPACS element
        // origin is, less the shift that pivot causes.
        let (sx, sz) = crate::export::cpacs::pivot_shift(chord, tw);
        sections.push(Section {
            y: o[1],
            chord,
            x_le: o[0] + et[0] - sx,
            z: o[2] + et[2] - sz,
            twist: tw - incidence,
            tc,
            camber,
            camber_pos,
        });
    }
    if sections.len() < 2 {
        return Err(wrap("fewer than two sections".into()));
    }
    let sym = symmetric(w);
    let role = if roles.contains_key(&uid) {
        role_hint
    } else if vertical {
        SurfaceRole::VerticalTail
    } else {
        SurfaceRole::Wing
    };
    Ok(Surface {
        name,
        role,
        root_le: tr,
        symmetric: sym,
        vertical,
        cant_deg: if vertical { 0.0 } else { rot[0] },
        incidence_deg: incidence,
        sections,
    })
}

fn parse_body(f: Node, prof: &Profiles, roles: &HashMap<String, BodyRole>) -> Result<Body, String> {
    let uid = f.attribute("uID").unwrap_or("").to_string();
    let name = text_of(f, "name").unwrap_or_else(|| uid.clone());
    let wrap = |e: String| format!("fuselage {name}: {e}");
    let (_, _, tr) = transformation(f);
    let order = element_order(f).map_err(wrap)?;
    let pos = positionings(f);
    // Fuselage positionings run along x: `length` along the axis, sweep in the x-y plane and
    // dihedral in the x-z plane.
    let mut map: HashMap<String, V3> = HashMap::new();
    let mut prev = [0.0; 3];
    let mut sections = Vec::new();
    for (suid, sec, el) in &order {
        let mut o = match pos.get(suid.as_str()) {
            Some(p) => {
                let base = match &p.from {
                    Some(fr) => *map
                        .get(fr.as_str())
                        .ok_or_else(|| wrap(format!("positioning from unknown section {fr}")))?,
                    None => [0.0; 3],
                };
                let (sw, dh) = (p.sweep.to_radians(), p.dih.to_radians());
                [
                    base[0] + p.len * sw.cos() * dh.cos(),
                    base[1] + p.len * sw.sin(),
                    base[2] + p.len * sw.cos() * dh.sin(),
                ]
            }
            None => prev,
        };
        let (_, _, st) = transformation(*sec);
        for k in 0..3 {
            o[k] += st[k];
        }
        map.insert(suid.clone(), o);
        prev = o;
        let (sc, _, et) = transformation(*el);
        let pu =
            text_of(*el, "profileUID").ok_or_else(|| wrap("element without profileUID".into()))?;
        let (w, h, zc, n) = *prof
            .fuse
            .get(&pu)
            .ok_or_else(|| wrap(format!("profile {pu} has no pointList in fuselageProfiles")))?;
        sections.push(BodySection {
            x: tr[0] + o[0] + et[0],
            width: w * sc[1],
            height: h * sc[2],
            zc: tr[2] + o[2] + et[2] + zc * sc[2],
            n,
        });
    }
    if sections.len() < 2 {
        return Err(wrap("fewer than two sections".into()));
    }
    let sym = symmetric(f);
    let role = roles
        .get(&name)
        .copied()
        .unwrap_or(if sym || tr[1].abs() > 1e-9 {
            BodyRole::Nacelle
        } else {
            BodyRole::Fuselage
        });
    Ok(Body {
        name,
        role,
        y: tr[1],
        symmetric: sym,
        sections,
    })
}

fn parse_role_wing(s: &str) -> Option<SurfaceRole> {
    Some(match s {
        "wing" => SurfaceRole::Wing,
        "canard" => SurfaceRole::Canard,
        "horizontal_tail" => SurfaceRole::HorizontalTail,
        "vertical_tail" => SurfaceRole::VerticalTail,
        "v_tail" => SurfaceRole::VTail,
        "rear_wing" => SurfaceRole::RearWing,
        "winglet" => SurfaceRole::Winglet,
        _ => return None,
    })
}

fn parse_role_body(s: &str) -> Option<BodyRole> {
    Some(match s {
        "fuselage" => BodyRole::Fuselage,
        "nacelle" => BodyRole::Nacelle,
        "boom" => BodyRole::Boom,
        "pylon" => BodyRole::Pylon,
        "pod" => BodyRole::Pod,
        _ => return None,
    })
}

fn triple(s: Option<&str>) -> V3 {
    let v: Vec<f64> = s
        .unwrap_or("")
        .split(';')
        .filter_map(|t| t.trim().parse().ok())
        .collect();
    if v.len() == 3 {
        [v[0], v[1], v[2]]
    } else {
        [0.0; 3]
    }
}

fn num_attr(n: Node, a: &str) -> f64 {
    n.attribute(a).and_then(|v| v.parse().ok()).unwrap_or(0.0)
}

/// Read the wings and fuselages of CPACS XML text into an airframe. Errors name the wing or
/// fuselage and what is missing.
pub fn airframe(xml: &str) -> Result<Airframe, String> {
    let doc = Document::parse(xml).map_err(|e| format!("not well-formed XML: {e}"))?;
    let root = doc.root_element();
    if !root.has_tag_name("cpacs") {
        return Err(format!(
            "not a CPACS file: root element is <{}>, expected <cpacs>",
            root.tag_name().name()
        ));
    }
    let model = path(root, &["vehicles", "aircraft", "model"])
        .ok_or("no vehicles/aircraft/model in the CPACS file")?;
    let prof = read_profiles(root)?;

    let mut wroles: HashMap<String, (SurfaceRole, f64)> = HashMap::new();
    let mut broles: HashMap<String, BodyRole> = HashMap::new();
    let mut af = Airframe {
        name: text_of(model, "name")
            .or_else(|| {
                path(root, &["header", "name"])
                    .and_then(|h| h.text())
                    .map(|s| s.trim().to_string())
            })
            .unwrap_or_else(|| "CPACS aircraft".into()),
        ..Default::default()
    };
    if let Some(acd) = path(root, &["toolspecific", "acd"]) {
        af.ground_z = f64_of(acd, "groundZ").unwrap_or(0.0);
        if let Some(ss) = child(acd, "surfaces") {
            for s in children(ss, "surface") {
                if let (Some(u), Some(r)) = (
                    s.attribute("wing"),
                    s.attribute("role").and_then(parse_role_wing),
                ) {
                    wroles.insert(u.to_string(), (r, num_attr(s, "incidenceDeg")));
                }
            }
        }
        if let Some(bs) = child(acd, "bodies") {
            for b in children(bs, "body") {
                if let (Some(n), Some(r)) = (
                    b.attribute("name"),
                    b.attribute("role").and_then(parse_role_body),
                ) {
                    broles.insert(n.to_string(), r);
                }
            }
        }
        if let Some(rs) = child(acd, "rotors") {
            for r in children(rs, "rotor") {
                af.rotors.push(Rotor {
                    name: r.attribute("name").unwrap_or("rotor").to_string(),
                    kind: RotorKind::Propeller,
                    hub: triple(r.attribute("hub")),
                    radius: num_attr(r, "radius"),
                    blades: num_attr(r, "blades") as u32,
                    axis_hover: triple(r.attribute("axisHover")),
                    axis_cruise: triple(r.attribute("axisCruise")),
                    tilt_deg: 0.0,
                    pivot: None,
                    tilt_axis: None,
                    tilt_range_deg: None,
                    stowed_in_cruise: false,
                });
            }
        }
        if let Some(gs) = child(acd, "gear") {
            for g in children(gs, "leg") {
                af.gear.push(GearLeg {
                    name: g.attribute("name").unwrap_or("leg").to_string(),
                    attach: triple(g.attribute("attach")),
                    wheel: triple(g.attribute("wheel")),
                    tire_diameter: num_attr(g, "tireDiameter"),
                    tire_width: num_attr(g, "tireWidth"),
                    wheels: num_attr(g, "wheels") as u32,
                    symmetric: g.attribute("symmetric") == Some("true"),
                });
            }
        }
        if let Some(ms) = child(acd, "masses") {
            for m in children(ms, "item") {
                af.masses.push(MassItem {
                    name: m.attribute("name").unwrap_or("").to_string(),
                    group: m.attribute("group").unwrap_or("").to_string(),
                    mass: num_attr(m, "mass"),
                    x: num_attr(m, "x"),
                    y: num_attr(m, "y"),
                    z: num_attr(m, "z"),
                });
            }
        }
    }
    if let Some(ws) = child(model, "wings") {
        for w in children(ws, "wing") {
            af.surfaces.push(parse_wing(w, &prof, &wroles)?);
        }
    }
    if let Some(fs) = child(model, "fuselages") {
        for f in children(fs, "fuselage") {
            af.bodies.push(parse_body(f, &prof, &broles)?);
        }
    }
    if af.surfaces.is_empty() && af.bodies.is_empty() {
        return Err("the CPACS model has no wings or fuselages".into());
    }
    if wroles.is_empty() {
        guess_roles(&mut af);
    }
    if broles.is_empty() && !af.bodies.iter().any(|b| b.role == BodyRole::Fuselage) {
        // No centred body: the longest one is the fuselage.
        if let Some(i) = (0..af.bodies.len())
            .max_by(|&a, &b| af.bodies[a].length().total_cmp(&af.bodies[b].length()))
        {
            af.bodies[i].role = BodyRole::Fuselage;
        }
    }
    Ok(af)
}

/// Roles for a file without the `toolspecific/acd` block: the largest horizontal surface is the
/// wing, a smaller one aft of it the horizontal tail (forward: canard); a vertical one is a fin.
fn guess_roles(af: &mut Airframe) {
    let wing = af
        .surfaces
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.vertical)
        .max_by(|a, b| a.1.area().total_cmp(&b.1.area()))
        .map(|(i, _)| i);
    let Some(w) = wing else { return };
    let xw = af.surfaces[w].root_le[0];
    for (i, s) in af.surfaces.iter_mut().enumerate() {
        s.role = if s.vertical {
            SurfaceRole::VerticalTail
        } else if i == w {
            SurfaceRole::Wing
        } else if s.root_le[0] > xw {
            SurfaceRole::HorizontalTail
        } else {
            SurfaceRole::Canard
        };
    }
}
