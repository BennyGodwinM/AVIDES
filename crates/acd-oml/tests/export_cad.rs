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
