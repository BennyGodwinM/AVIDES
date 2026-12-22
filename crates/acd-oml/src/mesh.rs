//! Triangle meshes of the OML: lofted lifting surfaces, superellipse bodies, rotor disks, tires.

use crate::airfoil;
use crate::blades::{BladeSection, BladeSet};
use crate::model::*;

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub v: Vec<[f64; 3]>,
    pub t: Vec<[u32; 3]>,
}

#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub kind: PartKind,
    pub mesh: Mesh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    Surface,
    Body,
    Rotor,
    Gear,
    /// A hinged control surface, drawn on top of its wing (3D view only).
    Control,
}

impl Mesh {
    fn quad_grid(rows: &[Vec<[f64; 3]>], closed_ring: bool) -> Mesh {
        let mut m = Mesh::default();
        let w = rows[0].len();
        for r in rows {
            m.v.extend(r.iter().cloned());
        }
        let ring = if closed_ring { w } else { w - 1 };
        for i in 0..rows.len() - 1 {
            for j in 0..ring {
                let j2 = (j + 1) % w;
                let a = (i * w + j) as u32;
                let b = (i * w + j2) as u32;
                let c = ((i + 1) * w + j) as u32;
                let d = ((i + 1) * w + j2) as u32;
                m.t.push([a, b, d]);
                m.t.push([a, d, c]);
            }
        }
        m
    }
    fn append(&mut self, o: Mesh) {
        let off = self.v.len() as u32;
        self.v.extend(o.v);
        self.t.extend(
            o.t.into_iter()
                .map(|t| [t[0] + off, t[1] + off, t[2] + off]),
        );
    }
    /// Cap a ring of vertex indices (fan from the centroid).
    fn cap(&mut self, ring: &[u32], flip: bool) {
        let n = ring.len() as f64;
        let c = ring.iter().fold([0.0; 3], |a, &i| {
            let p = self.v[i as usize];
            [a[0] + p[0] / n, a[1] + p[1] / n, a[2] + p[2] / n]
        });
        let ci = self.v.len() as u32;
        self.v.push(c);
        for k in 0..ring.len() {
            let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
            self.t.push(if flip { [ci, b, a] } else { [ci, a, b] });
        }
    }
    pub fn area(&self) -> f64 {
        self.t
            .iter()
            .map(|t| {
                let (a, b, c) = (
                    self.v[t[0] as usize],
                    self.v[t[1] as usize],
                    self.v[t[2] as usize],
                );
                let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let n = [
                    u[1] * w[2] - u[2] * w[1],
                    u[2] * w[0] - u[0] * w[2],
                    u[0] * w[1] - u[1] * w[0],
                ];
                0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
            })
            .sum()
    }
    /// Signed enclosed volume (positive for outward-facing triangles).
    pub fn volume(&self) -> f64 {
        self.t
            .iter()
            .map(|t| {
                let (a, b, c) = (
                    self.v[t[0] as usize],
                    self.v[t[1] as usize],
                    self.v[t[2] as usize],
                );
                (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 6.0
            })
            .sum()
    }
}

/// Weld coincident vertices (1 nm in model metres) and drop triangles that lose a corner.
pub(crate) fn weld(m: &Mesh) -> (Vec<[f64; 3]>, Vec<[usize; 3]>) {
    let mut map: std::collections::HashMap<[i64; 3], usize> = Default::default();
    let mut pts: Vec<[f64; 3]> = Vec::new();
    let mut idx = Vec::with_capacity(m.v.len());
    for p in &m.v {
        let key = [
            (p[0] * 1e9).round() as i64,
            (p[1] * 1e9).round() as i64,
            (p[2] * 1e9).round() as i64,
        ];
        let i = *map.entry(key).or_insert_with(|| {
            pts.push(*p);
            pts.len() - 1
        });
        idx.push(i);
    }
    let mut tris = Vec::new();
    for t in &m.t {
        let (a, b, c) = (idx[t[0] as usize], idx[t[1] as usize], idx[t[2] as usize]);
        if a != b && b != c && a != c {
            tris.push([a, b, c]);
        }
    }
    (pts, tris)
}

fn rot_x(p: V3, deg: f64) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
}
pub(crate) fn rot_z(p: V3, deg: f64) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Section of a surface at span station `y`: the airfoil outline `pts` (chord units) placed with
/// chord, sweep, dihedral, twist, cant and the root position. Shared by the triangle mesh and the
/// smooth STEP loft so both describe the same sections.
pub(crate) fn section_row(s: &Surface, y: f64, mirror: bool, pts: &[[f64; 2]]) -> Vec<V3> {
    let c = s.chord_at(y);
    let xl = s.x_le_at(y);
    let tw = s.interp(y, |q| q.twist) + s.incidence_deg;
    let zoff = s.interp(y, |q| q.z);
    let mut row = Vec::new();
    for p in pts {
        // Airfoil plane: chordwise x, thickness z; twist about the quarter chord.
        let (xr, zr) = (p[0] - 0.25, p[1]);
        let (st, ct) = (-tw.to_radians()).sin_cos();
        let xr2 = xr * ct - zr * st;
        let zr2 = xr * st + zr * ct;
        let lx = xl + (xr2 + 0.25) * c;
        let lz = zr2 * c;
        let q: V3 = if s.vertical {
            // Fin: span along z, thickness along y.
            [lx, lz * if mirror { -1.0 } else { 1.0 }, y]
        } else {
            let yy = if mirror { -y } else { y };
            let q0 = [lx, yy, zoff + lz];
            if s.cant_deg.abs() > 1e-9 {
                rot_x(
                    [q0[0], q0[1], q0[2] - zoff],
                    if mirror { -s.cant_deg } else { s.cant_deg },
                )
            } else {
                q0
            }
        };
        let q = if s.yaw_deg != 0.0 {
            rot_z(q, s.yaw_deg)
        } else {
            q
        };
        row.push(add(q, s.root_le));
    }
    row
}

