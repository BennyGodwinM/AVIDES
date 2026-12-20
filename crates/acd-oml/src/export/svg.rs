//! Three-view general-arrangement drawing as SVG.
//!
//! One A3 landscape sheet (420 x 297 user units = millimetres): top, side and front views at a
//! common standard scale (1:N), an optional shaded isometric, outlines of bodies and lifting
//! surfaces, hidden landing gear (dashed), rotor disks or, when the airframe carries blade data,
//! lofted blade planforms inside a dashed swept-disc edge, with a pivot marker on tilt rotors (a tilting rotor also shows its hover
//! position as a dashed ghost), centre of gravity and neutral point marks, the wing MAC,
//! fuselage compartments in the side view, dimension lines, a model-space grid and a title block.
//!
//! The drawing uses only inline presentation attributes (no CSS, no external references), so the
//! same string renders in a browser, in the UI and in any rasterizer. [`png_ready`] returns it with
//! explicit pixel size for rasterizing to PNG.
//!
//! Axes of the model: x aft from the nose, y starboard, z up. Views: top (nose left, starboard
//! down), side (nose left), front (seen from ahead, so starboard is on the left of the sheet).

use crate::design::{Design, Stability};
use crate::mesh;
use crate::model::*;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub theme: Theme,
    /// Add a shaded isometric view when there is room for it.
    pub isometric: bool,
    pub grid: bool,
    /// Drawing title; the airframe name when `None`.
    pub title: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            theme: Theme::Light,
            isometric: true,
            grid: true,
            title: None,
        }
    }
}

struct Pal {
    paper: &'static str,
    frame: &'static str,
    line: &'static str,
    text: &'static str,
    muted: &'static str,
    grid: &'static str,
    body_fill: &'static str,
    surf_fill: &'static str,
    gear: &'static str,
    rotor: &'static str,
    cg: &'static str,
    np: &'static str,
    mac: &'static str,
    dim: &'static str,
    comp: [&'static str; 3],
    iso_body: [f64; 3],
    iso_surf: [f64; 3],
    iso_gear: [f64; 3],
}

fn pal(t: Theme) -> Pal {
    match t {
        Theme::Light => Pal {
            paper: "#ffffff",
            frame: "#1b2733",
            line: "#1b2733",
            text: "#1b2733",
            muted: "#5d6b79",
            grid: "#e3e8ee",
            body_fill: "#dfe6ee",
            surf_fill: "#bcd0e6",
            gear: "#6b5b3a",
            rotor: "#1f7a5a",
            cg: "#c0392b",
            np: "#7b3fb0",
            mac: "#d97706",
            dim: "#2c5d8f",
            comp: ["#f4d9a8", "#c9e4c5", "#cfd8f0"],
            iso_body: [0.78, 0.83, 0.89],
            iso_surf: [0.55, 0.70, 0.88],
            iso_gear: [0.35, 0.33, 0.30],
        },
        Theme::Dark => Pal {
            paper: "#0f161d",
            frame: "#9fb2c4",
            line: "#cfdbe6",
            text: "#e4ecf3",
            muted: "#8a9aa9",
            grid: "#1d2832",
            body_fill: "#26343f",
            surf_fill: "#2f4a66",
            gear: "#c9a96a",
            rotor: "#4fd1a1",
            cg: "#ff6b5b",
            np: "#c08af0",
            mac: "#fbbf24",
            dim: "#6fb1f0",
            comp: ["#5b4a2a", "#2f4f2f", "#2f3a5e"],
            iso_body: [0.35, 0.43, 0.52],
            iso_surf: [0.28, 0.45, 0.68],
            iso_gear: [0.62, 0.58, 0.50],
        },
    }
}

const SHEET_W: f64 = 420.0;
const SHEET_H: f64 = 297.0;
const FONT: &str = "Helvetica, Arial, sans-serif";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn f(v: f64) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" || s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

#[derive(Clone, Copy)]
struct St<'a> {
    fill: &'a str,
    fop: f64,
    stroke: &'a str,
    sw: f64,
    dash: &'a str,
    sop: f64,
}

impl<'a> St<'a> {
    fn line(stroke: &'a str, sw: f64) -> Self {
        St {
            fill: "none",
            fop: 1.0,
            stroke,
            sw,
            dash: "",
            sop: 1.0,
        }
    }
    fn fill(mut self, fill: &'a str, op: f64) -> Self {
        self.fill = fill;
        self.fop = op;
        self
    }
    fn dash(mut self, d: &'a str) -> Self {
        self.dash = d;
        self
    }
    fn op(mut self, o: f64) -> Self {
        self.sop = o;
        self
    }
    fn attrs(&self) -> String {
        let mut s = format!(
            "fill=\"{}\" stroke=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\"",
            self.fill,
            self.stroke,
            f(self.sw)
        );
        if self.fill != "none" && self.fop < 1.0 {
            let _ = write!(s, " fill-opacity=\"{}\"", f(self.fop));
        }
        if self.sop < 1.0 {
            let _ = write!(s, " stroke-opacity=\"{}\"", f(self.sop));
        }
        if !self.dash.is_empty() {
            let _ = write!(s, " stroke-dasharray=\"{}\"", self.dash);
        }
        s
    }
}

struct Svg {
    out: String,
}

type P2 = (f64, f64);

impl Svg {
    fn poly(&mut self, pts: &[P2], st: St, close: bool) {
        if pts.len() < 2 {
            return;
        }
        let mut d = String::new();
        for (i, p) in pts.iter().enumerate() {
            let _ = write!(d, "{}{} {}", if i == 0 { "M" } else { "L" }, f(p.0), f(p.1));
        }
        if close {
            d.push('Z');
        }
        let _ = writeln!(self.out, "<path d=\"{}\" {}/>", d, st.attrs());
    }
    fn line(&mut self, a: P2, b: P2, st: St) {
        self.poly(&[a, b], st, false);
    }
    fn circle(&mut self, c: P2, r: f64, st: St) {
        let _ = writeln!(
            self.out,
            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" {}/>",
            f(c.0),
            f(c.1),
            f(r),
            st.attrs()
        );
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, st: St) {
        let _ = writeln!(
            self.out,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" {}/>",
            f(x),
            f(y),
            f(w),
            f(h),
            st.attrs()
        );
    }
    fn text(&mut self, p: P2, s: &str, size: f64, anchor: &str, fill: &str, bold: bool, rot: f64) {
        let tr = if rot != 0.0 {
            format!(" transform=\"rotate({} {} {})\"", f(rot), f(p.0), f(p.1))
        } else {
            String::new()
        };
        let _ = writeln!(
            self.out,
            "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\" text-anchor=\"{}\" fill=\"{}\"{}{}>{}</text>",
            f(p.0),
            f(p.1),
            FONT,
            f(size),
            anchor,
            fill,
            if bold { " font-weight=\"bold\"" } else { "" },
            tr,
            esc(s)
        );
    }
}

