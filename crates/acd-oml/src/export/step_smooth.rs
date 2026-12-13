//! Smooth STEP export (ISO 10303-21, AP214 `automotive_design`): the OML as real B-rep solids on
//! B-spline and analytic surfaces instead of the triangle soup of [`super::step`].
//!
//! Pure Rust, no CAD kernel. What is written, per part:
//!
//! * **Lifting surfaces and propeller blades**: the airfoil sections are interpolated by clamped
//!   cubic splines (upper and lower side, leading edge to trailing edge, with a shared tangent at
//!   the leading edge so the nose is G1) and lofted between consecutive sections with a ruled
//!   (degree 1) span direction. Each span segment is two `B_SPLINE_SURFACE_WITH_KNOTS` faces
//!   (upper, lower); the root and tip are planar caps. A symmetric, uncanted surface is one solid
//!   from tip to tip; a canted (V-tail) surface is two solids because its root planes differ.
//! * **Bodies** (fuselage, nacelles, booms): each superellipse section is split in four quadrants,
//!   interpolated by a cubic spline with the exact axis tangents at the quadrant ends (G1 across
//!   quadrants), and the sections are lofted along x with a shape-preserving (monotone) cubic
//!   Hermite blend, so no section overshoots its neighbours. Four `B_SPLINE_SURFACE_WITH_KNOTS`
//!   faces run the whole length; the two ends are planar caps.
//! * **Rotor disks and tires** (when no blades are given) are analytic: `CYLINDRICAL_SURFACE`
//!   side faces (two halves, no seam edge) and `PLANE` caps with `CIRCLE` edges.
//!
//! Topology is a proper `MANIFOLD_SOLID_BREP` over a `CLOSED_SHELL` of `ADVANCED_FACE`s with
//! shared `EDGE_CURVE`s, so every edge is used by exactly two faces with opposite senses (checked
//! in the tests). Units are millimetres.
//!
//! Limits: the span direction of wings is piecewise ruled, not smoothed through the sections
//! (planforms have real kinks at section breaks). Intermediate stations are inserted where the
//! ruled blend would sag from the design surface (thickness is quadratic in span, twist is a
//! rotation) by more than about 0.2 mm, at most 8 pieces per segment. Pointed ends (nose, tail cone) are
//! closed by a 0.1 mm planar cap, as in the mesh export, rather than a degenerate edge.

use crate::airfoil;
use crate::mesh::{blade_rows, blade_to_world, section_row};
use crate::model::*;
use std::f64::consts::PI;
use std::fmt::Write;

type P = [f64; 3];
const MM: f64 = 1000.0;
/// Chordwise intervals per airfoil side.
const N_CHORD: usize = 24;
/// Sample intervals per superellipse quadrant.
const N_QUAD: usize = 8;

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: P) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: P) -> P {
    mul(a, 1.0 / norm(a).max(1e-300))
}
fn finite(a: P) -> bool {
    a.iter().all(|v| v.is_finite())
}

// ---------------------------------------------------------------------------------------------
// Splines
// ---------------------------------------------------------------------------------------------

/// Derivatives (with respect to the point index) of the C2 cubic spline through `pts` with the
/// end derivatives `m0` and `mn` prescribed (clamped spline, unit parameter spacing).
fn spline_tangents(pts: &[P], m0: P, mn: P) -> Vec<P> {
    let n = pts.len() - 1;
    let mut m = vec![[0.0; 3]; n + 1];
    m[0] = m0;
    m[n] = mn;
    if n < 2 {
        return m;
    }
    let k = n - 1;
    for c in 0..3 {
        // m[j-1] + 4 m[j] + m[j+1] = 3 (p[j+1] - p[j-1]), Thomas algorithm
        let mut cp = vec![0.0; k];
        let mut dp = vec![0.0; k];
        for i in 0..k {
            let j = i + 1;
            let mut rhs = 3.0 * (pts[j + 1][c] - pts[j - 1][c]);
            if i == 0 {
                rhs -= m0[c];
            }
            if i == k - 1 {
                rhs -= mn[c];
            }
            if i == 0 {
                cp[0] = 0.25;
                dp[0] = rhs / 4.0;
            } else {
                let den = 4.0 - cp[i - 1];
                cp[i] = 1.0 / den;
                dp[i] = (rhs - dp[i - 1]) / den;
            }
        }
        let mut x = vec![0.0; k];
        x[k - 1] = dp[k - 1];
        for i in (0..k - 1).rev() {
            x[i] = dp[i] - cp[i] * x[i + 1];
        }
        for i in 0..k {
            m[i + 1][c] = x[i];
        }
    }
    m
}

