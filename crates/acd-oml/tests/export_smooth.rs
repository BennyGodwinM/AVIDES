use acd_core::project::Project;
use acd_oml::export::step_smooth::step_smooth;
use acd_oml::*;
use std::collections::HashMap;

fn run(file: &str) -> Design {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    let sol = acd_core::solve::solve(&p);
    let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).expect("feasible");
    design(&inp)
}

fn entities(s: &str) -> HashMap<usize, String> {
    let data = s.split("DATA;\n").nth(1).unwrap();
    let mut m = HashMap::new();
    for l in data.lines() {
        if let Some(r) = l.strip_prefix('#') {
            let (id, rest) = r.split_once('=').unwrap();
            assert!(l.ends_with(';'));
            assert!(m
                .insert(id.parse().unwrap(), rest.trim_end_matches(';').to_string())
                .is_none());
        }
    }
    m
}

fn refs(t: &str) -> Vec<usize> {
    let mut v = Vec::new();
    let b = t.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'#' {
            let mut j = i + 1;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            v.push(t[i + 1..j].parse().unwrap());
            i = j;
        } else {
            i += 1;
        }
    }
    v
}

fn count(e: &HashMap<usize, String>, kw: &str) -> usize {
    e.values().filter(|t| t.starts_with(kw)).count()
}

/// Structural checks of the smooth STEP text. Returns the number of solids.
fn check_smooth(af: &Airframe, dump_as: &str) -> usize {
    let s = step_smooth(af, true, true);
    assert!(s.starts_with("ISO-10303-21;") && s.trim_end().ends_with("END-ISO-10303-21;"));
    assert!(s.contains("AUTOMOTIVE_DESIGN"));
    let e = entities(&s);
    for (id, t) in &e {
        for r in refs(t) {
            assert!(e.contains_key(&r), "#{id} references missing #{r}");
            assert!(r != *id);
        }
    }
    // smooth: no triangles, no polyloops, real surfaces
    assert_eq!(count(&e, "FACETED_BREP"), 0);
    assert_eq!(count(&e, "POLY_LOOP"), 0);
    assert_eq!(count(&e, "FACE_SURFACE("), 0);
    assert!(count(&e, "B_SPLINE_SURFACE_WITH_KNOTS") >= 4);
    let solids = count(&e, "MANIFOLD_SOLID_BREP");
    assert!(solids >= af.surfaces.len() + af.bodies.len());
    assert_eq!(count(&e, "CLOSED_SHELL"), solids);
    assert_eq!(count(&e, "PRODUCT("), solids);
    assert_eq!(count(&e, "SHAPE_DEFINITION_REPRESENTATION"), solids);
    // far fewer faces than the mesh export has triangles
    let tri: usize = mesh::airframe_parts(af, true, true)
        .iter()
        .map(|p| p.mesh.t.len())
        .sum();
    assert!(count(&e, "ADVANCED_FACE") * 20 < tri);
    // closed manifold: every EDGE_CURVE is used by exactly two oriented edges, one each way,
    // and every oriented edge belongs to a loop
    let mut uses: HashMap<usize, (u32, u32)> = HashMap::new();
    for t in e.values().filter(|t| t.starts_with("ORIENTED_EDGE")) {
        let r = refs(t);
        assert_eq!(r.len(), 1);
        assert!(e[&r[0]].starts_with("EDGE_CURVE"));
        let u = uses.entry(r[0]).or_default();
        if t.ends_with(".T.)") {
            u.0 += 1
        } else {
            u.1 += 1
        }
    }
    assert_eq!(uses.len(), count(&e, "EDGE_CURVE"));
    for (id, u) in &uses {
        assert_eq!(*u, (1, 1), "edge #{id} is not shared by exactly two faces");
    }
    // each face loop closes: consecutive oriented edges meet at a vertex
    let ends = |oe: &str| -> (usize, usize) {
        let r = refs(oe)[0];
        let v = refs(&e[&r]);
        if oe.ends_with(".T.)") {
            (v[0], v[1])
        } else {
            (v[1], v[0])
        }
    };
    for t in e.values().filter(|t| t.starts_with("EDGE_LOOP")) {
        let es: Vec<(usize, usize)> = refs(t).iter().map(|i| ends(&e[i])).collect();
        for k in 0..es.len() {
            assert_eq!(es[k].1, es[(k + 1) % es.len()].0, "open loop");
        }
    }
    // knot vectors are consistent: sum of multiplicities = control points + degree + 1
    for t in e
        .values()
        .filter(|t| t.starts_with("B_SPLINE_CURVE_WITH_KNOTS"))
    {
        let n_ctrl = refs(t).len();
        let tail = t.split(".UNSPECIFIED.,.F.,.F.,(").nth(1).unwrap();
        let mults: usize = tail
            .split(')')
            .next()
            .unwrap()
            .split(',')
            .map(|x| x.parse::<usize>().unwrap())
            .sum();
        assert_eq!(mults, n_ctrl + 4, "{t}");
    }
    if let Ok(dir) = std::env::var("ACD_EXPORT_DIR") {
        std::fs::write(format!("{dir}/{dump_as}_smooth.step"), &s).unwrap();
    }
    solids
}

