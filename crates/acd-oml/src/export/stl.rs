//! STL export (binary and ASCII) of the OML.

use crate::mesh::{airframe_parts, Mesh};
use crate::model::Airframe;

fn normal(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * w[2] - u[2] * w[1],
        u[2] * w[0] - u[0] * w[2],
        u[0] * w[1] - u[1] * w[0],
    ];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-300);
    [n[0] / l, n[1] / l, n[2] / l]
}

fn all_tris(af: &Airframe, rotors: bool, gear: bool) -> Vec<[[f64; 3]; 3]> {
    let mut v = Vec::new();
    for p in airframe_parts(af, rotors, gear) {
        let m: &Mesh = &p.mesh;
        for t in &m.t {
            v.push([m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]]);
        }
    }
    v
}

/// Binary STL in millimetres (CAD convention), all parts in one solid.
pub fn binary(af: &Airframe, rotors: bool, gear: bool) -> Vec<u8> {
    let tris = all_tris(af, rotors, gear);
    let mut out = vec![0u8; 80];
    let hdr = format!("acd-oml {}", af.name);
    out[..hdr.len().min(80)].copy_from_slice(&hdr.as_bytes()[..hdr.len().min(80)]);
    out.extend((tris.len() as u32).to_le_bytes());
    for t in tris {
        let n = normal(t[0], t[1], t[2]);
        for c in n {
            out.extend((c as f32).to_le_bytes());
        }
        for p in t {
            for c in p {
                out.extend(((c * 1000.0) as f32).to_le_bytes());
            }
        }
        out.extend([0u8; 2]);
    }
    out
}

pub fn ascii(af: &Airframe, rotors: bool, gear: bool) -> String {
    let mut s = String::from("solid oml\n");
    for t in all_tris(af, rotors, gear) {
        let n = normal(t[0], t[1], t[2]);
        s += &format!(
            "facet normal {:e} {:e} {:e}\n outer loop\n",
            n[0], n[1], n[2]
        );
        for p in t {
            s += &format!(
                "  vertex {:e} {:e} {:e}\n",
                p[0] * 1000.0,
                p[1] * 1000.0,
                p[2] * 1000.0
            );
        }
        s += " endloop\nendfacet\n";
    }
    s += "endsolid oml\n";
    s
}