/// One orthographic view: a frame on the sheet and the map from model space to the sheet.
struct View {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    hs: f64,
    vs: f64,
    hc: f64,
    vc: f64,
    s: f64,
    hsel: fn(V3) -> f64,
    vsel: fn(V3) -> f64,
}

impl View {
    fn at(&self, h: f64, v: f64) -> P2 {
        (
            self.x + self.w / 2.0 + self.hs * (h - self.hc) * self.s,
            self.y + self.h / 2.0 + self.vs * (v - self.vc) * self.s,
        )
    }
    fn p(&self, q: V3) -> P2 {
        self.at((self.hsel)(q), (self.vsel)(q))
    }
    fn pts(&self, v: &[V3]) -> Vec<P2> {
        v.iter().map(|q| self.p(*q)).collect()
    }
}

fn hx(p: V3) -> f64 {
    p[0]
}
fn hy(p: V3) -> f64 {
    p[1]
}
fn vy(p: V3) -> f64 {
    p[1]
}
fn vz(p: V3) -> f64 {
    p[2]
}

// ---------------------------------------------------------------- geometry

fn rot_x(p: V3, deg: f64) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
}

/// Point of a surface at section `sec`, chord fraction `frac` (0 = leading edge), on the mirrored
/// half or not. Follows the construction in `mesh::half_surface` (planform, no twist).
fn surf_pt(s: &Surface, sec: &Section, frac: f64, mirror: bool) -> V3 {
    let lx = sec.x_le + frac * sec.chord;
    let q: V3 = if s.vertical {
        [lx, 0.0, sec.y]
    } else {
        let yy = if mirror { -sec.y } else { sec.y };
        if s.cant_deg.abs() > 1e-9 {
            rot_x([lx, yy, 0.0], if mirror { -s.cant_deg } else { s.cant_deg })
        } else {
            [lx, yy, sec.z]
        }
    };
    let q = if s.yaw_deg != 0.0 {
        let (sn, cs) = s.yaw_deg.to_radians().sin_cos();
        [q[0] * cs - q[1] * sn, q[0] * sn + q[1] * cs, q[2]]
    } else {
        q
    };
    [
        q[0] + s.root_le[0],
        q[1] + s.root_le[1],
        q[2] + s.root_le[2],
    ]
}

fn halves(s: &Surface) -> Vec<bool> {
    if s.symmetric && !s.vertical {
        vec![false, true]
    } else {
        vec![false]
    }
}

/// Planform outline of each half: leading edge root to tip, trailing edge tip to root.
fn planform(s: &Surface, mirror: bool) -> Vec<V3> {
    let mut v: Vec<V3> = s
        .sections
        .iter()
        .map(|c| surf_pt(s, c, 0.0, mirror))
        .collect();
    v.extend(s.sections.iter().rev().map(|c| surf_pt(s, c, 1.0, mirror)));
    v
}

fn superellipse(w: f64, h: f64, n: f64, k: usize) -> Vec<(f64, f64)> {
    let e = 2.0 / n.max(1.0);
    (0..k)
        .map(|j| {
            let th = 2.0 * std::f64::consts::PI * j as f64 / k as f64;
            let (s, c) = th.sin_cos();
            (
                0.5 * w * c.signum() * c.abs().powf(e),
                0.5 * h * s.signum() * s.abs().powf(e),
            )
        })
        .collect()
}

fn body_offsets(b: &Body) -> Vec<f64> {
    if b.symmetric && b.y.abs() > 1e-9 {
        vec![b.y, -b.y]
    } else {
        vec![b.y]
    }
}

fn rotor_disk(r: &Rotor, n: usize) -> Vec<V3> {
    let ax = r.axis();
    let u = [0.0, 1.0, 0.0];
    let v = [-ax[2], 0.0, ax[0]];
    (0..n)
        .map(|j| {
            let th = 2.0 * std::f64::consts::PI * j as f64 / n as f64;
            let (s, c) = th.sin_cos();
            [
                r.hub[0] + r.radius * (c * u[0] + s * v[0]),
                r.hub[1] + r.radius * (c * u[1] + s * v[1]),
                r.hub[2] + r.radius * (c * u[2] + s * v[2]),
            ]
        })
        .collect()
}

/// Planform outline of blade `j` of rotor `r`, empty when the airframe has no blade data.
fn blade_planform(af: &Airframe, r: &Rotor, j: u32) -> Vec<V3> {
    af.blades
        .as_ref()
        .map(|set| crate::blades::planform(r, set, j))
        .unwrap_or_default()
}

fn hover_ghost(r: &Rotor) -> Option<Rotor> {
    if r.tilt_deg.abs() < 0.5 {
        return None;
    }
    let mut g = r.clone();
    g.tilt_deg = 0.0;
    let (a, b) = (g.axis(), r.axis());
    if (a[0] - b[0]).abs() + (a[2] - b[2]).abs() < 1e-3 {
        None
    } else {
        Some(g)
    }
}

fn gear_positions(g: &GearLeg) -> Vec<(V3, V3)> {
    let mut v = vec![(g.attach, g.wheel)];
    if g.symmetric && g.wheel[1].abs() > 1e-9 {
        v.push((
            [g.attach[0], -g.attach[1], g.attach[2]],
            [g.wheel[0], -g.wheel[1], g.wheel[2]],
        ));
    }
    v
}

#[derive(Clone, Copy)]
struct BBox {
    x0: f64,
    x1: f64,
    y: f64,
    z0: f64,
    z1: f64,
}