/// One half (y >= 0 side, or the whole of an unmirrored fin) of a surface.
fn half_surface(s: &Surface, mirror: bool, n_chord: usize, n_span: usize) -> Mesh {
    let mut rows: Vec<Vec<[f64; 3]>> = Vec::new();
    let semi = s.semi_span();
    for k in 0..=n_span {
        // Cosine spacing in span for tip resolution.
        let u = 0.5 * (1.0 - (std::f64::consts::PI * k as f64 / n_span as f64).cos());
        let y = u * semi;
        let pts = s.outline_at(y, n_chord);
        let row = section_row(s, y, mirror, &pts);
        rows.push(row);
    }
    let mut m = Mesh::quad_grid(&rows, true);
    // Tip cap.
    let w = rows[0].len();
    let ring: Vec<u32> = ((rows.len() - 1) * w..rows.len() * w)
        .map(|i| i as u32)
        .collect();
    m.cap(&ring, false);
    m
}

fn poly_area(p: &[[f64; 2]]) -> f64 {
    let n = p.len();
    0.5 * (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        .abs()
}

/// Span stations of a surface between `y0` and its tip: `per_seg` steps in every segment (so the
/// kinks of the piecewise-linear planform are hit), as (y, weight) midpoint-rule pairs.
fn span_steps(s: &Surface, y0: f64, per_seg: usize) -> Vec<(f64, f64)> {
    let mut out = vec![];
    for w in s.sections.windows(2) {
        let (a, b) = (w[0].y.max(y0), w[1].y);
        if b <= a {
            continue;
        }
        for i in 0..per_seg {
            let h = (b - a) / per_seg as f64;
            out.push((a + (i as f64 + 0.5) * h, h));
        }
    }
    out
}

/// Cross-section area normal to the span at station `y` (m2): the area of the airfoil outline
/// (real profile or NACA shape) scaled by the local chord.
pub fn section_area(s: &Surface, y: f64) -> f64 {
    let c = s.chord_at(y);
    c * c * poly_area(&s.outline_at(y, 48))
}

/// Area of the airfoil outline between chord fractions `x0` and `x1` (chord units), by clipping
/// the outline polygon.
fn clipped_area(p: &[[f64; 2]], x0: f64, x1: f64) -> f64 {
    let clip = |pts: Vec<[f64; 2]>, keep: &dyn Fn(f64) -> bool, edge: f64| -> Vec<[f64; 2]> {
        let n = pts.len();
        let mut out = vec![];
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let (ka, kb) = (keep(a[0]), keep(b[0]));
            if ka {
                out.push(a);
            }
            if ka != kb {
                let t = (edge - a[0]) / (b[0] - a[0]);
                out.push([edge, a[1] + t * (b[1] - a[1])]);
            }
        }
        out
    };
    let q = clip(p.to_vec(), &|x| x >= x0, x0);
    if q.len() < 3 {
        return 0.0;
    }
    let q = clip(q, &|x| x <= x1, x1);
    if q.len() < 3 {
        return 0.0;
    }
    poly_area(&q)
}