fn named(af: &Airframe, name: &str) -> Airframe {
    let mut a = af.clone();
    a.name = name.into();
    a
}

#[test]
fn smooth_step_trainer_and_fighter_are_closed_b_rep() {
    for (f, n) in [
        ("turboprop_trainer.toml", "trainer"),
        ("fighter.toml", "fighter"),
    ] {
        let d = run(f);
        check_smooth(&named(&d.airframe, n), n);
    }
}

#[test]
fn smooth_step_symmetric_wing_is_one_solid() {
    let d = run("turboprop_trainer.toml");
    let af = &d.airframe;
    let mut only = af.clone();
    only.bodies.clear();
    only.rotors.clear();
    only.gear.clear();
    only.surfaces.retain(|s| s.symmetric && !s.vertical);
    only.surfaces.truncate(1);
    assert_eq!(check_smooth(&only, "wing_only"), 1);
}

#[test]
fn smooth_step_canted_surface_is_two_solids() {
    let d = run("turboprop_trainer.toml");
    let mut af = named(&d.airframe, "canted");
    let n_before = check_smooth(&af, "straight");
    let t = af
        .surfaces
        .iter_mut()
        .find(|s| s.role == SurfaceRole::HorizontalTail)
        .unwrap();
    t.cant_deg = 35.0;
    assert_eq!(check_smooth(&af, "canted"), n_before + 1);
}

#[test]
fn smooth_step_blades_and_disks() {
    let mut d = run("turboprop_trainer.toml");
    let disks = check_smooth(&named(&d.airframe, "disks"), "disks");
    let r = d.airframe.rotors[0].clone();
    let n = 8;
    let hub = 0.15 * r.radius;
    let sections = (0..n)
        .map(|i| {
            let f = i as f64 / (n - 1) as f64;
            blades::BladeSection {
                r: hub + f * (r.radius - hub),
                chord: r.radius * (0.16 - 0.09 * f),
                beta_deg: 45.0 - 30.0 * f,
                t_c: 0.20 - 0.12 * f,
            }
        })
        .collect();
    d.set_propeller(blades::BladeSet {
        radius: r.radius,
        hub_radius: hub,
        n_blades: 2,
        sections,
    })
    .unwrap();
    let with = check_smooth(&named(&d.airframe, "blades"), "blades");
    let n_rot = d.airframe.rotors.len();
    let blade_total: usize = d.airframe.rotors.iter().map(|r| r.blades as usize).sum();
    assert_eq!(with, disks - n_rot + blade_total);
}

#[test]
fn smooth_step_vtol_and_box_wing() {
    for (f, n) in [
        ("layout_vtol_tiltrotor.toml", "tiltrotor"),
        ("layout_box_wing.toml", "boxwing"),
        ("layout_twin_boom.toml", "twinboom"),
    ] {
        let d = run(f);
        check_smooth(&named(&d.airframe, n), n);
    }
}