fn bbox(af: &Airframe) -> BBox {
    let mut b = BBox {
        x0: f64::MAX,
        x1: f64::MIN,
        y: 0.0,
        z0: f64::MAX,
        z1: f64::MIN,
    };
    let add = |p: V3, b: &mut BBox| {
        b.x0 = b.x0.min(p[0]);
        b.x1 = b.x1.max(p[0]);
        b.y = b.y.max(p[1].abs());
        b.z0 = b.z0.min(p[2]);
        b.z1 = b.z1.max(p[2]);
    };
    for body in &af.bodies {
        for s in &body.sections {
            for off in body_offsets(body) {
                add([s.x, off + s.width / 2.0, s.zc + s.height / 2.0], &mut b);
                add([s.x, off - s.width / 2.0, s.zc - s.height / 2.0], &mut b);
            }
        }
    }
    for s in &af.surfaces {
        for m in halves(s) {
            for p in planform(s, m) {
                add(p, &mut b);
            }
        }
    }
    for r in &af.rotors {
        for p in rotor_disk(r, 24) {
            add(p, &mut b);
        }
        if let Some(g) = hover_ghost(r) {
            for p in rotor_disk(&g, 24) {
                add(p, &mut b);
            }
        }
    }
    for g in &af.gear {
        for (_, w) in gear_positions(g) {
            add(
                [
                    w[0] - g.tire_diameter / 2.0,
                    w[1] + g.tire_width * g.wheels as f64 / 2.0,
                    w[2] - g.tire_diameter / 2.0,
                ],
                &mut b,
            );
            add(
                [
                    w[0] + g.tire_diameter / 2.0,
                    w[1],
                    w[2] + g.tire_diameter / 2.0,
                ],
                &mut b,
            );
        }
    }
    if b.x0 > b.x1 {
        b = BBox {
            x0: 0.0,
            x1: 1.0,
            y: 0.5,
            z0: -0.25,
            z1: 0.25,
        };
    }
    b
}

fn nice_step(s: f64, min_mm: f64) -> f64 {
    for st in [
        0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0,
    ] {
        if st * s >= min_mm {
            return st;
        }
    }
    1000.0
}

// ---------------------------------------------------------------- drawing

struct Ctx<'a> {
    af: &'a Airframe,
    st: Option<&'a Stability>,
    pal: Pal,
    scale: f64,
}

const SCALES: [f64; 17] = [
    10.0, 20.0, 25.0, 40.0, 50.0, 75.0, 100.0, 150.0, 200.0, 250.0, 300.0, 400.0, 500.0, 750.0,
    1000.0, 1500.0, 2000.0,
];
const PAD: f64 = 14.0;
const LEFT: (f64, f64) = (15.0, 250.0);
const RIGHT: (f64, f64) = (270.0, 135.0);
const TOP_Y: f64 = 15.0;
const BOTTOM_Y: f64 = 247.0;

fn pick_scale(bb: BBox, iso: bool) -> f64 {
    let (l, span, h) = (bb.x1 - bb.x0, 2.0 * bb.y, bb.z1 - bb.z0);
    let avail_h = BOTTOM_Y - TOP_Y - 4.0;
    for n in SCALES {
        let s = 1000.0 / n;
        let fits = l * s + 2.0 * PAD <= LEFT.1
            && span * s + h * s + 4.0 * PAD <= avail_h
            && span * s + 2.0 * PAD <= RIGHT.1
            && (!iso || h * s + 2.0 * PAD + 4.0 <= avail_h);
        if fits {
            return s;
        }
    }
    1000.0 / SCALES[SCALES.len() - 1]
}

fn make_view(
    x: f64,
    y: f64,
    h_range: (f64, f64),
    v_range: (f64, f64),
    s: f64,
    hs: f64,
    vs: f64,
    hsel: fn(V3) -> f64,
    vsel: fn(V3) -> f64,
) -> View {
    View {
        x,
        y,
        w: (h_range.1 - h_range.0) * s + 2.0 * PAD,
        h: (v_range.1 - v_range.0) * s + 2.0 * PAD,
        hs,
        vs,
        hc: 0.5 * (h_range.0 + h_range.1),
        vc: 0.5 * (v_range.0 + v_range.1),
        s,
        hsel,
        vsel,
    }
}

fn frame(sv: &mut Svg, c: &Ctx, v: &View, title: &str, grid: bool) {
    let p = &c.pal;
    if grid {
        let step = nice_step(c.scale, 12.0);
        let (h0, h1) = (
            v.hc - (v.w / 2.0) / v.s * 1.0,
            v.hc + (v.w / 2.0) / v.s * 1.0,
        );
        let (v0, v1) = (
            v.vc - (v.h / 2.0) / v.s * 1.0,
            v.vc + (v.h / 2.0) / v.s * 1.0,
        );
        let mut a = (h0 / step).ceil() * step;
        while a <= h1 {
            let (p0, p1) = (v.at(a, v0), v.at(a, v1));
            let major = (a / step).round() as i64 % 5 == 0;
            sv.line(p0, p1, St::line(p.grid, if major { 0.18 } else { 0.1 }));
            if major {
                sv.text(
                    (p0.0, v.y + v.h - 1.2),
                    &fmt_axis(a),
                    1.8,
                    "middle",
                    p.muted,
                    false,
                    0.0,
                );
            }
            a += step;
        }
        let mut b = (v0 / step).ceil() * step;
        while b <= v1 {
            let (p0, p1) = (v.at(h0, b), v.at(h1, b));
            let major = (b / step).round() as i64 % 5 == 0;
            sv.line(p0, p1, St::line(p.grid, if major { 0.18 } else { 0.1 }));
            if major {
                sv.text(
                    (v.x + 1.2, p0.1 + 0.6),
                    &fmt_axis(b),
                    1.8,
                    "start",
                    p.muted,
                    false,
                    0.0,
                );
            }
            b += step;
        }
    }
    sv.rect(v.x, v.y, v.w, v.h, St::line(p.muted, 0.2));
    sv.text(
        (v.x + 2.0, v.y + 4.5),
        title,
        3.0,
        "start",
        p.text,
        true,
        0.0,
    );
}

fn fmt_axis(a: f64) -> String {
    if (a - a.round()).abs() < 1e-6 {
        format!("{}", a.round() as i64)
    } else {
        format!("{:.1}", a)
    }
}

fn arrow_head(sv: &mut Svg, tip: P2, dir: P2, st: St) {
    // dir: unit vector pointing toward the tip.
    let (l, w) = (2.2, 0.7);
    let n = (-dir.1, dir.0);
    let b = (tip.0 - dir.0 * l, tip.1 - dir.1 * l);
    sv.poly(
        &[
            tip,
            (b.0 + n.0 * w, b.1 + n.1 * w),
            (b.0 - n.0 * w, b.1 - n.1 * w),
        ],
        st.fill(st.stroke, 1.0),
        true,
    );
}

/// Horizontal dimension between sheet x `a` and `b` along line `y`, with extension lines from `ya`, `yb`.
fn dim_h(sv: &mut Svg, c: &Ctx, a: f64, b: f64, y: f64, ya: f64, yb: f64, label: &str) {
    let st = St::line(c.pal.dim, 0.25);
    let sgn = if y >= ya { 1.0 } else { -1.0 };
    sv.line((a, ya + sgn * 1.0), (a, y + sgn * 1.5), st);
    sv.line((b, yb + sgn * 1.0), (b, y + sgn * 1.5), st);
    sv.line((a, y), (b, y), st);
    arrow_head(sv, (a, y), (-1.0, 0.0), st);
    arrow_head(sv, (b, y), (1.0, 0.0), st);
    sv.text(
        ((a + b) / 2.0, y - 1.0),
        label,
        2.6,
        "middle",
        c.pal.dim,
        false,
        0.0,
    );
}