/// Wing box volume for fuel (m3, both halves): the part of the real section between the chord
/// fractions `x0` and `x1`, from span station `y0` to `y1`, times `fill` (sealing, ribs, vents).
pub fn surface_box_volume(s: &Surface, y0: f64, y1: f64, x0: f64, x1: f64, fill: f64) -> f64 {
    if y1 <= y0 {
        return 0.0;
    }
    let sides = if s.symmetric { 2.0 } else { 1.0 };
    let n = 60;
    let h = (y1 - y0) / n as f64;
    let v: f64 = (0..n)
        .map(|i| {
            let y = y0 + (i as f64 + 0.5) * h;
            let c = s.chord_at(y);
            c * c * clipped_area(&s.outline_at(y, 48), x0, x1) * h
        })
        .sum();
    sides * fill * v
}

/// Volume enclosed by the surface (m3, both halves of a symmetric one): the integral of the
/// section area over the span. Exact for the sheared, canted and yawed lofts the builder makes.
pub fn surface_volume(s: &Surface) -> f64 {
    let sides = if s.symmetric { 2.0 } else { 1.0 };
    let v: f64 = span_steps(s, 0.0, 12)
        .into_iter()
        .map(|(y, h)| section_area(s, y) * h)
        .sum();
    v * sides
}

/// Wetted area (m2) of the surface outside span station `y0` (the fuselage side): the area of
/// the lofted skin between consecutive sections plus the tip cap, both halves of a symmetric one.
/// The root of an unmirrored fin or boom attachment is not wetted.
pub fn surface_wetted(s: &Surface, y0: f64) -> f64 {
    let sides = if s.symmetric { 2.0 } else { 1.0 };
    let tri = |a: V3, b: V3, c: V3| {
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ];
        0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
    };
    let mut ys: Vec<f64> = vec![];
    for (y, h) in span_steps(s, y0, 12) {
        if ys.is_empty() {
            ys.push(y - 0.5 * h);
        }
        ys.push(y + 0.5 * h);
    }
    if ys.len() < 2 {
        return 0.0;
    }
    let rows: Vec<Vec<V3>> = ys
        .iter()
        .map(|&y| section_row(s, y, false, &s.outline_at(y, 48)))
        .collect();
    let mut a = 0.0;
    for r in rows.windows(2) {
        let n = r[0].len();
        for i in 0..n {
            let j = (i + 1) % n;
            a += tri(r[0][i], r[0][j], r[1][i]) + tri(r[0][j], r[1][j], r[1][i]);
        }
    }
    // Tip cap.
    let y_tip = *ys.last().unwrap();
    let cap = s.chord_at(y_tip).powi(2) * poly_area(&s.outline_at(y_tip, 48));
    (a + cap) * sides
}

pub fn surface_mesh(s: &Surface, n_chord: usize, n_span: usize) -> Mesh {
    let mut m = half_surface(s, false, n_chord, n_span);
    if s.symmetric {
        // Mirror half: reverse winding so normals point outward.
        let mut r = half_surface(s, true, n_chord, n_span);
        for t in r.t.iter_mut() {
            t.swap(1, 2);
        }
        m.append(r);
    } else {
        // Single (unmirrored) surface: close the root section too.
        let w = half_row_len(s, n_chord);
        let root: Vec<u32> = (0..w as u32).collect();
        m.cap(&root, true);
    }
    if !s.vertical {
        // Horizontal surfaces are built with the opposite handedness to fins: flip to outward.
        for t in m.t.iter_mut() {
            t.swap(1, 2);
        }
    }
    m
}