#[test]
fn smooth_step_bounding_box_matches_the_mesh() {
    let d = run("fighter.toml");
    let af = &d.airframe;
    // without gear: a tire cylinder has no vertex at its lowest point
    let s = step_smooth(af, true, false);
    // control points of the B-spline surfaces bound the surface; all CARTESIAN_POINTs lie in the
    // mesh bounding box (mm) up to the mesh's own chord tolerance
    let mut mn = [f64::MAX; 3];
    let mut mx = [f64::MIN; 3];
    for p in mesh::airframe_parts(af, true, false)
        .iter()
        .flat_map(|p| &p.mesh.v)
    {
        for k in 0..3 {
            mn[k] = mn[k].min(p[k] * 1000.0);
            mx[k] = mx[k].max(p[k] * 1000.0);
        }
    }
    let e = entities(&s);
    let mut smn = [f64::MAX; 3];
    let mut smx = [f64::MIN; 3];
    for t in e.values().filter(|t| t.starts_with("CARTESIAN_POINT")) {
        let c: Vec<f64> = t
            .split("',(")
            .nth(1)
            .unwrap()
            .trim_end_matches(')')
            .split(',')
            .map(|x| x.parse().unwrap())
            .collect();
        for k in 0..3 {
            smn[k] = smn[k].min(c[k]);
            smx[k] = smx[k].max(c[k]);
        }
    }
    for k in 0..3 {
        // the axis marker at the origin counts as a point; control points may overshoot the
        // surface slightly, so allow 1 % of the extent
        let (lo, hi) = (mn[k].min(0.0), mx[k].max(0.0));
        let tol = 0.01 * (hi - lo) + 1.0;
        assert!((smx[k] - hi).abs() < tol, "max {k}: {} vs {hi}", smx[k]);
        assert!((smn[k] - lo).abs() < tol, "min {k}: {} vs {lo}", smn[k]);
    }
}

#[test]
fn vsp3_is_well_formed_and_matches_the_model() {
    use acd_oml::export::vsp3::vsp3;
    for f in [
        "fighter.toml",
        "layout_vtol_tiltrotor.toml",
        "layout_twin_boom.toml",
    ] {
        let d = run(f);
        let af = &d.airframe;
        let text = vsp3(af);
        let doc = roxmltree::Document::parse(&text).expect("well-formed XML");
        let root = doc.root_element();
        assert_eq!(root.tag_name().name(), "Vsp_Geometry");
        let geoms: Vec<_> = root
            .descendants()
            .filter(|n| n.has_tag_name("Geom"))
            .collect();
        assert_eq!(
            geoms.len(),
            af.surfaces.len() + af.bodies.len() + af.rotors.len(),
            "{f}"
        );
        // unique ids on every parameter and container
        let mut ids = std::collections::HashSet::new();
        for n in root.descendants() {
            if let Some(id) = n.attribute("ID") {
                assert_eq!(id.len(), 10);
                assert!(id.chars().all(|c| c.is_ascii_uppercase()));
                assert!(ids.insert(id.to_string()), "duplicate id {id}");
            }
        }
        // geometry types
        let ty = |n: &roxmltree::Node| {
            n.descendants()
                .find(|d| d.has_tag_name("TypeName"))
                .and_then(|d| d.text())
                .unwrap()
                .to_string()
        };
        let n_of = |t: &str| geoms.iter().filter(|g| ty(g) == t).count();
        assert_eq!(n_of("Wing"), af.surfaces.len());
        assert_eq!(n_of("Fuselage"), af.bodies.len());
        assert_eq!(n_of("Propeller"), af.rotors.len());
        // wing panels: spans add up to the semi-span, chords match the sections
        let parm = |n: &roxmltree::Node, name: &str| -> f64 {
            n.children()
                .find(|c| c.has_tag_name(name))
                .unwrap_or_else(|| panic!("{name} missing"))
                .attribute("Value")
                .unwrap()
                .parse()
                .unwrap()
        };
        for (sf, g) in af
            .surfaces
            .iter()
            .zip(geoms.iter().filter(|g| ty(g) == "Wing"))
        {
            let panels: Vec<_> = g
                .descendants()
                .filter(|n| n.tag_name().name().starts_with("XSec_"))
                .collect();
            assert_eq!(panels.len(), sf.sections.len() - 1);
            let span: f64 = panels.iter().map(|p| parm(p, "Span")).sum();
            let semi = sf.semi_span();
            // panel span is along the panel, so it is at least the projected extent
            assert!(
                span >= semi * (1.0 - 1e-6) && span <= semi * 1.3,
                "{span} {semi}"
            );
            assert!((parm(&panels[0], "Root_Chord") - sf.sections[0].chord).abs() < 1e-6);
            let last = sf.sections.last().unwrap();
            assert!((parm(panels.last().unwrap(), "Tip_Chord") - last.chord).abs() < 1e-6);
            let curves = g
                .descendants()
                .filter(|n| n.tag_name().name().starts_with("XSecCurve_"))
                .count();
            assert_eq!(curves, sf.sections.len());
        }
        let fus = af.fuselage().unwrap();
        let fg = geoms.iter().find(|g| ty(g) == "Fuselage").unwrap();
        assert!(
            (parm(
                fg.descendants()
                    .find(|n| n.has_tag_name("Design"))
                    .as_ref()
                    .unwrap(),
                "Length"
            ) - fus.length())
            .abs()
                < 1e-6
        );
    }
}