fn dim_v(sv: &mut Svg, c: &Ctx, a: f64, b: f64, x: f64, xa: f64, xb: f64, label: &str) {
    let st = St::line(c.pal.dim, 0.25);
    let sgn = if x >= xa { 1.0 } else { -1.0 };
    sv.line((xa + sgn * 1.0, a), (x + sgn * 1.5, a), st);
    sv.line((xb + sgn * 1.0, b), (x + sgn * 1.5, b), st);
    sv.line((x, a), (x, b), st);
    arrow_head(sv, (x, a), (0.0, if a < b { -1.0 } else { 1.0 }), st);
    arrow_head(sv, (x, b), (0.0, if a < b { 1.0 } else { -1.0 }), st);
    sv.text(
        (x - 1.0, (a + b) / 2.0),
        label,
        2.6,
        "middle",
        c.pal.dim,
        false,
        -90.0,
    );
}

fn cg_mark(sv: &mut Svg, p: P2, col: &str, bg: &str) {
    let r = 2.6;
    sv.circle(p, r, St::line(col, 0.4).fill(bg, 1.0));
    // Quartered disk: two opposite quadrants filled.
    let q = |a0: f64| {
        let n = 10;
        let mut v = vec![p];
        for i in 0..=n {
            let a = a0 + std::f64::consts::FRAC_PI_2 * i as f64 / n as f64;
            v.push((p.0 + r * a.cos(), p.1 + r * a.sin()));
        }
        v
    };
    sv.poly(&q(0.0), St::line(col, 0.0).fill(col, 1.0), true);
    sv.poly(
        &q(std::f64::consts::PI),
        St::line(col, 0.0).fill(col, 1.0),
        true,
    );
    sv.line(
        (p.0 - r * 1.6, p.1),
        (p.0 + r * 1.6, p.1),
        St::line(col, 0.3),
    );
    sv.line(
        (p.0, p.1 - r * 1.6),
        (p.0, p.1 + r * 1.6),
        St::line(col, 0.3),
    );
}

fn np_mark(sv: &mut Svg, p: P2, col: &str, bg: &str) {
    let r = 2.4;
    sv.poly(
        &[
            (p.0, p.1 - r),
            (p.0 + r, p.1),
            (p.0, p.1 + r),
            (p.0 - r, p.1),
        ],
        St::line(col, 0.45).fill(bg, 1.0),
        true,
    );
    sv.line(
        (p.0 - r * 1.5, p.1),
        (p.0 + r * 1.5, p.1),
        St::line(col, 0.3),
    );
    sv.line(
        (p.0, p.1 - r * 1.5),
        (p.0, p.1 + r * 1.5),
        St::line(col, 0.3),
    );
}

fn clip_id(i: usize) -> String {
    format!("oml-clip-{i}")
}

fn draw_bodies(sv: &mut Svg, c: &Ctx, v: &View, mode: u8) {
    let p = &c.pal;
    let st = St::line(p.line, 0.35).fill(p.body_fill, 0.9);
    for b in &c.af.bodies {
        if b.sections.is_empty() {
            continue;
        }
        for off in body_offsets(b) {
            match mode {
                0 => {
                    let mut pts: Vec<V3> = b
                        .sections
                        .iter()
                        .map(|s| [s.x, off + s.width / 2.0, 0.0])
                        .collect();
                    pts.extend(
                        b.sections
                            .iter()
                            .rev()
                            .map(|s| [s.x, off - s.width / 2.0, 0.0]),
                    );
                    sv.poly(&v.pts(&pts), st, true);
                }
                1 => {
                    let mut pts: Vec<V3> = b
                        .sections
                        .iter()
                        .map(|s| [s.x, 0.0, s.zc + s.height / 2.0])
                        .collect();
                    pts.extend(
                        b.sections
                            .iter()
                            .rev()
                            .map(|s| [s.x, 0.0, s.zc - s.height / 2.0]),
                    );
                    sv.poly(&v.pts(&pts), st, true);
                }
                _ => {
                    let big = b
                        .sections
                        .iter()
                        .max_by(|a, d| (a.width * a.height).total_cmp(&(d.width * d.height)))
                        .unwrap();
                    for s in &b.sections {
                        if s.width < 1e-3 || std::ptr::eq(s, big) {
                            continue;
                        }
                        let ring: Vec<V3> = superellipse(s.width, s.height, s.n, 40)
                            .into_iter()
                            .map(|(y, z)| [0.0, off + y, s.zc + z])
                            .collect();
                        sv.poly(&v.pts(&ring), St::line(p.line, 0.12).op(0.5), true);
                    }
                    let ring: Vec<V3> = superellipse(big.width, big.height, big.n, 60)
                        .into_iter()
                        .map(|(y, z)| [0.0, off + y, big.zc + z])
                        .collect();
                    sv.poly(&v.pts(&ring), st, true);
                }
            }
        }
    }
}

fn draw_surfaces(sv: &mut Svg, c: &Ctx, v: &View, mode: u8) {
    let p = &c.pal;
    let st = St::line(p.line, 0.35).fill(p.surf_fill, 0.7);
    for s in &c.af.surfaces {
        if s.sections.len() < 2 {
            continue;
        }
        for m in halves(s) {
            let poly = planform(s, m);
            sv.poly(&v.pts(&poly), st, true);
            // Interior section chords.
            let n = s.sections.len();
            for sec in s.sections.iter().take(n - 1).skip(1) {
                let (a, b) = (surf_pt(s, sec, 0.0, m), surf_pt(s, sec, 1.0, m));
                sv.line(v.p(a), v.p(b), St::line(p.line, 0.12).op(0.6));
            }
        }
        // Root airfoil thickness in the side view of a horizontal surface.
        if mode == 1 && !s.vertical {
            let sec = &s.sections[0];
            let pts: Vec<V3> = s
                .outline_at(sec.y, 24)
                .into_iter()
                .map(|q| {
                    [
                        s.root_le[0] + sec.x_le + q[0] * sec.chord,
                        0.0,
                        s.root_le[2] + sec.z + q[1] * sec.chord,
                    ]
                })
                .collect();
            sv.poly(
                &v.pts(&pts),
                St::line(p.line, 0.3).fill(p.surf_fill, 0.9),
                true,
            );
        }
    }
}