fn half_row_len(s: &Surface, n_chord: usize) -> usize {
    s.outline_at(0.0, n_chord).len()
}

fn superellipse_pt(w: f64, h: f64, n: f64, th: f64) -> (f64, f64) {
    let (s, c) = th.sin_cos();
    let e = 2.0 / n.max(1.0);
    (
        0.5 * w * c.signum() * c.abs().powf(e),
        0.5 * h * s.signum() * s.abs().powf(e),
    )
}

fn body_mesh_at(b: &Body, y_off: f64, n_ring: usize) -> Mesh {
    let mut rows = Vec::new();
    for s in &b.sections {
        let mut row = Vec::new();
        for j in 0..n_ring {
            let th = 2.0 * std::f64::consts::PI * j as f64 / n_ring as f64;
            let (yy, zz) = superellipse_pt(s.width.max(1e-4), s.height.max(1e-4), s.n, th);
            row.push([s.x, y_off + yy, s.zc + zz]);
        }
        rows.push(row);
    }
    let mut m = Mesh::quad_grid(&rows, true);
    let w = n_ring as u32;
    let first: Vec<u32> = (0..w).collect();
    let last: Vec<u32> = ((rows.len() as u32 - 1) * w..rows.len() as u32 * w).collect();
    m.cap(&first, true);
    m.cap(&last, false);
    m
}

pub fn body_mesh(b: &Body, n_ring: usize) -> Vec<Mesh> {
    let mut v = vec![body_mesh_at(b, b.y, n_ring)];
    if b.symmetric {
        v.push(body_mesh_at(b, -b.y, n_ring));
    }
    v
}

/// The stopped blades of a lift rotor stowed in cruise: a thin bar along x through the hub.
fn stowed_mesh(r: &Rotor) -> Mesh {
    let c = crate::rotors::stowed_bar(r);
    let t = 0.01 * r.radius;
    let mut m = Mesh::default();
    for dz in [-0.5 * t, 0.5 * t] {
        for p in c {
            m.v.push([p[0], p[1], p[2] + dz]);
        }
    }
    let (lo, hi) = ([0u32, 1, 2, 3], [4u32, 5, 6, 7]);
    for j in 0..4u32 {
        let j2 = (j + 1) % 4;
        m.t.push([j, j2, 4 + j2]);
        m.t.push([j, 4 + j2, 4 + j]);
    }
    m.cap(&lo, true);
    m.cap(&hi, false);
    m
}

/// Thin cylinder for a rotor disk (non-structural) in the current tilt.
pub fn rotor_mesh(r: &Rotor, n: usize) -> Mesh {
    if r.stowed_in_cruise {
        return stowed_mesh(r);
    }
    let ax = r.axis();
    // Basis perpendicular to the axis, lateral = y.
    let u = [0.0, 1.0, 0.0];
    let v = [
        ax[1] * u[2] - ax[2] * u[1],
        ax[2] * u[0] - ax[0] * u[2],
        ax[0] * u[1] - ax[1] * u[0],
    ];
    let thick = 0.01 * r.radius;
    let mut m = Mesh::default();
    for k in 0..2 {
        for j in 0..n {
            let th = 2.0 * std::f64::consts::PI * j as f64 / n as f64;
            let (s, c) = th.sin_cos();
            let off = (k as f64 - 0.5) * thick;
            m.v.push([
                r.hub[0] + r.radius * (c * u[0] + s * v[0]) + off * ax[0],
                r.hub[1] + r.radius * (c * u[1] + s * v[1]) + off * ax[1],
                r.hub[2] + r.radius * (c * u[2] + s * v[2]) + off * ax[2],
            ]);
        }
    }
    let nn = n as u32;
    for j in 0..nn {
        let j2 = (j + 1) % nn;
        m.t.push([j, j2, nn + j2]);
        m.t.push([j, nn + j2, nn + j]);
    }
    let a: Vec<u32> = (0..nn).collect();
    let b: Vec<u32> = (nn..2 * nn).collect();
    m.cap(&a, true);
    m.cap(&b, false);
    m
}

