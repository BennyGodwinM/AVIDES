//! Geometry check of the exported triangle mesh (P-LAY-02): every part should be a closed solid
//! with outward normals that does not cut through itself.
//!
//! Each part is checked on its own: parts are exported as separate solids and are meant to
//! overlap (a wing runs into the fuselage). Faces lying in the same plane are not tested against
//! each other.

use crate::mesh::{airframe_parts, weld, Part};
use crate::model::Airframe;
use std::collections::HashMap;

type P = [f64; 3];

/// One thing wrong with one part.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct MeshIssue {
    pub part: String,
    pub text: String,
}

impl std::fmt::Display for MeshIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.part, self.text)
    }
}

/// Check the parts that the STL and STEP exports write.
pub fn check(af: &Airframe) -> Vec<MeshIssue> {
    check_parts(&airframe_parts(af, true, true))
}

pub fn check_parts(parts: &[Part]) -> Vec<MeshIssue> {
    let mut out = Vec::new();
    for part in parts {
        let mut add = |text: String| {
            out.push(MeshIssue {
                part: part.name.clone(),
                text,
            })
        };
        let (pts, tris) = weld(&part.mesh);
        if tris.is_empty() {
            add("has no faces".into());
            continue;
        }
        let flat = tris.iter().filter(|t| area2(&pts, t) < 1e-18).count();
        if flat > 0 {
            add(format!("{flat} faces have no area"));
        }
        // Each edge of a closed, consistently wound mesh is used once in each direction.
        let mut edges: HashMap<(usize, usize), (u32, u32)> = HashMap::new();
        for t in &tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let e = edges.entry((a.min(b), a.max(b))).or_default();
                if a < b {
                    e.0 += 1;
                } else {
                    e.1 += 1;
                }
            }
        }
        let open = edges.values().filter(|e| e.0 + e.1 != 2).count();
        let wound = edges
            .values()
            .filter(|e| e.0 + e.1 == 2 && e.0 != 1)
            .count();
        if open > 0 {
            add(format!("not watertight ({open} open or shared edges)"));
        }
        if wound > 0 {
            add(format!("normals are not consistent ({wound} edges)"));
        } else if open == 0 && part.mesh.volume() < 0.0 {
            add("normals point inward".into());
        }
        let n = self_intersections(&pts, &tris);
        if n > 0 {
            add(format!("intersects itself ({n} pairs of faces)"));
        }
    }
    out
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Square of twice the area (m4).
fn area2(pts: &[P], t: &[usize; 3]) -> f64 {
    let n = cross(sub(pts[t[1]], pts[t[0]]), sub(pts[t[2]], pts[t[0]]));
    dot(n, n)
}

/// Does the segment `p`-`q` pass through the inside of triangle `t`? Touching does not count.
fn crosses(p: P, q: P, t: [P; 3]) -> bool {
    const EPS: f64 = 1e-7;
    let (d, e1, e2) = (sub(q, p), sub(t[1], t[0]), sub(t[2], t[0]));
    let h = cross(d, e2);
    let det = dot(e1, h);
    // Parallel to the plane (relative to the sizes involved), or a triangle with no area.
    if det * det <= 1e-18 * dot(d, d) * dot(e1, e1) * dot(e2, e2) {
        return false;
    }
    let s = sub(p, t[0]);
    let u = dot(s, h) / det;
    let w = cross(s, e1);
    let v = dot(d, w) / det;
    let at = dot(e2, w) / det;
    u > EPS && v > EPS && u + v < 1.0 - EPS && at > EPS && at < 1.0 - EPS
}

/// Pairs of faces without a common corner where an edge of one passes through the other.
fn self_intersections(pts: &[P], tris: &[[usize; 3]]) -> usize {
    let bounds: Vec<([f64; 3], [f64; 3])> = tris
        .iter()
        .map(|t| {
            let mut lo = pts[t[0]];
            let mut hi = lo;
            for &i in &t[1..] {
                for k in 0..3 {
                    lo[k] = lo[k].min(pts[i][k]);
                    hi[k] = hi[k].max(pts[i][k]);
                }
            }
            (lo, hi)
        })
        .collect();
    // Sweep along x so only faces that are near each other are compared.
    let mut order: Vec<usize> = (0..tris.len()).collect();
    order.sort_by(|a, b| bounds[*a].0[0].total_cmp(&bounds[*b].0[0]));
    let mut n = 0;
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if bounds[j].0[0] > bounds[i].1[0] {
                break;
            }
            if (1..3).any(|a| bounds[j].0[a] > bounds[i].1[a] || bounds[i].0[a] > bounds[j].1[a])
                || tris[i].iter().any(|v| tris[j].contains(v))
            {
                continue;
            }
            let (a, b) = (tris[i].map(|v| pts[v]), tris[j].map(|v| pts[v]));
            if (0..3).any(|e| crosses(a[e], a[(e + 1) % 3], b))
                || (0..3).any(|e| crosses(b[e], b[(e + 1) % 3], a))
            {
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{Mesh, PartKind};

    fn tetra(at: P) -> Mesh {
        let v = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]
            .map(|p| [p[0] + at[0], p[1] + at[1], p[2] + at[2]]);
        Mesh {
            v: v.to_vec(),
            t: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
        }
    }
    fn texts(m: Mesh) -> Vec<String> {
        check_parts(&[Part {
            name: "p".into(),
            kind: PartKind::Body,
            mesh: m,
        }])
        .into_iter()
        .map(|i| i.text)
        .collect()
    }

    #[test]
    fn closed_outward_solid_passes() {
        assert!(
            texts(tetra([0.0; 3])).is_empty(),
            "{:?}",
            texts(tetra([0.0; 3]))
        );
    }

    #[test]
    fn holes_flips_and_self_intersection_are_listed() {
        let mut hole = tetra([0.0; 3]);
        hole.t.pop();
        assert!(texts(hole)[0].contains("not watertight"));
        let mut flipped = tetra([0.0; 3]);
        flipped.t[0].swap(1, 2);
        assert!(texts(flipped)[0].contains("not consistent"));
        let mut inward = tetra([0.0; 3]);
        inward.t.iter_mut().for_each(|t| t.swap(1, 2));
        assert_eq!(texts(inward), ["normals point inward"]);
        // Two solids in one part that cut into each other.
        let mut two = tetra([0.0; 3]);
        let other = tetra([0.2, 0.2, 0.1]);
        two.v.extend(other.v);
        two.t.extend(other.t.iter().map(|t| t.map(|i| i + 4)));
        assert!(texts(two)[0].contains("intersects itself"));
    }

    #[test]
    fn a_design_folded_into_itself_is_listed_and_a_clean_one_passes() {
        let p =
            acd_core::Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        let sol = acd_core::solve(&p);
        let inp = crate::OmlInputs::from_solution(&p, &sol, Default::default()).unwrap();
        let mut af = crate::design(&inp).airframe;
        assert!(check(&af).is_empty(), "{:?}", check(&af));
        // A wide station doubles back over the ones before it and the next one tucks inside.
        let s = &mut af.bodies[0].sections;
        let k = s.len() / 2;
        s[k + 1].x = s[k - 4].x;
        s[k + 1].width *= 2.0;
        s[k + 1].height *= 2.0;
        s[k + 2].width *= 0.4;
        s[k + 2].height *= 0.4;
        let issues = check(&af);
        assert!(
            issues
                .iter()
                .any(|i| i.part == af.bodies[0].name && i.text.contains("intersects")),
            "{issues:?}"
        );
    }
}
