use acd_core::project::Project;
use acd_oml::export::{iges, step};
use acd_oml::*;
use std::collections::{HashMap, HashSet};

fn run(file: &str) -> Design {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    let sol = acd_core::solve::solve(&p);
    let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).expect("feasible");
    design(&inp)
}

/// Entity id -> (line start, text) for every `#n=...;` record in DATA.
fn entities(s: &str) -> HashMap<usize, String> {
    let data = s.split("DATA;\n").nth(1).unwrap();
    let mut m = HashMap::new();
    for l in data.lines() {
        if let Some(r) = l.strip_prefix('#') {
            let (id, rest) = r.split_once('=').unwrap();
            assert!(l.ends_with(';'));
            assert!(m.insert(id.parse().unwrap(), rest.to_string()).is_none());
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

/// Every directed edge of the welded part is matched by exactly one reverse edge (closed, outward).
fn check_closed(af: &Airframe) {
    for part in mesh::airframe_parts(af, true, true) {
        let m = &part.mesh;
        let mut map: HashMap<[i64; 3], usize> = HashMap::new();
        let id: Vec<usize> =
            m.v.iter()
                .map(|p| {
                    let k = [0, 1, 2].map(|i| (p[i] * 1e9).round() as i64);
                    let n = map.len();
                    *map.entry(k).or_insert(n)
                })
                .collect();
        let mut de: HashMap<(usize, usize), u32> = HashMap::new();
        for t in &m.t {
            let a = [id[t[0] as usize], id[t[1] as usize], id[t[2] as usize]];
            if a[0] == a[1] || a[1] == a[2] || a[0] == a[2] {
                continue;
            }
            for k in 0..3 {
                *de.entry((a[k], a[(k + 1) % 3])).or_default() += 1;
            }
        }
        for (&(a, b), &c) in &de {
            assert_eq!(c, 1, "{}: directed edge repeated", part.name);
            assert!(de.contains_key(&(b, a)), "{}: open edge", part.name);
        }
        assert!(m.volume() > 0.0, "{}: inward-facing mesh", part.name);
    }
}

fn check_step(af: &Airframe) {
    check_closed(af);
    let s = step::step(af, true, true);
    assert!(s.starts_with("ISO-10303-21;") && s.trim_end().ends_with("END-ISO-10303-21;"));
    assert!(s.contains("AUTOMOTIVE_DESIGN"));
    let e = entities(&s);
    for (id, t) in &e {
        for r in refs(t) {
            assert!(e.contains_key(&r), "#{id} references missing #{r}");
            assert!(r != *id);
        }
    }
    let parts = mesh::airframe_parts(af, true, true).len();
    assert_eq!(count(&e, "FACETED_BREP"), parts);
    assert_eq!(count(&e, "CLOSED_SHELL"), parts);
    assert_eq!(count(&e, "PRODUCT("), parts);
    assert_eq!(count(&e, "SHAPE_DEFINITION_REPRESENTATION"), parts);
    let faces = count(&e, "FACE_SURFACE(");
    assert!(faces > 100);
    assert_eq!(count(&e, "POLY_LOOP"), faces);
    assert_eq!(count(&e, "FACE_OUTER_BOUND"), faces);
    // each loop has three distinct CARTESIAN_POINTs
    for t in e.values().filter(|t| t.starts_with("POLY_LOOP")) {
        let r = refs(t);
        assert_eq!(r.len(), 3);
        let u: HashSet<_> = r.iter().collect();
        assert_eq!(u.len(), 3);
        assert!(r.iter().all(|i| e[i].starts_with("CARTESIAN_POINT")));
    }
    // dump for external CAD verification
    if let Ok(dir) = std::env::var("ACD_EXPORT_DIR") {
        std::fs::write(format!("{dir}/{}.step", af.name), &s).unwrap();
        let vols: Vec<String> = mesh::airframe_parts(af, true, true)
            .iter()
            .map(|p| {
                format!(
                    "{} {:.3} {:.3}",
                    p.name,
                    p.mesh.volume() * 1e9,
                    p.mesh.area() * 1e6
                )
            })
            .collect();
        std::fs::write(format!("{dir}/{}.vol", af.name), vols.join("\n")).unwrap();
        std::fs::write(format!("{dir}/{}.igs", af.name), iges::iges(af, true, true)).unwrap();
    }
}

fn check_iges(af: &Airframe) {
    let s = iges::iges(af, true, true);
    let mut sect = HashMap::<char, usize>::new();
    for l in s.lines() {
        assert_eq!(l.len(), 80, "{l:?}");
        let c = l.chars().nth(72).unwrap();
        let seq: usize = l[73..].trim().parse().unwrap();
        let n = sect.entry(c).or_insert(0);
        *n += 1;
        if c != 'T' {
            assert_eq!(seq, *n);
        }
    }
    let t = s.lines().last().unwrap();
    assert!(t.starts_with('T') || t.contains('T'));
    let tri: usize = mesh::airframe_parts(af, true, true)
        .iter()
        .map(|p| p.mesh.t.len())
        .sum();
    assert_eq!(sect[&'D'], 2 * tri);
    assert_eq!(
        s.lines().filter(|l| l.starts_with("     128")).count(),
        2 * tri
    );
    assert_eq!(
        t[..32],
        format!(
            "S{:07}G{:07}D{:07}P{:07}",
            sect[&'S'], sect[&'G'], sect[&'D'], sect[&'P']
        )
    );
}

#[test]
fn step_and_iges_trainer() {
    let d = run("turboprop_trainer.toml");
    let mut af = d.airframe;
    af.name = "trainer".into();
    check_step(&af);
    check_iges(&af);
}

#[test]
fn step_and_iges_fighter() {
    let d = run("fighter.toml");
    let mut af = d.airframe;
    af.name = "fighter".into();
    check_step(&af);
    check_iges(&af);
}

fn test_blades(radius: f64) -> blades::BladeSet {
    let n = 8;
    let hub = 0.15 * radius;
    let sections = (0..n)
        .map(|i| {
            let f = i as f64 / (n - 1) as f64;
            let r = hub + f * (radius - hub);
            blades::BladeSection {
                r,
                chord: radius * (0.16 - 0.09 * f),
                beta_deg: 45.0 - 30.0 * f,
                t_c: 0.20 - 0.12 * f,
            }
        })
        .collect();
    blades::BladeSet {
        radius,
        hub_radius: hub,
        n_blades: 2,
        sections,
    }
}

#[test]
fn propeller_blades_replace_disk_and_stay_closed() {
    let mut d = run("turboprop_trainer.toml");
    let before = mesh::airframe_parts(&d.airframe, true, true);
    let rotors: Vec<Rotor> = d.airframe.rotors.clone();
    assert!(!rotors.is_empty());
    // Designed for a different radius: stations are scaled to the airframe rotor.
    let n = d
        .set_propeller(test_blades(rotors[0].radius * 1.2))
        .unwrap();
    assert_eq!(n, rotors.len());
    assert!(d.report.notes.iter().any(|s| s.contains("scaled by")));
    let af = &d.airframe;
    check_step(af);
    check_iges(af);
    let after = mesh::airframe_parts(af, true, true);
    assert_eq!(before.len(), after.len());
    for r in &rotors {
        let p = after.iter().find(|p| p.name == r.name).unwrap();
        let ax = r.axis();
        let mut rmax = 0.0f64;
        for q in &p.mesh.v {
            let rel = [q[0] - r.hub[0], q[1] - r.hub[1], q[2] - r.hub[2]];
            let along = rel[0] * ax[0] + rel[1] * ax[1] + rel[2] * ax[2];
            let rad = (rel.iter().map(|x| x * x).sum::<f64>() - along * along).sqrt();
            rmax = rmax.max(rad);
        }
        // Tip radius matches the airframe rotor radius (tip chord adds a little at the section).
        assert!(rmax >= r.radius * 0.999 && rmax < r.radius * 1.03, "{rmax}");
        assert!(p.mesh.volume() > 0.0);
        // Blade count: vertices are a multiple of the blade vertex count.
        assert_eq!(p.mesh.v.len() % r.blades as usize, 0);
        let one = after
            .iter()
            .find(|q| q.name == r.name)
            .unwrap()
            .mesh
            .v
            .len()
            / r.blades as usize;
        assert_eq!(one, 8 * 33 + 2);
        // Disk is gone: much less volume than the disk.
        let disk = before.iter().find(|q| q.name == r.name).unwrap();
        assert!(p.mesh.volume() < disk.mesh.volume());
    }
}

#[test]
fn propeller_blades_on_tilt_rotor_and_without_blades_disk_remains() {
    let d0 = run("layout_vtol_tiltrotor.toml");
    let disk_parts = mesh::airframe_parts(&d0.airframe, true, true);
    let mut d = d0;
    let r = d.airframe.rotors[0].clone();
    d.set_propeller(test_blades(r.radius)).unwrap();
    check_closed(&d.airframe);
    let parts = mesh::airframe_parts(&d.airframe, true, true);
    let a = disk_parts.iter().find(|p| p.name == r.name).unwrap();
    let b = parts.iter().find(|p| p.name == r.name).unwrap();
    assert_ne!(a.mesh.v.len(), b.mesh.v.len());
    // Without blade data nothing changes.
    let mut af = d.airframe.clone();
    af.blades = None;
    let c = mesh::airframe_parts(&af, true, true);
    assert_eq!(
        c.iter().map(|p| p.mesh.v.len()).sum::<usize>(),
        disk_parts.iter().map(|p| p.mesh.v.len()).sum::<usize>()
    );
}

#[test]
fn blade_json_schema_and_overrides_field() {
    let j = r#"{"schema":"acd-prop-blade/1","n_blades":3,"radius":1.0,"hub_radius":0.15,"pitch_offset_deg":0.0,
      "sections":[{"r":0.15,"chord":0.1,"beta_deg":40.0,"t_c":0.15,"leading_edge":[0,0,0],"trailing_edge":[0,0,0]},
                  {"r":1.0,"chord":0.05,"beta_deg":15.0,"t_c":0.08,"leading_edge":[0,0,0],"trailing_edge":[0,0,0]}]}"#;
    let b = blades::BladeSet::from_blade_json(j).unwrap();
    assert_eq!(b.sections.len(), 2);
    assert!(blades::BladeSet::from_blade_json(&j.replace("blade/1", "blade/9")).is_err());
    let ov: Overrides = toml::from_str("propeller = \"p.toml\"").unwrap();
    assert_eq!(ov.propeller.as_deref(), Some("p.toml"));
}