/// Section rows (airfoil outline order, see [`airfoil::outline`]) of one blade in the blade frame
/// (x radial, y tangential, z along the thrust axis), scaled by `k` so the tip lands on the rotor
/// radius. Sharp tips (chord 0) get a minimum chord so no section collapses to a point.
pub(crate) fn blade_rows(set: &BladeSet, k: f64, n_chord: usize) -> Vec<Vec<V3>> {
    let min_chord = 0.002 * set.tip_r();
    set.sections
        .iter()
        .map(|s| {
            let s = &BladeSection {
                chord: s.chord.max(min_chord),
                ..*s
            };
            let (sb, cb) = s.beta_deg.to_radians().sin_cos();
            let le = [s.r, 0.25 * s.chord * cb, 0.25 * s.chord * sb];
            let te = [s.r, -0.75 * s.chord * cb, -0.75 * s.chord * sb];
            let nrm = [0.0, -sb, cb];
            airfoil::outline(s.t_c.max(0.01), 0.0, 0.0, n_chord)
                .into_iter()
                .map(|p| {
                    let off = p[1] * s.chord;
                    [0, 1, 2].map(|i| k * (le[i] + p[0] * (te[i] - le[i]) + off * nrm[i]))
                })
                .collect()
        })
        .collect()
}

/// Place a blade-frame point on blade number `j` of `n` of rotor `r`.
pub(crate) fn blade_to_world(r: &Rotor, j: u32, n: u32, p: V3) -> V3 {
    use std::f64::consts::PI;
    let ax = r.axis();
    let u = [0.0, 1.0, 0.0];
    let v = [
        ax[1] * u[2] - ax[2] * u[1],
        ax[2] * u[0] - ax[0] * u[2],
        ax[0] * u[1] - ax[1] * u[0],
    ];
    let (s, c) = (2.0 * PI * j as f64 / n.max(1) as f64).sin_cos();
    let er = [0, 1, 2].map(|i| c * u[i] + s * v[i]);
    let et = [0, 1, 2].map(|i| -s * u[i] + c * v[i]);
    [0, 1, 2].map(|i| r.hub[i] + p[0] * er[i] + p[1] * et[i] + p[2] * ax[i])
}

/// Lofted blades of a propeller: `r.blades` copies of the blade of `set` around the rotor axis at
/// the current tilt, scaled uniformly so the tip lands on the rotor radius. Each blade is a closed
/// shell (airfoil-like sections with the station t/c, chord and twist; root and tip capped).
pub fn propeller_mesh(r: &Rotor, set: &BladeSet, n_chord: usize) -> Mesh {
    let k = r.radius / set.tip_r();
    let rows = blade_rows(set, k, n_chord);
    let mut blade = Mesh::quad_grid(&rows, true);
    let w = rows[0].len() as u32;
    let first: Vec<u32> = (0..w).collect();
    let last: Vec<u32> = ((rows.len() as u32 - 1) * w..rows.len() as u32 * w).collect();
    blade.cap(&first, true);
    blade.cap(&last, false);
    if blade.volume() < 0.0 {
        for t in blade.t.iter_mut() {
            t.swap(1, 2);
        }
    }
    let n = r.blades.max(1);
    let mut m = Mesh::default();
    for j in 0..n {
        let mut b = blade.clone();
        for p in b.v.iter_mut() {
            *p = blade_to_world(r, j, n, *p);
        }
        m.append(b);
    }
    m
}