fn draw_gear(sv: &mut Svg, c: &Ctx, v: &View, mode: u8) {
    let col = c.pal.gear;
    let st = St::line(col, 0.3).dash("1.2 0.8");
    for g in &c.af.gear {
        let tw = g.tire_width * g.wheels as f64;
        let r = g.tire_diameter / 2.0;
        for (a, w) in gear_positions(g) {
            sv.line(v.p(a), v.p(w), St::line(col, 0.4).dash("1.2 0.8"));
            match mode {
                0 => {
                    let q = [
                        [w[0] - r, w[1] - tw / 2.0, 0.0],
                        [w[0] + r, w[1] - tw / 2.0, 0.0],
                        [w[0] + r, w[1] + tw / 2.0, 0.0],
                        [w[0] - r, w[1] + tw / 2.0, 0.0],
                    ];
                    sv.poly(&v.pts(&q), st, true);
                }
                1 => {
                    let ring: Vec<V3> = (0..32)
                        .map(|j| {
                            let th = 2.0 * std::f64::consts::PI * j as f64 / 32.0;
                            [w[0] + r * th.cos(), 0.0, w[2] + r * th.sin()]
                        })
                        .collect();
                    sv.poly(&v.pts(&ring), st, true);
                }
                _ => {
                    let q = [
                        [0.0, w[1] - tw / 2.0, w[2] - r],
                        [0.0, w[1] + tw / 2.0, w[2] - r],
                        [0.0, w[1] + tw / 2.0, w[2] + r],
                        [0.0, w[1] - tw / 2.0, w[2] + r],
                    ];
                    sv.poly(&v.pts(&q), st, true);
                }
            }
        }
    }
}

fn draw_rotors(sv: &mut Svg, c: &Ctx, v: &View) {
    let col = c.pal.rotor;
    for r in &c.af.rotors {
        if let Some(g) = hover_ghost(r) {
            sv.poly(
                &v.pts(&rotor_disk(&g, 48)),
                St::line(col, 0.3).dash("1.4 1.0").fill(col, 0.06),
                true,
            );
            let (a, b) = (v.p(r.hub), v.p(g.hub));
            sv.line(a, b, St::line(col, 0.2));
        }
        if r.stowed_in_cruise {
            // Cruise state: the blades are stopped along the flow; the hover disc is the dashed ghost.
            let ghost = rotor_disk(r, 48);
            sv.poly(
                &v.pts(&ghost),
                St::line(col, 0.3).dash("1.4 1.0").fill(col, 0.06),
                true,
            );
            sv.poly(
                &v.pts(&crate::rotors::stowed_bar(r)),
                St::line(col, 0.25).fill(col, 0.55),
                true,
            );
        } else if c.af.blades.is_some() && is_bladed(r) {
            // Swept disc edge, then the blades at the current azimuth.
            sv.poly(
                &v.pts(&rotor_disk(r, 48)),
                St::line(col, 0.25).dash("1.4 1.0"),
                true,
            );
            for j in 0..r.blades.max(1) {
                sv.poly(
                    &v.pts(&blade_planform(c.af, r, j)),
                    St::line(col, 0.25).fill(col, 0.55),
                    true,
                );
            }
        } else {
            sv.poly(
                &v.pts(&rotor_disk(r, 48)),
                St::line(col, 0.35).fill(col, 0.18),
                true,
            );
        }
        let h = v.p(r.hub);
        sv.circle(h, 0.5, St::line(col, 0.2).fill(col, 1.0));
        if let Some(pv) = r.pivot {
            pivot_marker(sv, v.p(pv), col);
        }
    }
}

/// Propeller and tilting rotors are the ones drawn with blades.
fn is_bladed(r: &Rotor) -> bool {
    matches!(r.kind, RotorKind::Propeller | RotorKind::Tilting)
}

/// Small circle with a cross: tilt pivot of a tilting rotor.
fn pivot_marker(sv: &mut Svg, p: P2, col: &str) {
    sv.circle(p, 1.1, St::line(col, 0.3));
    sv.line((p.0 - 1.8, p.1), (p.0 + 1.8, p.1), St::line(col, 0.3));
    sv.line((p.0, p.1 - 1.8), (p.0, p.1 + 1.8), St::line(col, 0.3));
}

fn wing(af: &Airframe) -> Option<&Surface> {
    af.surface(SurfaceRole::Wing)
        .or_else(|| af.surfaces.first())
}

fn draw_marks(sv: &mut Svg, c: &Ctx, v: &View, mode: u8) {
    let cg = c.af.cg();
    let bg = c.pal.paper;
    let proj = |p: V3| match mode {
        0 => [p[0], p[1], 0.0],
        1 => [p[0], 0.0, p[2]],
        _ => [0.0, p[1], p[2]],
    };
    if let Some(st) = c.st {
        if mode != 2 {
            // Neutral point on the centreline at CG height.
            let np = v.p(proj([st.x_np, 0.0, cg[2]]));
            np_mark(sv, np, c.pal.np, bg);
            sv.text(
                (np.0 + 3.2, np.1 + 5.5),
                "NP",
                2.4,
                "start",
                c.pal.np,
                true,
                0.0,
            );
        }
    }
    let m = v.p(proj(cg));
    cg_mark(sv, m, c.pal.cg, bg);
    sv.text(
        (m.0 + 3.4, m.1 - 3.0),
        "CG",
        2.4,
        "start",
        c.pal.cg,
        true,
        0.0,
    );
}

fn draw_mac(sv: &mut Svg, c: &Ctx, v: &View) {
    let Some(w) = wing(c.af) else { return };
    if w.vertical || w.sections.len() < 2 {
        return;
    }
    let (mac, ym, xle) = w.mac();
    let x0 = w.root_le[0] + xle;
    let y = w.root_le[1] + ym;
    let (a, b) = (v.p([x0, y, 0.0]), v.p([x0 + mac, y, 0.0]));
    let st = St::line(c.pal.mac, 0.8);
    sv.line(a, b, st);
    sv.line((a.0, a.1 - 1.2), (a.0, a.1 + 1.2), St::line(c.pal.mac, 0.4));
    sv.line((b.0, b.1 - 1.2), (b.0, b.1 + 1.2), St::line(c.pal.mac, 0.4));
    sv.text(
        ((a.0 + b.0) / 2.0, a.1 + 4.2),
        &format!("MAC {:.2} m", mac),
        2.2,
        "middle",
        c.pal.mac,
        true,
        0.0,
    );
}