/// Shape-preserving (Fritsch-Carlson) derivatives of scalar data `v` at parameters `t`.
fn pchip(v: &[f64], t: &[f64]) -> Vec<f64> {
    let n = v.len();
    let h: Vec<f64> = (0..n - 1).map(|i| t[i + 1] - t[i]).collect();
    let d: Vec<f64> = (0..n - 1).map(|i| (v[i + 1] - v[i]) / h[i]).collect();
    if n == 2 {
        return vec![d[0], d[0]];
    }
    let mut m = vec![0.0; n];
    for i in 1..n - 1 {
        if d[i - 1] * d[i] > 0.0 {
            let w1 = 2.0 * h[i] + h[i - 1];
            let w2 = h[i] + 2.0 * h[i - 1];
            m[i] = (w1 + w2) / (w1 / d[i - 1] + w2 / d[i]);
        }
    }
    let end = |h0: f64, h1: f64, d0: f64, d1: f64| {
        let e = ((2.0 * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
        if e * d0 <= 0.0 {
            0.0
        } else if d0 * d1 <= 0.0 && e.abs() > 3.0 * d0.abs() {
            3.0 * d0
        } else {
            e
        }
    };
    m[0] = end(h[0], h[1], d[0], d[1]);
    m[n - 1] = end(h[n - 2], h[n - 3], d[n - 2], d[n - 3]);
    m
}

/// Control points of the cubic Hermite spline through `pts` (derivatives `tan` with respect to
/// the parameters `t`) as a B-spline with double interior knots (C1).
fn hermite(pts: &[P], tan: &[P], t: &[f64]) -> Vec<P> {
    let n = pts.len() - 1;
    let mut c = vec![pts[0]];
    for i in 0..n {
        let h = t[i + 1] - t[i];
        c.push(add(pts[i], mul(tan[i], h / 3.0)));
        c.push(sub(pts[i + 1], mul(tan[i + 1], h / 3.0)));
    }
    c.push(pts[n]);
    c
}

/// Knot multiplicities of a clamped cubic with double interior knots over `n + 1` distinct knots.
fn mults_c1(n_knots: usize) -> Vec<usize> {
    let mut m = vec![2; n_knots];
    m[0] = 4;
    m[n_knots - 1] = 4;
    m
}

fn index_params(n: usize) -> Vec<f64> {
    (0..=n).map(|i| i as f64).collect()
}

/// Spline through `pts` with the given end derivatives; B-spline control points.
fn interpolate(pts: &[P], m0: P, mn: P) -> Vec<P> {
    let tan = spline_tangents(pts, m0, mn);
    hermite(pts, &tan, &index_params(pts.len() - 1))
}

// ---------------------------------------------------------------------------------------------
// STEP writer
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Oe {
    id: usize,
    fwd: bool,
}

struct W {
    n: usize,
    s: String,
    parts: Vec<(String, usize)>,
}

fn esc(s: &str) -> String {
    s.replace('\'', "''").replace('\\', "\\\\")
}

fn f6(v: f64) -> String {
    let s = format!("{v:.6}");
    if s == "-0.000000" {
        "0.000000".into()
    } else {
        s
    }
}

impl W {
    fn put(&mut self, e: String) -> usize {
        self.n += 1;
        let _ = writeln!(self.s, "#{}={};", self.n, e);
        self.n
    }
    fn point(&mut self, p: P) -> usize {
        self.put(format!(
            "CARTESIAN_POINT('',({},{},{}))",
            f6(p[0]),
            f6(p[1]),
            f6(p[2])
        ))
    }
    fn dir(&mut self, d: P) -> usize {
        let d = unit(d);
        self.put(format!(
            "DIRECTION('',({:.9},{:.9},{:.9}))",
            d[0], d[1], d[2]
        ))
    }
    fn vertex(&mut self, p: P) -> usize {
        let pt = self.point(p);
        self.put(format!("VERTEX_POINT('',#{pt})"))
    }
    fn axis(&mut self, origin: P, z: P, x: P) -> usize {
        let o = self.point(origin);
        let zd = self.dir(z);
        let xd = self.dir(x);
        self.put(format!("AXIS2_PLACEMENT_3D('',#{o},#{zd},#{xd})"))
    }
    fn plane(&mut self, origin: P, normal: P, xdir: P) -> usize {
        let a = self.axis(origin, normal, xdir);
        self.put(format!("PLANE('',#{a})"))
    }
    fn line(&mut self, a: P, b: P) -> usize {
        let p = self.point(a);
        let d = self.dir(sub(b, a));
        let v = self.put(format!("VECTOR('',#{d},{})", f6(norm(sub(b, a)))));
        self.put(format!("LINE('',#{p},#{v})"))
    }
    fn bcurve(&mut self, ctrl: &[P], knots: &[f64], mults: &[usize]) -> usize {
        let ids: Vec<String> = ctrl
            .iter()
            .map(|p| format!("#{}", self.point(*p)))
            .collect();
        self.put(format!(
            "B_SPLINE_CURVE_WITH_KNOTS('',3,({}),.UNSPECIFIED.,.F.,.F.,({}),({}),.UNSPECIFIED.)",
            ids.join(","),
            join_u(mults),
            join_f(knots)
        ))
    }
    #[allow(clippy::too_many_arguments)]
    fn bsurface(
        &mut self,
        dv: usize,
        net: &[Vec<P>],
        uk: &[f64],
        um: &[usize],
        vk: &[f64],
        vm: &[usize],
    ) -> usize {
        let rows: Vec<String> = net
            .iter()
            .map(|r| {
                let ids: Vec<String> = r.iter().map(|p| format!("#{}", self.point(*p))).collect();
                format!("({})", ids.join(","))
            })
            .collect();
        self.put(format!(
            "B_SPLINE_SURFACE_WITH_KNOTS('',3,{dv},({}),.UNSPECIFIED.,.F.,.F.,.F.,({}),({}),({}),({}),.UNSPECIFIED.)",
            rows.join(","),
            join_u(um),
            join_u(vm),
            join_f(uk),
            join_f(vk)
        ))
    }
    fn edge(&mut self, v0: usize, v1: usize, geom: usize) -> usize {
        self.put(format!("EDGE_CURVE('',#{v0},#{v1},#{geom},.T.)"))
    }
    fn face(&mut self, lp: &[Oe], surf: usize, same_sense: bool) -> usize {
        let oes: Vec<String> = lp
            .iter()
            .map(|o| {
                let id = self.put(format!(
                    "ORIENTED_EDGE('',*,*,#{},{})",
                    o.id,
                    if o.fwd { ".T." } else { ".F." }
                ));
                format!("#{id}")
            })
            .collect();
        let l = self.put(format!("EDGE_LOOP('',({}))", oes.join(",")));
        let b = self.put(format!("FACE_OUTER_BOUND('',#{l},.T.)"));
        self.put(format!(
            "ADVANCED_FACE('',(#{b}),#{surf},{})",
            if same_sense { ".T." } else { ".F." }
        ))
    }
    /// Face on a surface patch with parameter edges `bottom` (v0), `right` (u1), `top` (v1) and
    /// `left` (u0), all directed along their parameter. `outward` tells whether the patch normal
    /// `Su x Sv` already points out of the solid.
    fn patch_face(&mut self, surf: usize, e: [usize; 4], outward: bool) -> usize {
        let [bottom, right, top, left] = e;
        let o = |id, fwd| Oe { id, fwd };
        if outward {
            self.face(
                &[
                    o(bottom, true),
                    o(right, true),
                    o(top, false),
                    o(left, false),
                ],
                surf,
                true,
            )
        } else {
            self.face(
                &[
                    o(left, true),
                    o(top, true),
                    o(right, false),
                    o(bottom, false),
                ],
                surf,
                false,
            )
        }
    }
    fn solid(&mut self, name: &str, faces: &[usize]) {
        let list: Vec<String> = faces.iter().map(|f| format!("#{f}")).collect();
        let shell = self.put(format!("CLOSED_SHELL('',({}))", list.join(",")));
        let brep = self.put(format!("MANIFOLD_SOLID_BREP('{}',#{shell})", esc(name)));
        self.parts.push((name.to_string(), brep));
    }
}

fn join_u(v: &[usize]) -> String {
    v.iter()
        .map(|x| x.to_string())
        .collect::<Vec<_>>()
        .join(",")
}
fn join_f(v: &[f64]) -> String {
    v.iter()
        .map(|x| format!("{x:.9}"))
        .collect::<Vec<_>>()
        .join(",")
}

// ---------------------------------------------------------------------------------------------
// Airfoil lofts (wings, fins, blades)
// ---------------------------------------------------------------------------------------------

struct Sec {
    up: Vec<P>,
    lo: Vec<P>,
    up_c: Vec<P>,
    lo_c: Vec<P>,
    le: usize,
    te: usize,
    up_e: usize,
    lo_e: usize,
}

fn fwd4(p: &[P]) -> P {
    let k = [-25.0, 48.0, -36.0, 16.0, -3.0];
    let mut s = [0.0; 3];
    for (i, w) in k.iter().enumerate() {
        s = add(s, mul(p[i], w / 12.0));
    }
    s
}
fn bwd4(p: &[P]) -> P {
    let n = p.len() - 1;
    let k = [25.0, -48.0, 36.0, -16.0, 3.0];
    let mut s = [0.0; 3];
    for (i, w) in k.iter().enumerate() {
        s = add(s, mul(p[n - i], w / 12.0));
    }
    s
}

fn newell(poly: &[P]) -> P {
    let mut n = [0.0; 3];
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        n = add(n, cross(a, b));
    }
    n
}

/// Loft solid through airfoil section rows (metres, [`airfoil::outline`] order: upper trailing
/// edge, leading edge, lower trailing edge; `2n + 1` points). Returns false if degenerate.
fn loft_airfoil(w: &mut W, name: &str, rows_m: &[Vec<P>]) -> bool {
    let mut rows: Vec<Vec<P>> = Vec::new();
    for r in rows_m {
        let r: Vec<P> = r.iter().map(|p| mul(*p, MM)).collect();
        if r.len() < 11 || r.len() & 1 == 0 || !r.iter().all(|p| finite(*p)) {
            return false;
        }
        let n = (r.len() - 1) / 2;
        if let Some(l) = rows.last() {
            if norm(sub(l[n], r[n])) < 1e-6 && norm(sub(l[0], r[0])) < 1e-6 {
                continue;
            }
        }
        rows.push(r);
    }
    if rows.len() < 2 {
        return false;
    }
    let n = (rows[0].len() - 1) / 2;
    let idx = index_params(n);
    let mults = mults_c1(n + 1);
    let mut secs: Vec<Sec> = Vec::new();
    for r in &rows {
        // leading edge to trailing edge on each side; both sides share the end points
        let up: Vec<P> = (0..=n).map(|i| r[n - i]).collect();
        let mut lo: Vec<P> = (0..=n).map(|i| r[n + i]).collect();
        lo[n] = up[n];
        // shared leading-edge tangent: the nose is G1 across upper and lower
        let tle = mul(sub(fwd4(&up), fwd4(&lo)), 0.5);
        let up_c = interpolate(&up, tle, bwd4(&up));
        let lo_c = interpolate(&lo, mul(tle, -1.0), bwd4(&lo));
        let le = w.vertex(up[0]);
        let te = w.vertex(up[n]);
        let cu = w.bcurve(&up_c, &idx, &mults);
        let up_e = w.edge(le, te, cu);
        let cl = w.bcurve(&lo_c, &idx, &mults);
        let lo_e = w.edge(le, te, cl);
        secs.push(Sec {
            up,
            lo,
            up_c,
            lo_c,
            le,
            te,
            up_e,
            lo_e,
        });
    }
    let mut faces = Vec::new();
    let vk = [0.0, 1.0];
    let vm = [2usize, 2];
    for k in 0..secs.len() - 1 {
        let (a, b) = (&secs[k], &secs[k + 1]);
        let l_le = w.line(a.up[0], b.up[0]);
        let le_e = w.edge(a.le, b.le, l_le);
        let l_te = w.line(a.up[n], b.up[n]);
        let te_e = w.edge(a.te, b.te, l_te);
        let i = n / 2;
        let mut cen = [0.0; 3];
        for q in a.up.iter().chain(&a.lo).chain(&b.up).chain(&b.lo) {
            cen = add(cen, mul(*q, 1.0 / (4 * (n + 1)) as f64));
        }
        for upper in [true, false] {
            let (pa, pb, ca, cb, e0, e1) = if upper {
                (&a.up, &b.up, &a.up_c, &b.up_c, a.up_e, b.up_e)
            } else {
                (&a.lo, &b.lo, &a.lo_c, &b.lo_c, a.lo_e, b.lo_e)
            };
            let net: Vec<Vec<P>> = ca.iter().zip(cb).map(|(p, q)| vec![*p, *q]).collect();
            let s = w.bsurface(1, &net, &idx, &mults, &vk, &vm);
            let su = sub(pa[i + 1], pa[i - 1]);
            let sv = sub(pb[i], pa[i]);
            let outward = dot(cross(su, sv), sub(pa[i], cen)) > 0.0;
            faces.push(w.patch_face(s, [e0, te_e, e1, le_e], outward));
        }
    }
    // planar end caps
    let ncap = secs.len();
    for (end, sec) in [(0usize, &secs[0]), (1, &secs[ncap - 1])] {
        let c = |s: &Sec| {
            let mut c = [0.0; 3];
            for q in s.up.iter().chain(&s.lo) {
                c = add(c, mul(*q, 1.0 / (2 * (n + 1)) as f64));
            }
            c
        };
        let span = sub(c(&secs[ncap - 1]), c(&secs[0]));
        let out_dir = if end == 0 { mul(span, -1.0) } else { span };
        let mut nrm = unit(cross(
            sub(sec.up[n], sec.up[0]),
            sub(sec.up[n / 2], sec.up[0]),
        ));
        if dot(nrm, out_dir) < 0.0 {
            nrm = mul(nrm, -1.0);
        }
        let mut poly = sec.up.clone();
        poly.extend(sec.lo.iter().rev().skip(1).take(n - 1));
        let ccw = dot(newell(&poly), nrm) > 0.0;
        let pl = w.plane(sec.up[0], nrm, sub(sec.up[n], sec.up[0]));
        let lp = if ccw {
            [
                Oe {
                    id: sec.up_e,
                    fwd: true,
                },
                Oe {
                    id: sec.lo_e,
                    fwd: false,
                },
            ]
        } else {
            [
                Oe {
                    id: sec.lo_e,
                    fwd: true,
                },
                Oe {
                    id: sec.up_e,
                    fwd: false,
                },
            ]
        };
        faces.push(w.face(&lp, pl, true));
    }
    w.solid(name, &faces);
    true
}

fn surface_rows(s: &Surface, mirror: bool, ys: &[f64]) -> Vec<Vec<P>> {
    ys.iter()
        .map(|&y| {
            let pts = airfoil::outline(
                s.interp(y, |q| q.tc),
                s.interp(y, |q| q.camber),
                s.interp(y, |q| q.camber_pos),
                N_CHORD,
            );
            section_row(s, y, mirror, &pts)
        })
        .collect()
}

fn surface_parts(w: &mut W, s: &Surface) {
    if s.sections.len() < 2 {
        return;
    }
    // Section stations. A ruled blend of two sections is linear in absolute thickness while the
    // design (and the mesh) varies t/c linearly, so thickness is quadratic in span, and a twist
    // step is a rotation: where the sag between the two would exceed about 0.2 mm, or the twist
    // step is large, the segment gets intermediate stations (at most 8 pieces).
    let mut ys: Vec<f64> = vec![s.sections[0].y];
    for w2 in s.sections.windows(2) {
        let (a, b) = (&w2[0], &w2[1]);
        let sag_mm = 0.25
            * (a.chord - b.chord).abs()
            * (0.5 * (a.tc - b.tc).abs() + (a.camber - b.camber).abs())
            * MM;
        let by_sag = (sag_mm / 0.2).sqrt().ceil() as usize;
        let by_twist = (a.twist - b.twist).abs().ceil() as usize;
        let sub = by_sag.max(by_twist).clamp(1, 8);
        for i in 1..=sub {
            ys.push(a.y + (b.y - a.y) * i as f64 / sub as f64);
        }
    }
    let right = surface_rows(s, false, &ys);
    if !s.symmetric || s.vertical {
        loft_airfoil(w, &s.name, &right);
    } else if s.cant_deg.abs() > 1e-9 {
        loft_airfoil(w, &s.name, &right);
        let left = surface_rows(s, true, &ys);
        loft_airfoil(w, &format!("{} (mirror)", s.name), &left);
    } else {
        // one solid tip to tip: mirrored sections from the tip to the root, then the right half
        let left = surface_rows(s, true, &ys);
        let rows: Vec<Vec<P>> = left
            .into_iter()
            .rev()
            .chain(right.into_iter().skip(1))
            .collect();
        loft_airfoil(w, &s.name, &rows);
    }
}

// ---------------------------------------------------------------------------------------------
// Body loft
// ---------------------------------------------------------------------------------------------

/// First quadrant of the superellipse with half sizes `a` (y) and `b` (z), from (a, 0) to
/// (0, b), `m + 1` points at equal arc length, and the quadrant arc length.
fn quadrant(a: f64, b: f64, n: f64, m: usize) -> (Vec<[f64; 2]>, f64) {
    let e = 2.0 / n.max(1.0);
    let pt = |phi: f64| {
        [
            a * phi.cos().max(0.0).powf(e),
            b * phi.sin().max(0.0).powf(e),
        ]
    };
    let nn = 800;
    let mut s = vec![0.0];
    let mut prev = pt(0.0);
    for k in 1..=nn {
        let q = pt(0.5 * PI * k as f64 / nn as f64);
        let l = ((q[0] - prev[0]).powi(2) + (q[1] - prev[1]).powi(2)).sqrt();
        s.push(s[k - 1] + l);
        prev = q;
    }
    let total = s[nn];
    let mut out = Vec::with_capacity(m + 1);
    let mut k = 0;
    for i in 0..=m {
        let target = total * i as f64 / m as f64;
        while k + 1 < nn && s[k + 1] < target {
            k += 1;
        }
        let f = ((target - s[k]) / (s[k + 1] - s[k]).max(1e-300)).clamp(0.0, 1.0);
        out.push(pt(0.5 * PI * (k as f64 + f) / nn as f64));
    }
    out[0] = [a, 0.0];
    out[m] = [0.0, b];
    (out, total)
}

fn body_solid(w: &mut W, name: &str, b: &Body, y_off: f64) -> bool {
    let mut secs: Vec<&BodySection> = Vec::new();
    for s in &b.sections {
        if let Some(l) = secs.last() {
            if (s.x - l.x).abs() * MM < 1e-6 {
                secs.pop();
            }
        }
        secs.push(s);
    }
    if secs.len() < 2 || !secs.iter().all(|s| s.x.is_finite() && s.zc.is_finite()) {
        return false;
    }
    let m = N_QUAD;
    let nk = secs.len();
    let xs: Vec<f64> = secs.iter().map(|s| s.x * MM).collect();
    // quadrant end directions in (y, z): at angles 0, 90, 180, 270 degrees
    let dirs = [[0.0, 1.0], [-1.0, 0.0], [0.0, -1.0], [1.0, 0.0]];
    // data[j][q]: m + 1 points; ctrl[j][q]: 2m + 2 control points
    let mut data: Vec<Vec<Vec<P>>> = Vec::new();
    let mut ctrl: Vec<Vec<Vec<P>>> = Vec::new();
    for (j, s) in secs.iter().enumerate() {
        let (qa, len) = quadrant(
            0.5 * s.width.max(1e-4) * MM,
            0.5 * s.height.max(1e-4) * MM,
            s.n,
            m,
        );
        let ring = |q: usize, i: usize| -> [f64; 2] {
            let (y, z) = (qa[i][0], qa[i][1]);
            let r = qa[m - i];
            match q {
                0 => [y, z],
                1 => [-r[0], r[1]],
                2 => [-y, -z],
                _ => [r[0], -r[1]],
            }
        };
        let mut dq = Vec::new();
        let mut cq = Vec::new();
        for q in 0..4 {
            let pts: Vec<P> = (0..=m)
                .map(|i| {
                    let p = ring(q, i);
                    [xs[j], y_off * MM + p[0], s.zc * MM + p[1]]
                })
                .collect();
            let sp = len / m as f64;
            let t0 = [0.0, dirs[q][0] * sp, dirs[q][1] * sp];
            let t1 = [0.0, dirs[(q + 1) % 4][0] * sp, dirs[(q + 1) % 4][1] * sp];
            cq.push(interpolate(&pts, t0, t1));
            dq.push(pts);
        }
        data.push(dq);
        ctrl.push(cq);
    }
    let nu = 2 * m + 2;
    let um = mults_c1(m + 1);
    let uk = index_params(m);
    let vm = mults_c1(nk);
    // loft each quadrant along x
    let mut nets: Vec<Vec<Vec<P>>> = Vec::new();
    for q in 0..4 {
        let mut net = Vec::with_capacity(nu);
        for i in 0..nu {
            let col: Vec<P> = (0..nk).map(|j| ctrl[j][q][i]).collect();
            let tan: Vec<P> = {
                let comp: Vec<Vec<f64>> = (0..3)
                    .map(|c| pchip(&col.iter().map(|p| p[c]).collect::<Vec<_>>(), &xs))
                    .collect();
                (0..nk)
                    .map(|j| [comp[0][j], comp[1][j], comp[2][j]])
                    .collect()
            };
            net.push(hermite(&col, &tan, &xs));
        }
        nets.push(net);
    }
    // vertices and edges
    let corner = |j: usize, q: usize| data[j][q][0];
    let vs: Vec<usize> = (0..4).map(|q| w.vertex(corner(0, q))).collect();
    let ve: Vec<usize> = (0..4).map(|q| w.vertex(corner(nk - 1, q))).collect();
    let mut ring_s = Vec::new();
    let mut ring_e = Vec::new();
    let mut long = Vec::new();
    for q in 0..4 {
        let c0: Vec<P> = ctrl[0][q].clone();
        let c1: Vec<P> = ctrl[nk - 1][q].clone();
        let g0 = w.bcurve(&c0, &uk, &um);
        ring_s.push(w.edge(vs[q], vs[(q + 1) % 4], g0));
        let g1 = w.bcurve(&c1, &uk, &um);
        ring_e.push(w.edge(ve[q], ve[(q + 1) % 4], g1));
        let lc: Vec<P> = nets[q][0].clone();
        let gl = w.bcurve(&lc, &xs, &vm);
        long.push(w.edge(vs[q], ve[q], gl));
    }
    let mut faces = Vec::new();
    let jm = (nk - 1) / 2;
    for q in 0..4 {
        let s = w.bsurface(3, &nets[q], &uk, &um, &xs, &vm);
        let i = m / 2;
        let su = sub(data[jm][q][i + 1], data[jm][q][i - 1]);
        let sv = sub(data[jm + 1][q][i], data[jm][q][i]);
        let cen = [xs[jm], y_off * MM, secs[jm].zc * MM];
        let outward = dot(cross(su, sv), sub(data[jm][q][i], cen)) > 0.0;
        faces.push(w.patch_face(
            s,
            [ring_s[q], long[(q + 1) % 4], ring_e[q], long[q]],
            outward,
        ));
    }
    // end caps: the ring runs y -> z, counter-clockwise about +x
    let c0 = [xs[0], y_off * MM, secs[0].zc * MM];
    let pl0 = w.plane(c0, [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let lp0: Vec<Oe> = (0..4)
        .rev()
        .map(|q| Oe {
            id: ring_s[q],
            fwd: false,
        })
        .collect();
    faces.push(w.face(&lp0, pl0, true));
    let c1 = [xs[nk - 1], y_off * MM, secs[nk - 1].zc * MM];
    let pl1 = w.plane(c1, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let lp1: Vec<Oe> = (0..4)
        .map(|q| Oe {
            id: ring_e[q],
            fwd: true,
        })
        .collect();
    faces.push(w.face(&lp1, pl1, true));
    w.solid(name, &faces);
    true
}

// ---------------------------------------------------------------------------------------------
// Analytic cylinders (rotor disks, tires)
// ---------------------------------------------------------------------------------------------

/// Right circular cylinder from `base` along unit `axis`: two half cylinders and two planar
/// caps, `CIRCLE` and `LINE` edges. Dimensions in millimetres.
fn cylinder(w: &mut W, name: &str, base: P, axis: P, radius: f64, height: f64) -> bool {
    if !(radius > 1e-6 && height > 1e-6 && finite(base) && finite(axis)) {
        return false;
    }
    let ax = unit(axis);
    let helper = if ax[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let e = unit(cross(helper, ax));
    let top = add(base, mul(ax, height));
    let at = |c: P, ang: f64| {
        add(
            c,
            mul(add(mul(e, ang.cos()), mul(cross(ax, e), ang.sin())), radius),
        )
    };
    let (b0, b1, t0, t1) = (
        w.vertex(at(base, 0.0)),
        w.vertex(at(base, PI)),
        w.vertex(at(top, 0.0)),
        w.vertex(at(top, PI)),
    );
    let circ_b = {
        let a = w.axis(base, ax, e);
        w.put(format!("CIRCLE('',#{a},{})", f6(radius)))
    };
    let circ_t = {
        let a = w.axis(top, ax, e);
        w.put(format!("CIRCLE('',#{a},{})", f6(radius)))
    };
    let arc_b0 = w.edge(b0, b1, circ_b);
    let arc_b1 = w.edge(b1, b0, circ_b);
    let arc_t0 = w.edge(t0, t1, circ_t);
    let arc_t1 = w.edge(t1, t0, circ_t);
    let l0g = w.line(at(base, 0.0), at(top, 0.0));
    let l0 = w.edge(b0, t0, l0g);
    let l1g = w.line(at(base, PI), at(top, PI));
    let l1 = w.edge(b1, t1, l1g);
    let cyl = {
        let a = w.axis(base, ax, e);
        w.put(format!("CYLINDRICAL_SURFACE('',#{a},{})", f6(radius)))
    };
    let o = |id, fwd| Oe { id, fwd };
    let mut faces = Vec::new();
    // u in [0, pi]: bottom arc, line at pi, top arc back, line at 0 back
    faces.push(w.face(
        &[o(arc_b0, true), o(l1, true), o(arc_t0, false), o(l0, false)],
        cyl,
        true,
    ));
    faces.push(w.face(
        &[o(arc_b1, true), o(l0, true), o(arc_t1, false), o(l1, false)],
        cyl,
        true,
    ));
    let pb = w.plane(base, mul(ax, -1.0), e);
    faces.push(w.face(&[o(arc_b1, false), o(arc_b0, false)], pb, true));
    let pt = w.plane(top, ax, e);
    faces.push(w.face(&[o(arc_t0, true), o(arc_t1, true)], pt, true));
    w.solid(name, &faces);
    true
}

// ---------------------------------------------------------------------------------------------
// File
// ---------------------------------------------------------------------------------------------

/// Smooth STEP text for the airframe: one B-rep solid per part, coordinates in millimetres.
/// `rotors` and `gear` choose whether rotor disks or blades and tires are included.
pub fn step_smooth(af: &Airframe, rotors: bool, gear: bool) -> String {
    let mut w = W {
        n: 0,
        s: String::new(),
        parts: Vec::new(),
    };
    let app = w.put("APPLICATION_CONTEXT('automotive design')".into());
    w.put(format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"
    ));
    let pctx = w.put(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let pdctx = w.put(format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
    ));
    let len = w.put("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))".into());
    let ang = w.put("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))".into());
    let sol = w.put("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())".into());
    let unc = w.put(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-03),#{len},'distance_accuracy_value','')"
    ));
    let ctx = w.put(format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{len},#{ang},#{sol}))REPRESENTATION_CONTEXT('acd-oml','3D'))"
    ));
    let axis = w.axis([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);

    for s in &af.surfaces {
        surface_parts(&mut w, s);
    }
    for b in &af.bodies {
        body_solid(&mut w, &b.name, b, b.y);
        if b.symmetric {
            body_solid(&mut w, &format!("{} (mirror)", b.name), b, -b.y);
        }
    }
    if rotors {
        for r in &af.rotors {
            let blades = af
                .blades
                .as_ref()
                .filter(|_| matches!(r.kind, RotorKind::Propeller | RotorKind::Tilting));
            match blades {
                Some(set) => {
                    let k = r.radius / set.tip_r();
                    let rows = blade_rows(set, k, N_CHORD);
                    let nb = r.blades.max(1);
                    for j in 0..nb {
                        let placed: Vec<Vec<P>> = rows
                            .iter()
                            .map(|row| row.iter().map(|p| blade_to_world(r, j, nb, *p)).collect())
                            .collect();
                        loft_airfoil(&mut w, &format!("{} blade {}", r.name, j + 1), &placed);
                    }
                }
                None => {
                    let ax = r.axis();
                    let thick = 0.01 * r.radius;
                    let base = sub(r.hub, mul(ax, 0.5 * thick));
                    cylinder(
                        &mut w,
                        &r.name,
                        mul(base, MM),
                        ax,
                        r.radius * MM,
                        thick * MM,
                    );
                }
            }
        }
    }
    if gear {
        for g in &af.gear {
            let wd = g.tire_width * g.wheels as f64;
            let base = [g.wheel[0], g.wheel[1] - 0.5 * wd, g.wheel[2]];
            cylinder(
                &mut w,
                &g.name,
                mul(base, MM),
                [0.0, 1.0, 0.0],
                0.5 * g.tire_diameter * MM,
                wd * MM,
            );
        }
    }
    let parts = std::mem::take(&mut w.parts);
    for (pi, (name, brep)) in parts.iter().enumerate() {
        let name = esc(name);
        let rep = w.put(format!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION('{name}',(#{brep},#{axis}),#{ctx})"
        ));
        let prod = w.put(format!("PRODUCT('P{pi}','{name}','',(#{pctx}))"));
        let form = w.put(format!("PRODUCT_DEFINITION_FORMATION('','',#{prod})"));
        let pd = w.put(format!("PRODUCT_DEFINITION('design','',#{form},#{pdctx})"));
        let pds = w.put(format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
        w.put(format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})"));
        w.put(format!(
            "PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{prod}))"
        ));
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('acd-oml {} smooth B-rep (B-spline and analytic surfaces), units mm'),'2;1');\nFILE_NAME('oml.step','',(''),(''),'acd-oml','acd-oml','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 3 1 1 }}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
        esc(&af.name),
        w.s
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spline_reproduces_a_circle_arc() {
        // 9 points on a quarter circle, exact end tangents: the C2 spline stays within 1e-5 R
        let n = 8;
        let pts: Vec<P> = (0..=n)
            .map(|i| {
                let a = 0.5 * PI * i as f64 / n as f64;
                [a.cos(), a.sin(), 0.0]
            })
            .collect();
        let sp = 0.5 * PI / n as f64;
        let c = interpolate(&pts, [0.0, sp, 0.0], [-sp, 0.0, 0.0]);
        assert_eq!(c.len(), 2 * n + 2);
        // evaluate each Bezier piece at its midpoint: De Casteljau on (c[2i], c[2i+1], c[2i+2], ..)
        for i in 0..n {
            let q = [
                if i == 0 { c[0] } else { pts[i] },
                c[2 * i + 1],
                c[2 * i + 2],
                if i == n - 1 { c[2 * n + 1] } else { pts[i + 1] },
            ];
            let mid = |a: P, b: P| mul(add(a, b), 0.5);
            let (a, b, d) = (mid(q[0], q[1]), mid(q[1], q[2]), mid(q[2], q[3]));
            let m = mid(mid(a, b), mid(b, d));
            assert!((norm(m) - 1.0).abs() < 1e-5, "piece {i}: r = {}", norm(m));
        }
    }

    #[test]
    fn pchip_does_not_overshoot() {
        let t = [0.0, 1.0, 2.0, 3.0, 4.0];
        let v = [0.0, 0.0, 1.0, 1.0, 1.0];
        let m = pchip(&v, &t);
        // flat on both sides of a step: zero slope at the corners, no ringing
        assert_eq!(m[1], 0.0);
        assert_eq!(m[3], 0.0);
        assert!(m.iter().all(|x| *x >= 0.0));
        let lin = pchip(&[0.0, 2.0, 4.0], &[0.0, 1.0, 2.0]);
        assert!(lin.iter().all(|x| (x - 2.0).abs() < 1e-12));
    }

    #[test]
    fn superellipse_quadrant_is_equal_arc_and_on_the_curve() {
        let (a, b, n) = (1.5, 0.5, 3.0);
        let (q, len) = quadrant(a, b, n, 8);
        assert_eq!(q.len(), 9);
        assert_eq!(q[0], [a, 0.0]);
        assert_eq!(q[8], [0.0, b]);
        for p in &q {
            let r = (p[0] / a).abs().powf(n) + (p[1] / b).abs().powf(n);
            assert!((r - 1.0).abs() < 1e-9, "{r}");
        }
        let seg: Vec<f64> = q
            .windows(2)
            .map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt())
            .collect();
        assert!(len > 1.6 && len < 2.5, "{len}");
        let (lo, hi) = seg
            .iter()
            .fold((f64::MAX, 0.0f64), |(l, h), s| (l.min(*s), h.max(*s)));
        assert!(hi / lo < 1.15, "chords {lo} {hi}");
    }

    #[test]
    fn multiplicities_match_control_points() {
        for n in 1..6 {
            let pts: Vec<P> = (0..=n).map(|i| [i as f64, (i * i) as f64, 0.0]).collect();
            let c = interpolate(&pts, [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
            assert_eq!(mults_c1(n + 1).iter().sum::<usize>(), c.len() + 4);
        }
    }
}