/// Tire as a cylinder along y.
pub fn tire_mesh(centre: V3, d: f64, w: f64, n: usize) -> Mesh {
    let mut m = Mesh::default();
    for k in 0..2 {
        for j in 0..n {
            let th = 2.0 * std::f64::consts::PI * j as f64 / n as f64;
            let (s, c) = th.sin_cos();
            m.v.push([
                centre[0] + 0.5 * d * c,
                centre[1] + (k as f64 - 0.5) * w,
                centre[2] + 0.5 * d * s,
            ]);
        }
    }
    let nn = n as u32;
    for j in 0..nn {
        let j2 = (j + 1) % nn;
        m.t.push([j, nn + j2, j2]);
        m.t.push([j, nn + j, nn + j2]);
    }
    let a: Vec<u32> = (0..nn).collect();
    let b: Vec<u32> = (nn..2 * nn).collect();
    m.cap(&a, false);
    m.cap(&b, true);
    m
}

/// Pivot pin of a tilting rotor: a short cylinder along the tilt axis through the pivot, longer than the
/// nacelle is wide so that it shows. Sized from the rotor radius.
pub fn pivot_mesh(r: &Rotor, n: usize) -> Option<Mesh> {
    let (c, a) = (r.pivot?, r.tilt_axis?);
    let len = 0.45 * r.radius;
    let rad = 0.04 * r.radius;
    // Any unit vectors u, v perpendicular to the axis.
    let h = if a[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let cr = |p: [f64; 3], q: [f64; 3]| {
        [
            p[1] * q[2] - p[2] * q[1],
            p[2] * q[0] - p[0] * q[2],
            p[0] * q[1] - p[1] * q[0],
        ]
    };
    let u = cr(a, h);
    let un = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    let u = [u[0] / un, u[1] / un, u[2] / un];
    let v = cr(a, u);
    let mut m = Mesh::default();
    for k in 0..2 {
        let off = (k as f64 - 0.5) * len;
        for j in 0..n {
            let th = 2.0 * std::f64::consts::PI * j as f64 / n as f64;
            let (s, co) = th.sin_cos();
            m.v.push([
                c[0] + off * a[0] + rad * (co * u[0] + s * v[0]),
                c[1] + off * a[1] + rad * (co * u[1] + s * v[1]),
                c[2] + off * a[2] + rad * (co * u[2] + s * v[2]),
            ]);
        }
    }
    let nn = n as u32;
    for j in 0..nn {
        let j2 = (j + 1) % nn;
        m.t.push([j, j2, nn + j2]);
        m.t.push([j, nn + j2, nn + j]);
    }
    let lo: Vec<u32> = (0..nn).collect();
    let hi: Vec<u32> = (nn..2 * nn).collect();
    m.cap(&lo, true);
    m.cap(&hi, false);
    Some(m)
}

/// All parts of the airframe. `rotors` and `gear` choose whether those are included.
/// Height of the airfoil outline `pts` (layout of [`airfoil::outline`] with `n` points per side)
/// at chord fraction `x`, upper or lower side.
fn outline_y(pts: &[[f64; 2]], n: usize, x: f64, upper: bool) -> f64 {
    // Upper side runs trailing edge (index 0) to leading edge (index n); lower side continues to the end.
    let side: Vec<[f64; 2]> = if upper {
        pts[..=n].iter().rev().copied().collect()
    } else {
        pts[n..].to_vec()
    };
    for w in side.windows(2) {
        if x <= w[1][0] {
            let t = (x - w[0][0]) / (w[1][0] - w[0][0]).max(1e-12);
            return w[0][1] * (1.0 - t) + w[1][1] * t;
        }
    }
    side.last().map_or(0.0, |p| p[1])
}

/// Mesh of one hinged control surface of `s` (one half): the part of the airfoil behind the
/// hinge line, between the control's span stations, turned about the hinge by the deflection
/// (trailing edge down positive) and lifted a hair off the wing skin so it shows on it.
fn control_half(s: &Surface, c: &crate::model::Control, mirror: bool, defl_deg: f64) -> Mesh {
    let semi = s.semi_span();
    let n = 40;
    let nx = 8;
    let xh = (1.0 - c.chord_frac).clamp(0.2, 0.97);
    let (sd, cd) = defl_deg.to_radians().sin_cos();
    let mut rows = Vec::new();
    for k in 0..=6 {
        let y = (c.y0 + (c.y1 - c.y0) * k as f64 / 6.0).clamp(0.0, 1.0) * semi;
        let pts = s.outline_at(y, n);
        let zu = outline_y(&pts, n, xh, true);
        let zl = outline_y(&pts, n, xh, false);
        let zh = 0.5 * (zu + zl);
        let xs: Vec<f64> = (0..=nx)
            .map(|i| xh + (1.0 - xh) * i as f64 / nx as f64)
            .collect();
        let place = |x: f64, z: f64| -> [f64; 2] {
            let (dx, dz) = (x - xh, (z - zh) * 1.06 + 0.0015 * (z - zh).signum());
            [xh + dx * cd + dz * sd, zh + dz * cd - dx * sd]
        };
        // Trailing edge over the top to the hinge, then back along the underside.
        let mut ring: Vec<[f64; 2]> = xs
            .iter()
            .rev()
            .map(|&x| place(x, outline_y(&pts, n, x, true)))
            .collect();
        ring.extend(
            xs.iter()
                .skip(1)
                .map(|&x| place(x, outline_y(&pts, n, x, false))),
        );
        rows.push(section_row(s, y, mirror, &ring));
    }
    let mut m = Mesh::quad_grid(&rows, true);
    for end in [0usize, rows.len() - 1] {
        let w = rows[0].len();
        let ring: Vec<u32> = ((end * w) as u32..((end + 1) * w) as u32).collect();
        m.cap(&ring, false);
    }
    m
}

/// The hinged control surfaces as separate parts named after their wing, for the 3D view only (the
/// exports keep the whole wing). Ailerons move in opposite senses on the two halves.
pub fn control_parts(af: &Airframe) -> Vec<Part> {
    let mut out = Vec::new();
    for s in &af.surfaces {
        for c in &s.controls {
            if c.y1 <= c.y0 || s.sections.len() < 2 {
                continue;
            }
            out.push(Part {
                name: s.name.clone(),
                kind: PartKind::Control,
                mesh: control_half(s, c, false, c.deflection_deg),
            });
            if s.symmetric {
                let d = if c.kind.antisymmetric() {
                    -c.deflection_deg
                } else {
                    c.deflection_deg
                };
                out.push(Part {
                    name: format!("{} (mirror)", s.name),
                    kind: PartKind::Control,
                    mesh: control_half(s, c, true, d),
                });
            }
        }
    }
    out
}

pub fn airframe_parts(af: &Airframe, rotors: bool, gear: bool) -> Vec<Part> {
    let mut out = Vec::new();
    for s in &af.surfaces {
        out.push(Part {
            name: s.name.clone(),
            kind: PartKind::Surface,
            mesh: surface_mesh(s, 40, 24),
        });
    }
    for b in &af.bodies {
        for (i, m) in body_mesh(b, 36).into_iter().enumerate() {
            out.push(Part {
                name: if i == 0 {
                    b.name.clone()
                } else {
                    format!("{} (mirror)", b.name)
                },
                kind: PartKind::Body,
                mesh: m,
            });
        }
    }
    if rotors {
        for r in &af.rotors {
            let blades = af
                .blades
                .as_ref()
                .filter(|_| matches!(r.kind, RotorKind::Propeller | RotorKind::Tilting));
            out.push(Part {
                name: r.name.clone(),
                kind: PartKind::Rotor,
                mesh: match blades {
                    Some(set) => propeller_mesh(r, set, 16),
                    None => rotor_mesh(r, 48),
                },
            });
            if let Some(m) = pivot_mesh(r, 16) {
                out.push(Part {
                    name: format!("Tilt pivot ({})", r.name),
                    kind: PartKind::Body,
                    mesh: m,
                });
            }
        }
    }
    if gear {
        for g in &af.gear {
            out.push(Part {
                name: g.name.clone(),
                kind: PartKind::Gear,
                mesh: tire_mesh(g.wheel, g.tire_diameter, g.tire_width * g.wheels as f64, 24),
            });
        }
    }
    out
}