fn draw_compartments(sv: &mut Svg, c: &Ctx, v: &View) {
    let Some(fus) = c.af.fuselage() else { return };
    if c.af.compartments.is_empty() || fus.sections.is_empty() {
        return;
    }
    // Clip to the fuselage side silhouette.
    let mut pts: Vec<V3> = fus
        .sections
        .iter()
        .map(|s| [s.x, 0.0, s.zc + s.height / 2.0])
        .collect();
    pts.extend(
        fus.sections
            .iter()
            .rev()
            .map(|s| [s.x, 0.0, s.zc - s.height / 2.0]),
    );
    let mut d = String::new();
    for (i, q) in v.pts(&pts).iter().enumerate() {
        let _ = write!(d, "{}{} {}", if i == 0 { "M" } else { "L" }, f(q.0), f(q.1));
    }
    d.push('Z');
    let id = clip_id(0);
    let _ = writeln!(
        sv.out,
        "<clipPath id=\"{}\"><path d=\"{}\"/></clipPath><g clip-path=\"url(#{})\">",
        id, d, id
    );
    let (zlo, zhi) = (
        fus.sections
            .iter()
            .map(|s| s.zc - s.height / 2.0)
            .fold(f64::MAX, f64::min),
        fus.sections
            .iter()
            .map(|s| s.zc + s.height / 2.0)
            .fold(f64::MIN, f64::max),
    );
    for (i, k) in c.af.compartments.iter().enumerate() {
        let (a, b) = (v.at(k.x0, zhi), v.at(k.x1, zlo));
        sv.rect(
            a.0.min(b.0),
            a.1.min(b.1),
            (b.0 - a.0).abs(),
            (b.1 - a.1).abs(),
            St::line(c.pal.line, 0.15)
                .fill(c.pal.comp[i % 3], 0.75)
                .op(0.6),
        );
    }
    sv.out.push_str("</g>\n");
    for (i, k) in c.af.compartments.iter().enumerate() {
        let xm = 0.5 * (k.x0 + k.x1);
        let zc = fus.at(xm).zc;
        let q = v.at(xm, zc);
        let wmm = (k.x1 - k.x0) * v.s;
        let est = k.name.chars().count() as f64 * 1.3;
        let _ = i;
        if wmm >= est + 1.0 {
            sv.text(
                (q.0, q.1 + 0.8),
                &k.name,
                2.0,
                "middle",
                c.pal.text,
                false,
                0.0,
            );
        } else if wmm >= 2.2 {
            sv.text(
                (q.0 + 0.7, q.1),
                &k.name,
                2.0,
                "middle",
                c.pal.text,
                false,
                -90.0,
            );
        }
    }
}

fn draw_cg_range(sv: &mut Svg, c: &Ctx, v: &View, bb: BBox) {
    let Some(st) = c.st else { return };
    if !(st.x_cg_aft > st.x_cg_fwd) {
        return;
    }
    let y = v.at(0.0, bb.z0).1 + 7.5;
    let (a, b) = (v.at(st.x_cg_fwd, 0.0).0, v.at(st.x_cg_aft, 0.0).0);
    sv.line((a, y), (b, y), St::line(c.pal.cg, 1.0));
    sv.line((a, y - 1.0), (a, y + 1.0), St::line(c.pal.cg, 0.4));
    sv.line((b, y - 1.0), (b, y + 1.0), St::line(c.pal.cg, 0.4));
    sv.text(
        ((a + b) / 2.0, y + 3.2),
        "CG range",
        2.0,
        "middle",
        c.pal.cg,
        false,
        0.0,
    );
}

// ---------------------------------------------------------------- isometric

fn iso(p: V3) -> P2 {
    let k = std::f64::consts::FRAC_1_SQRT_2;
    let (s30, c30) = (0.5, 0.866_025_403_784_438_6);
    ((p[0] - p[1]) * k, -(p[2] * c30 + (p[0] + p[1]) * k * s30))
}

fn iso_depth(p: V3) -> f64 {
    let k = std::f64::consts::FRAC_1_SQRT_2;
    (p[0] + p[1]) * k * 0.866_025_403_784_438_6 - p[2] * 0.5
}

fn shade(base: [f64; 3], i: f64) -> String {
    let c = |v: f64| ((v * i).clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", c(base[0]), c(base[1]), c(base[2]))
}

fn draw_iso(sv: &mut Svg, c: &Ctx, x: f64, y: f64, w: f64, h: f64) {
    struct Tri {
        d: f64,
        p: [V3; 3],
        col: [f64; 3],
    }
    let mut tris: Vec<Tri> = Vec::new();
    let mut push = |m: &mesh::Mesh, col: [f64; 3]| {
        for t in &m.t {
            tris.push(Tri {
                d: 0.0,
                p: [m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]],
                col,
            });
        }
    };
    for s in &c.af.surfaces {
        push(&mesh::surface_mesh(s, 8, 6), c.pal.iso_surf);
    }
    for b in &c.af.bodies {
        for m in mesh::body_mesh(b, 20) {
            push(&m, c.pal.iso_body);
        }
    }
    for g in &c.af.gear {
        for (_, wpos) in gear_positions(g) {
            push(
                &mesh::tire_mesh(wpos, g.tire_diameter, g.tire_width * g.wheels as f64, 14),
                c.pal.iso_gear,
            );
        }
    }
    for t in tris.iter_mut() {
        t.d = (iso_depth(t.p[0]) + iso_depth(t.p[1]) + iso_depth(t.p[2])) / 3.0;
    }
    tris.sort_by(|a, b| b.d.total_cmp(&a.d));
    // Fit.
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    let mut grow = |q: P2| {
        lo = (lo.0.min(q.0), lo.1.min(q.1));
        hi = (hi.0.max(q.0), hi.1.max(q.1));
    };
    for t in &tris {
        for p in &t.p {
            grow(iso(*p));
        }
    }
    for r in &c.af.rotors {
        for p in rotor_disk(r, 16) {
            grow(iso(p));
        }
    }
    if lo.0 > hi.0 {
        return;
    }
    let s = ((w - 2.0 * 6.0) / (hi.0 - lo.0)).min((h - 2.0 * 8.0) / (hi.1 - lo.1));
    let (cx, cy) = (0.5 * (lo.0 + hi.0), 0.5 * (lo.1 + hi.1));
    let m = |p: V3| -> P2 {
        let q = iso(p);
        (
            x + w / 2.0 + (q.0 - cx) * s,
            y + h / 2.0 + 1.5 + (q.1 - cy) * s,
        )
    };
    let light = {
        let l: V3 = [-0.4, -0.5, 0.8];
        let n = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
        [l[0] / n, l[1] / n, l[2] / n]
    };
    for t in &tris {
        let (a, b, d) = (t.p[0], t.p[1], t.p[2]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-300);
        let dot = ((n[0] * light[0] + n[1] * light[1] + n[2] * light[2]) / nl).abs();
        let col = shade(t.col, 0.45 + 0.65 * dot);
        let pts = [m(a), m(b), m(d)];
        sv.poly(&pts, St::line(&col, 0.08).fill(&col, 1.0), true);
    }
    for r in &c.af.rotors {
        if let Some(g) = hover_ghost(r) {
            let ring: Vec<P2> = rotor_disk(&g, 40).into_iter().map(m).collect();
            sv.poly(&ring, St::line(c.pal.rotor, 0.25).dash("1.4 1.0"), true);
        }
        let ring: Vec<P2> = rotor_disk(r, 40).into_iter().map(m).collect();
        if c.af.blades.is_some() && is_bladed(r) {
            sv.poly(&ring, St::line(c.pal.rotor, 0.25).dash("1.4 1.0"), true);
            for j in 0..r.blades.max(1) {
                let b: Vec<P2> = blade_planform(c.af, r, j).into_iter().map(m).collect();
                sv.poly(&b, St::line(c.pal.rotor, 0.25).fill(c.pal.rotor, 0.6), true);
            }
        } else {
            sv.poly(
                &ring,
                St::line(c.pal.rotor, 0.35).fill(c.pal.rotor, 0.22),
                true,
            );
        }
        if let Some(pv) = r.pivot {
            pivot_marker(sv, m(pv), c.pal.rotor);
        }
    }
    let cg = c.af.cg();
    cg_mark(sv, m(cg), c.pal.cg, c.pal.paper);
}

// ---------------------------------------------------------------- sheet

fn legend(sv: &mut Svg, c: &Ctx, x: f64, y: f64, w: f64) {
    let p = &c.pal;
    sv.rect(x, y, w, 36.0, St::line(p.frame, 0.35));
    let mut yy = y + 6.0;
    let items: [(&str, u8); 6] = [
        ("Centre of gravity", 0),
        ("Neutral point", 1),
        ("Mean aerodynamic chord", 2),
        ("Landing gear (hidden)", 3),
        ("Rotor disk or blades / ghost", 4),
        ("Compartment (side view)", 5),
    ];
    for (i, (name, k)) in items.iter().enumerate() {
        let (cx, cy) = (x + 6.0 + (i / 3) as f64 * 52.0, yy + (i % 3) as f64 * 9.0);
        let _ = &mut yy;
        let m = (cx + 3.0, cy);
        match k {
            0 => cg_mark(sv, m, p.cg, p.paper),
            1 => np_mark(sv, m, p.np, p.paper),
            2 => sv.line((m.0 - 3.0, m.1), (m.0 + 3.0, m.1), St::line(p.mac, 0.8)),
            3 => sv.line(
                (m.0 - 3.0, m.1),
                (m.0 + 3.0, m.1),
                St::line(p.gear, 0.4).dash("1.2 0.8"),
            ),
            4 => sv.circle(
                m,
                2.4,
                St::line(p.rotor, 0.35).dash("1.4 1.0").fill(p.rotor, 0.15),
            ),
            _ => sv.rect(
                m.0 - 3.0,
                m.1 - 2.0,
                6.0,
                4.0,
                St::line(p.line, 0.15).fill(p.comp[0], 0.75),
            ),
        }
        sv.text((cx + 9.0, cy + 0.9), name, 2.1, "start", p.text, false, 0.0);
    }
    // Key numbers.
    let af = c.af;
    let (l, b, h) = af.extents();
    let mut parts = vec![
        format!("L {:.2} m", l),
        format!("b {:.2} m", b),
        format!("H {:.2} m", h),
    ];
    if let Some(w) = wing(af) {
        parts.push(format!("S {:.1} m2", w.area()));
        parts.push(format!("AR {:.2}", w.aspect_ratio()));
    }
    if af.total_mass() > 0.0 {
        parts.push(format!("m {:.0} kg", af.total_mass()));
    }
    if let Some(st) = c.st {
        parts.push(format!("SM {:.1} % MAC", st.margin_aft * 100.0));
    }
    sv.text(
        (x + 3.0, y + 33.0),
        &parts.join("   "),
        2.3,
        "start",
        p.muted,
        false,
        0.0,
    );
}

fn title_block(sv: &mut Svg, c: &Ctx, x: f64, y: f64, w: f64, h: f64, title: &str, scale_n: f64) {
    let p = &c.pal;
    sv.rect(x, y, w, h, St::line(p.frame, 0.5));
    sv.line((x, y + 22.0), (x + w, y + 22.0), St::line(p.frame, 0.3));
    sv.line(
        (x + 110.0, y + 22.0),
        (x + 110.0, y + h),
        St::line(p.frame, 0.3),
    );
    sv.text(
        (x + 3.0, y + 5.0),
        "TITLE",
        1.9,
        "start",
        p.muted,
        false,
        0.0,
    );
    sv.text((x + 3.0, y + 14.0), title, 6.0, "start", p.text, true, 0.0);
    sv.text(
        (x + 3.0, y + 19.5),
        "General arrangement, three-view",
        2.6,
        "start",
        p.muted,
        false,
        0.0,
    );
    sv.text(
        (x + 3.0, y + 27.0),
        "SCALE",
        1.9,
        "start",
        p.muted,
        false,
        0.0,
    );
    sv.text(
        (x + 3.0, y + 34.0),
        &format!("1:{}", scale_n as i64),
        5.0,
        "start",
        p.text,
        true,
        0.0,
    );
    sv.text(
        (x + 113.0, y + 27.0),
        "UNITS / SHEET",
        1.9,
        "start",
        p.muted,
        false,
        0.0,
    );
    sv.text(
        (x + 113.0, y + 34.0),
        "metres / A3",
        4.0,
        "start",
        p.text,
        false,
        0.0,
    );
    sv.text(
        (x + w - 2.0, y + h - 1.5),
        "acd-oml",
        1.9,
        "end",
        p.muted,
        false,
        0.0,
    );
    sv.text(
        (x + w - 2.0, y + 5.0),
        "Third-angle projection, nose left",
        1.9,
        "end",
        p.muted,
        false,
        0.0,
    );
}

fn render(af: &Airframe, st: Option<&Stability>, opts: &Options, px: Option<(u32, u32)>) -> String {
    let bb = bbox(af);
    let iso_on = opts.isometric;
    let s = pick_scale(bb, iso_on);
    let c = Ctx {
        af,
        st,
        pal: pal(opts.theme),
        scale: s,
    };
    let p = &c.pal;
    let title = opts.title.clone().unwrap_or_else(|| af.name.clone());
    let mut sv = Svg { out: String::new() };
    let size = match px {
        Some((w, h)) => format!(" width=\"{}\" height=\"{}\"", w, h),
        None => String::new(),
    };
    let _ = writeln!(
        sv.out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\"{} data-oml-views=\"top side front{}\">",
        f(SHEET_W),
        f(SHEET_H),
        size,
        if iso_on { " isometric" } else { "" }
    );
    let _ = writeln!(
        sv.out,
        "<title>{}</title>",
        esc(&format!("{} - three-view drawing", title))
    );
    sv.rect(
        0.0,
        0.0,
        SHEET_W,
        SHEET_H,
        St::line("none", 0.0).fill(p.paper, 1.0),
    );
    sv.rect(
        10.0,
        10.0,
        SHEET_W - 20.0,
        SHEET_H - 20.0,
        St::line(p.frame, 0.7),
    );

    // Views.
    let span_r = (-bb.y, bb.y);
    let xr = (bb.x0, bb.x1);
    let zr = (bb.z0, bb.z1);
    let col_x = |col: (f64, f64), w: f64| col.0 + (col.1 - w) / 2.0;

    let mut top = make_view(0.0, TOP_Y, xr, span_r, s, 1.0, 1.0, hx, vy);
    top.x = col_x(LEFT, top.w);
    let mut side = make_view(0.0, top.y + top.h + 4.0, xr, zr, s, 1.0, -1.0, hx, vz);
    side.x = col_x(LEFT, side.w);
    let mut front = make_view(0.0, TOP_Y, span_r, zr, s, -1.0, -1.0, hy, vz);
    front.x = col_x(RIGHT, front.w);

    // Top view.
    frame(&mut sv, &c, &top, "TOP VIEW", opts.grid);
    draw_gear(&mut sv, &c, &top, 0);
    draw_bodies(&mut sv, &c, &top, 0);
    draw_surfaces(&mut sv, &c, &top, 0);
    draw_rotors(&mut sv, &c, &top);
    draw_mac(&mut sv, &c, &top);
    draw_marks(&mut sv, &c, &top, 0);
    let (tl, tr) = (top.at(bb.x0, 0.0).0, top.at(bb.x1, 0.0).0);
    let ty = top.at(0.0, bb.y).1;
    dim_h(
        &mut sv,
        &c,
        tl,
        tr,
        ty + 6.5,
        ty,
        ty,
        &format!("L = {:.2} m", bb.x1 - bb.x0),
    );
    let (ta, tb) = (top.at(0.0, -bb.y).1, top.at(0.0, bb.y).1);
    dim_v(
        &mut sv,
        &c,
        ta,
        tb,
        tr + 6.5,
        tr,
        tr,
        &format!("b = {:.2} m", 2.0 * bb.y),
    );

    // Side view.
    frame(&mut sv, &c, &side, "SIDE VIEW", opts.grid);
    let gz = af
        .gear
        .iter()
        .map(|g| g.wheel[2] - g.tire_diameter / 2.0)
        .fold(f64::MAX, f64::min);
    if gz < f64::MAX {
        let (a, b) = (side.at(bb.x0 - 10.0, gz), side.at(bb.x1 + 10.0, gz));
        sv.line(
            (a.0.max(side.x + 1.0), a.1),
            (b.0.min(side.x + side.w - 1.0), b.1),
            St::line(p.muted, 0.3).dash("3 1 0.6 1"),
        );
    }
    draw_gear(&mut sv, &c, &side, 1);
    draw_bodies(&mut sv, &c, &side, 1);
    draw_compartments(&mut sv, &c, &side);
    draw_surfaces(&mut sv, &c, &side, 1);
    draw_rotors(&mut sv, &c, &side);
    draw_cg_range(&mut sv, &c, &side, bb);
    draw_marks(&mut sv, &c, &side, 1);
    let sr = side.at(bb.x1, 0.0).0;
    let (za, zb) = (side.at(0.0, bb.z0).1, side.at(0.0, bb.z1).1);
    dim_v(
        &mut sv,
        &c,
        za,
        zb,
        sr + 6.5,
        sr,
        sr,
        &format!("H = {:.2} m", bb.z1 - bb.z0),
    );

    // Front view.
    frame(&mut sv, &c, &front, "FRONT VIEW", opts.grid);
    if gz < f64::MAX {
        let (a, b) = (front.at(bb.y + 5.0, gz), front.at(-bb.y - 5.0, gz));
        let cl = |x: f64| x.clamp(front.x + 1.0, front.x + front.w - 1.0);
        sv.line(
            (cl(a.0), a.1),
            (cl(b.0), b.1),
            St::line(p.muted, 0.3).dash("3 1 0.6 1"),
        );
    }
    draw_gear(&mut sv, &c, &front, 2);
    draw_surfaces(&mut sv, &c, &front, 2);
    draw_bodies(&mut sv, &c, &front, 2);
    draw_rotors(&mut sv, &c, &front);
    draw_marks(&mut sv, &c, &front, 2);
    let fy = front.at(0.0, bb.z0).1;
    let (fa, fb) = (front.at(bb.y, 0.0).0, front.at(-bb.y, 0.0).0);
    dim_h(
        &mut sv,
        &c,
        fa,
        fb,
        fy + 6.5,
        fy,
        fy,
        &format!("b = {:.2} m", 2.0 * bb.y),
    );

    // Isometric.
    if iso_on {
        let iy = front.y + front.h + 4.0;
        let ih = BOTTOM_Y - iy;
        if ih >= 50.0 {
            sv.rect(RIGHT.0, iy, RIGHT.1, ih, St::line(p.muted, 0.2));
            sv.text(
                (RIGHT.0 + 2.0, iy + 4.5),
                "ISOMETRIC (not to scale)",
                3.0,
                "start",
                p.text,
                true,
                0.0,
            );
            draw_iso(&mut sv, &c, RIGHT.0, iy, RIGHT.1, ih);
        }
    }

    // Bottom strip.
    legend(&mut sv, &c, 15.0, 250.0, 150.0);
    title_block(&mut sv, &c, 230.0, 250.0, 175.0, 37.0, &title, 1000.0 / s);
    sv.out.push_str("</svg>\n");
    sv.out
}

/// The drawing for an airframe alone (no static-margin data, so no neutral point).
pub fn airframe_drawing(af: &Airframe, opts: &Options) -> String {
    render(af, None, opts, None)
}

/// The drawing for a design, with the neutral point and CG range from its stability report.
pub fn drawing(d: &Design, opts: &Options) -> String {
    render(&d.airframe, Some(&d.report.stability), opts, None)
}

/// The same drawing with an explicit pixel size (`width_px` wide, A3 aspect) for a rasterizer:
/// self-contained, opaque background, no CSS and no external references.
pub fn png_ready(d: &Design, opts: &Options, width_px: u32) -> String {
    let w = width_px.max(100);
    let h = (w as f64 * SHEET_H / SHEET_W).round() as u32;
    render(&d.airframe, Some(&d.report.stability), opts, Some((w, h)))
}
