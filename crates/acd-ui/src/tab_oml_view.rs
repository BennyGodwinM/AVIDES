//! Live three-view drawing of an `acd_oml::Design` with the egui painter.
//!
//! Same conventions as the SVG export: x aft from the nose, y starboard, z up; top view with the
//! nose to the left and starboard down, side view with the nose to the left, front view seen from
//! ahead (starboard on the left of the sheet). Everything is drawn from the model, so the canvas
//! updates with every override.

use acd_core::units::{Dim, UnitSystem};
use acd_oml::airfoil::half_thickness;
use acd_oml::blades::{planform as blade_planform, BladeSet};
use acd_oml::model::*;
use acd_oml::Design;
use eframe::egui::{
    self, epaint::PathShape, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape,
    Stroke,
};

/// Drawing layers, revealed one by one in guided mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Layer {
    Wing,
    Tail,
    Fuselage,
    Propulsion,
    Gear,
    Internal,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paper {
    Follow,
    Light,
    Dark,
}

impl Paper {
    pub fn next(self) -> Paper {
        match self {
            Paper::Follow => Paper::Light,
            Paper::Light => Paper::Dark,
            Paper::Dark => Paper::Follow,
        }
    }
    pub fn is_dark(self, app_dark: bool) -> bool {
        match self {
            Paper::Follow => app_dark,
            Paper::Light => false,
            Paper::Dark => true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ViewOpts {
    pub compartments: bool,
    pub marks: bool,
    pub dims: bool,
    /// Units the dimensions and read-outs are written in.
    pub units: UnitSystem,
}

impl Default for ViewOpts {
    fn default() -> Self {
        ViewOpts {
            compartments: true,
            marks: true,
            dims: true,
            units: UnitSystem::Si,
        }
    }
}

/// A model value with its SI unit label, converted to the project's units.
pub(crate) fn in_units(u: UnitSystem, value: f64, unit: &str) -> (f64, String) {
    let dim = match unit {
        "m" => Dim::Length,
        "m2" => Dim::Area,
        "m3" => Dim::Volume,
        "kg" => Dim::Mass,
        "kg/m3" => Dim::Density,
        "m/s" => Dim::Speed,
        _ => return (value, unit.to_string()),
    };
    if u == UnitSystem::Si {
        return (value, unit.to_string());
    }
    (u.show(dim, value).0, u.ascii(dim).to_string())
}

fn length(u: UnitSystem, m: f64, decimals: usize) -> String {
    let (q, lu) = in_units(u, m, "m");
    format!("{q:.decimals$} {lu}")
}

struct Colors {
    paper: Color32,
    line: Color32,
    text: Color32,
    muted: Color32,
    body: Color32,
    surf: Color32,
    gear: Color32,
    rotor: Color32,
    cg: Color32,
    np: Color32,
}

fn colors(dark: bool) -> Colors {
    if dark {
        Colors {
            paper: Color32::from_rgb(0x10, 0x14, 0x1a),
            line: Color32::from_rgb(0xc9, 0xd3, 0xe0),
            text: Color32::from_rgb(0xe6, 0xe9, 0xee),
            muted: Color32::from_rgb(0x7d, 0x87, 0x96),
            body: Color32::from_rgb(0x2a, 0x33, 0x40),
            surf: Color32::from_rgb(0x2f, 0x4a, 0x78),
            gear: Color32::from_rgb(0x9a, 0xa5, 0xb5),
            rotor: Color32::from_rgb(0x3e, 0xcf, 0x8e),
            cg: Color32::from_rgb(0xff, 0x8a, 0x5c),
            np: Color32::from_rgb(0xf0, 0xb4, 0x29),
        }
    } else {
        Colors {
            paper: Color32::from_rgb(0xfb, 0xfc, 0xfd),
            line: Color32::from_rgb(0x1b, 0x22, 0x2c),
            text: Color32::from_rgb(0x11, 0x15, 0x1b),
            muted: Color32::from_rgb(0x70, 0x7a, 0x88),
            body: Color32::from_rgb(0xe3, 0xe8, 0xef),
            surf: Color32::from_rgb(0xc4, 0xd6, 0xf3),
            gear: Color32::from_rgb(0x55, 0x5f, 0x6d),
            rotor: Color32::from_rgb(0x12, 0x80, 0x4f),
            cg: Color32::from_rgb(0xd0, 0x4a, 0x1a),
            np: Color32::from_rgb(0xa8, 0x6a, 0x00),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Top,
    Side,
    Front,
}

/// Model-to-screen mapping of one view.
#[derive(Clone, Copy)]
struct Proj {
    kind: Kind,
    ox: f32,
    oy: f32,
    s: f32,
}

impl Proj {
    fn p(&self, v: V3) -> Pos2 {
        let (x, y, z) = (v[0] as f32, v[1] as f32, v[2] as f32);
        match self.kind {
            Kind::Top => Pos2::new(self.ox + x * self.s, self.oy + y * self.s),
            Kind::Side => Pos2::new(self.ox + x * self.s, self.oy - z * self.s),
            Kind::Front => Pos2::new(self.ox - y * self.s, self.oy - z * self.s),
        }
    }
}

/// Bounding box of the airframe: x0, x1, y half-span, z0, z1.
pub fn bbox(af: &Airframe) -> (f64, f64, f64, f64, f64) {
    let (mut x0, mut x1, mut y, mut z0, mut z1) = (f64::MAX, f64::MIN, 0.0f64, f64::MAX, f64::MIN);
    let mut pt = |p: V3| {
        x0 = x0.min(p[0]);
        x1 = x1.max(p[0]);
        y = y.max(p[1].abs());
        z0 = z0.min(p[2]);
        z1 = z1.max(p[2]);
    };
    for b in &af.bodies {
        for s in &b.sections {
            pt([s.x, b.y.abs() + s.width / 2.0, s.zc + s.height / 2.0]);
            pt([s.x, 0.0, s.zc - s.height / 2.0]);
        }
    }
    for s in &af.surfaces {
        for half in halves(s) {
            for sec in &s.sections {
                pt(surf_pt(s, sec, 0.0, half));
                pt(surf_pt(s, sec, 1.0, half));
            }
        }
    }
    for r in &af.rotors {
        for p in rotor_disk(r, 16) {
            pt(p);
        }
    }
    for g in &af.gear {
        pt([
            g.wheel[0],
            g.wheel[1].abs(),
            g.wheel[2] - g.tire_diameter / 2.0,
        ]);
    }
    if x0 > x1 {
        return (0.0, 1.0, 0.5, 0.0, 1.0);
    }
    (x0, x1, y.max(0.1), z0, z1)
}

fn rot_x(p: V3, deg: f64) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
}

fn halves(s: &Surface) -> Vec<bool> {
    if s.symmetric && !s.vertical {
        vec![false, true]
    } else {
        vec![false]
    }
}

/// Point of a surface at a section and chord fraction, in aircraft coordinates.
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

fn rotor_disk(r: &Rotor, n: usize) -> Vec<V3> {
    let ax = r.axis();
    let v = [-ax[2], 0.0, ax[0]];
    (0..n)
        .map(|j| {
            let th = std::f64::consts::TAU * j as f64 / n as f64;
            let (s, c) = th.sin_cos();
            [
                r.hub[0] + r.radius * s * v[0],
                r.hub[1] + r.radius * c,
                r.hub[2] + r.radius * s * v[2],
            ]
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

fn superellipse(w: f64, h: f64, n: f64, k: usize) -> Vec<(f64, f64)> {
    let e = 2.0 / n.max(1.0);
    (0..k)
        .map(|j| {
            let th = std::f64::consts::TAU * j as f64 / k as f64;
            let (s, c) = th.sin_cos();
            (
                0.5 * w * c.signum() * c.abs().powf(e),
                0.5 * h * s.signum() * s.abs().powf(e),
            )
        })
        .collect()
}

fn fill(p: &Painter, pts: Vec<Pos2>, c: Color32) {
    if c.a() > 0 && pts.len() >= 3 {
        p.add(Shape::convex_polygon(pts, c, Stroke::NONE));
    }
}

fn outline(p: &Painter, pts: Vec<Pos2>, st: Stroke) {
    if pts.len() >= 2 {
        p.add(Shape::Path(PathShape::closed_line(pts, st)));
    }
}

fn a(c: Color32, k: f32) -> Color32 {
    c.gamma_multiply(k.clamp(0.0, 1.0))
}

fn draw_surface(p: &Painter, pr: &Proj, s: &Surface, cl: &Colors, k: f32) {
    if k < 0.01 {
        return;
    }
    let stroke = Stroke::new(1.2_f32, a(cl.line, k));
    for half in halves(s) {
        let n = s.sections.len();
        for i in 0..n.saturating_sub(1) {
            let (c0, c1) = (&s.sections[i], &s.sections[i + 1]);
            let q = [
                surf_pt(s, c0, 0.0, half),
                surf_pt(s, c1, 0.0, half),
                surf_pt(s, c1, 1.0, half),
                surf_pt(s, c0, 1.0, half),
            ];
            fill(p, q.iter().map(|v| pr.p(*v)).collect(), a(cl.surf, k));
        }
        let mut o: Vec<Pos2> = s
            .sections
            .iter()
            .map(|c| pr.p(surf_pt(s, c, 0.0, half)))
            .collect();
        o.extend(
            s.sections
                .iter()
                .rev()
                .map(|c| pr.p(surf_pt(s, c, 1.0, half))),
        );
        outline(p, o, stroke);
    }
    // Thickness: a lens at the root in the side view, a thick line in the front view.
    if !s.vertical && s.role != SurfaceRole::VTail {
        let root = &s.sections[0];
        match pr.kind {
            Kind::Side => {
                let tc = root.tc;
                let n = 24;
                let mut up = Vec::new();
                let mut dn = Vec::new();
                for i in 0..=n {
                    let xi = i as f64 / n as f64;
                    let t = half_thickness(xi, tc) * root.chord;
                    let x = s.root_le[0] + root.x_le + xi * root.chord;
                    let z = s.root_le[2] + root.z;
                    up.push(pr.p([x, 0.0, z + t]));
                    dn.push(pr.p([x, 0.0, z - t]));
                }
                dn.reverse();
                up.extend(dn);
                fill(p, up.clone(), a(cl.surf, k));
                outline(p, up, stroke);
            }
            Kind::Front => {
                let w = (root.tc * root.chord * pr.s as f64).clamp(1.5, 7.0) as f32;
                for half in halves(s) {
                    let pts: Vec<Pos2> = s
                        .sections
                        .iter()
                        .map(|c| pr.p(surf_pt(s, c, 0.25, half)))
                        .collect();
                    p.add(Shape::line(pts, Stroke::new(w, a(cl.line, k * 0.9))));
                }
            }
            Kind::Top => {}
        }
    } else if pr.kind == Kind::Front || pr.kind == Kind::Top {
        let pts: Vec<Pos2> = s
            .sections
            .iter()
            .map(|c| pr.p(surf_pt(s, c, 0.3, false)))
            .collect();
        p.add(Shape::line(pts, Stroke::new(2.5_f32, a(cl.line, k * 0.9))));
    }
}

fn draw_body(p: &Painter, pr: &Proj, b: &Body, cl: &Colors, k: f32) {
    if k < 0.01 || b.sections.len() < 2 {
        return;
    }
    let stroke = Stroke::new(1.2_f32, a(cl.line, k));
    for off in body_offsets(b) {
        match pr.kind {
            Kind::Top | Kind::Side => {
                let edge = |s: &BodySection, sign: f64| -> V3 {
                    if pr.kind == Kind::Top {
                        [s.x, off + sign * s.width / 2.0, 0.0]
                    } else {
                        [s.x, 0.0, s.zc + sign * s.height / 2.0]
                    }
                };
                for w in b.sections.windows(2) {
                    let q = [
                        edge(&w[0], -1.0),
                        edge(&w[1], -1.0),
                        edge(&w[1], 1.0),
                        edge(&w[0], 1.0),
                    ];
                    fill(p, q.iter().map(|v| pr.p(*v)).collect(), a(cl.body, k));
                }
                let mut o: Vec<Pos2> = b.sections.iter().map(|s| pr.p(edge(s, -1.0))).collect();
                o.extend(b.sections.iter().rev().map(|s| pr.p(edge(s, 1.0))));
                outline(p, o, stroke);
            }
            Kind::Front => {
                let s = b
                    .sections
                    .iter()
                    .max_by(|x, y| (x.width * x.height).total_cmp(&(y.width * y.height)))
                    .unwrap();
                let pts: Vec<Pos2> = superellipse(s.width, s.height, s.n, 48)
                    .iter()
                    .map(|(u, v)| pr.p([s.x, off + u, s.zc + v]))
                    .collect();
                fill(p, pts.clone(), a(cl.body, k));
                outline(p, pts, stroke);
            }
        }
    }
}

fn draw_rotor(p: &Painter, pr: &Proj, r: &Rotor, blades: Option<&BladeSet>, cl: &Colors, k: f32) {
    if k < 0.01 {
        return;
    }
    let pts: Vec<Pos2> = rotor_disk(r, 40).iter().map(|v| pr.p(*v)).collect();
    let bladed = blades.filter(|_| matches!(r.kind, RotorKind::Propeller | RotorKind::Tilting));
    if let Some(set) = bladed {
        // Swept disc edge (thin), then the blade planforms.
        outline(p, pts, Stroke::new(0.8_f32, a(cl.rotor, k * 0.6)));
        for j in 0..r.blades.max(1) {
            let b: Vec<Pos2> = blade_planform(r, set, j).iter().map(|v| pr.p(*v)).collect();
            fill(p, b.clone(), a(cl.rotor, k * 0.55));
            outline(p, b, Stroke::new(1.0_f32, a(cl.rotor, k)));
        }
    } else {
        fill(p, pts.clone(), a(cl.rotor, k * 0.18));
        outline(p, pts, Stroke::new(1.4_f32, a(cl.rotor, k)));
    }
    if let Some(pv) = r.pivot {
        let c = pr.p(pv);
        let st = Stroke::new(1.2_f32, a(cl.rotor, k));
        p.circle_stroke(c, 4.0, st);
        p.line_segment([c - vec2(6.0, 0.0), c + vec2(6.0, 0.0)], st);
        p.line_segment([c - vec2(0.0, 6.0), c + vec2(0.0, 6.0)], st);
    }
}

fn draw_gear(p: &Painter, pr: &Proj, g: &GearLeg, cl: &Colors, k: f32) {
    if k < 0.01 {
        return;
    }
    let mut legs = vec![(g.attach, g.wheel)];
    if g.symmetric && g.wheel[1].abs() > 1e-9 {
        legs.push((
            [g.attach[0], -g.attach[1], g.attach[2]],
            [g.wheel[0], -g.wheel[1], g.wheel[2]],
        ));
    }
    let st = Stroke::new(1.3_f32, a(cl.gear, k));
    for (at, wh) in legs {
        p.line_segment([pr.p(at), pr.p(wh)], st);
        let (d, w) = (g.tire_diameter, g.tire_width);
        match pr.kind {
            Kind::Side => {
                p.circle(pr.p(wh), (d / 2.0) as f32 * pr.s, a(cl.gear, k * 0.35), st);
            }
            Kind::Top => {
                let r = Rect::from_two_pos(
                    pr.p([wh[0] - d / 2.0, wh[1] - w / 2.0, 0.0]),
                    pr.p([wh[0] + d / 2.0, wh[1] + w / 2.0, 0.0]),
                );
                p.rect(r, 2.0, a(cl.gear, k * 0.35), st, egui::StrokeKind::Middle);
            }
            Kind::Front => {
                let r = Rect::from_two_pos(
                    pr.p([0.0, wh[1] - w / 2.0, wh[2] - d / 2.0]),
                    pr.p([0.0, wh[1] + w / 2.0, wh[2] + d / 2.0]),
                );
                p.rect(r, 2.0, a(cl.gear, k * 0.35), st, egui::StrokeKind::Middle);
            }
        }
    }
}

fn draw_compartments(p: &Painter, pr: &Proj, af: &Airframe, cl: &Colors, k: f32) {
    let Some(f) = af.fuselage() else { return };
    for (i, c) in af.compartments.iter().enumerate() {
        let (s0, s1) = (f.at(c.x0), f.at(c.x1));
        let q = [
            [c.x0, 0.0, s0.zc + s0.height / 2.0],
            [c.x1, 0.0, s1.zc + s1.height / 2.0],
            [c.x1, 0.0, s1.zc - s1.height / 2.0],
            [c.x0, 0.0, s0.zc - s0.height / 2.0],
        ];
        let col = crate::theme::series_color(i + 2);
        let pts: Vec<Pos2> = q.iter().map(|v| pr.p(*v)).collect();
        fill(p, pts.clone(), a(col, k * 0.22));
        outline(p, pts, Stroke::new(0.8_f32, a(col, k * 0.7)));
        let mid = pr.p([(c.x0 + c.x1) / 2.0, 0.0, (s0.zc + s1.zc) / 2.0]);
        let g = p.layout_no_wrap(c.name.clone(), FontId::proportional(9.5), a(cl.text, k));
        if g.size().x + 4.0 < (c.x1 - c.x0) as f32 * pr.s {
            p.galley(mid - g.size() / 2.0, g, a(cl.text, k));
        }
    }
}

fn mark_cg(p: &Painter, c: Pos2, cl: &Colors, k: f32) {
    let r = 6.0;
    p.circle(c, r, a(cl.paper, k), Stroke::new(1.4_f32, a(cl.cg, k)));
    for (s, e) in [(0.0, 90.0f32), (180.0, 270.0)] {
        let pts: Vec<Pos2> = std::iter::once(c)
            .chain((0..=8).map(|i| {
                let t = (s + (e - s) * i as f32 / 8.0).to_radians();
                c + vec2(t.cos(), -t.sin()) * r
            }))
            .collect();
        fill(p, pts, a(cl.cg, k));
    }
}

fn mark_np(p: &Painter, c: Pos2, cl: &Colors, k: f32) {
    let pts = vec![c + vec2(0.0, -7.0), c + vec2(6.5, 5.0), c + vec2(-6.5, 5.0)];
    fill(p, pts.clone(), a(cl.np, k * 0.35));
    outline(p, pts, Stroke::new(1.4_f32, a(cl.np, k)));
}

fn dim_line(p: &Painter, a0: Pos2, a1: Pos2, label: String, cl: &Colors, k: f32, vertical: bool) {
    let st = Stroke::new(0.8_f32, a(cl.muted, k));
    p.line_segment([a0, a1], st);
    for e in [a0, a1] {
        let d = if vertical {
            vec2(4.0, 0.0)
        } else {
            vec2(0.0, 4.0)
        };
        p.line_segment([e - d, e + d], st);
    }
    let mid = a0 + (a1 - a0) * 0.5;
    let (pos, al) = if vertical {
        (mid + vec2(6.0, 0.0), Align2::LEFT_CENTER)
    } else {
        (mid + vec2(0.0, 8.0), Align2::CENTER_CENTER)
    };
    p.text(pos, al, label, FontId::proportional(10.5), a(cl.muted, k));
}

/// Draw the three views in a canvas of the given height. `layer_alpha` gives the target opacity
/// of each layer (guided mode reveals them one by one); `fresh` fades in a new result.
pub fn three_view(
    ui: &mut egui::Ui,
    d: &Design,
    dark: bool,
    opts: &ViewOpts,
    fresh: f32,
    layer_alpha: &dyn Fn(Layer) -> f32,
    height: f32,
) {
    three_view_af(
        ui,
        &d.airframe,
        &d.report.stability,
        dark,
        opts,
        fresh,
        layer_alpha,
        height,
    );
}

/// The three-view of any airframe (the builder has no automatic design behind it).
#[allow(clippy::too_many_arguments)]
pub fn three_view_af(
    ui: &mut egui::Ui,
    af: &Airframe,
    st: &acd_oml::design::Stability,
    dark: bool,
    opts: &ViewOpts,
    fresh: f32,
    layer_alpha: &dyn Fn(Layer) -> f32,
    height: f32,
) {
    let cl = colors(dark);
    let (resp, p) = ui.allocate_painter(vec2(ui.available_width(), height), Sense::hover());
    let rect = resp.rect;
    p.rect_filled(rect, 8.0, cl.paper);
    p.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0_f32, a(cl.muted, 0.4)),
        egui::StrokeKind::Inside,
    );
    let p = p.with_clip_rect(rect);
    let (x0, x1, yh, z0, z1) = bbox(af);
    let (l, b, h) = (x1 - x0, 2.0 * yh, z1 - z0);
    let (pad, gap) = (30.0f32, 40.0f32);
    let s_w = (rect.width() - 2.0 * pad - gap) / (l + b) as f32;
    let s_h = (rect.height() - 2.0 * pad - gap) / (b + h) as f32;
    let s_target = s_w.min(s_h).max(1.0);
    let ctx = ui.ctx().clone();
    // The scale glides when a new design has a different size.
    let s = ctx.animate_value_with_time(egui::Id::new("oml-scale"), s_target, 0.25);
    if (s - s_target).abs() > 0.01 {
        ctx.request_repaint();
    }
    let total_w = (l + b) as f32 * s + gap;
    let total_h = (b + h) as f32 * s + gap;
    let left = rect.left() + (rect.width() - total_w) / 2.0;
    let top = rect.top() + (rect.height() - total_h) / 2.0;
    let top_pr = Proj {
        kind: Kind::Top,
        ox: left - x0 as f32 * s,
        oy: top + (b as f32 * s) / 2.0,
        s,
    };
    let side_top = top + b as f32 * s + gap;
    let side_pr = Proj {
        kind: Kind::Side,
        ox: left - x0 as f32 * s,
        oy: side_top + z1 as f32 * s,
        s,
    };
    let front_pr = Proj {
        kind: Kind::Front,
        ox: left + l as f32 * s + gap + (b as f32 * s) / 2.0,
        oy: side_top + z1 as f32 * s,
        s,
    };
    let la = |layer: Layer| {
        let t = layer_alpha(layer);
        ctx.animate_value_with_time(egui::Id::new(("oml-layer", layer)), t, 0.25) * fresh
    };
    let (k_w, k_t, k_f, k_p, k_g, k_i) = (
        la(Layer::Wing),
        la(Layer::Tail),
        la(Layer::Fuselage),
        la(Layer::Propulsion),
        la(Layer::Gear),
        la(Layer::Internal),
    );
    let surf_k = |s: &Surface| match s.role {
        SurfaceRole::Wing | SurfaceRole::Canard | SurfaceRole::RearWing | SurfaceRole::Winglet => {
            k_w
        }
        _ => k_t,
    };
    let body_k = |b: &Body| match b.role {
        BodyRole::Fuselage => k_f,
        BodyRole::Boom | BodyRole::Pylon => k_t,
        _ => k_p,
    };
    let cg = af.cg();
    let wing = af.surface(SurfaceRole::Wing);

    // Cell captions and centre lines.
    let cap = |pt: Pos2, t: &str| {
        p.text(
            pt,
            Align2::LEFT_TOP,
            t,
            FontId::proportional(10.0),
            a(cl.muted, 0.9),
        );
    };
    cap(Pos2::new(left, top - 14.0), "TOP");
    cap(Pos2::new(left, side_top - 14.0), "SIDE");
    cap(
        Pos2::new(left + l as f32 * s + gap, side_top - 14.0),
        "FRONT",
    );
    let dash = Stroke::new(0.6_f32, a(cl.muted, 0.6));
    for sh in Shape::dashed_line(
        &[
            top_pr.p([x0 - 0.5, 0.0, 0.0]),
            top_pr.p([x1 + 0.5, 0.0, 0.0]),
        ],
        dash,
        6.0,
        4.0,
    ) {
        p.add(sh);
    }
    for sh in Shape::dashed_line(
        &[
            front_pr.p([0.0, 0.0, z0 - 0.3]),
            front_pr.p([0.0, 0.0, z1 + 0.3]),
        ],
        dash,
        6.0,
        4.0,
    ) {
        p.add(sh);
    }
    // Ground line in the side and front views.
    let gz = af.ground_z;
    if k_g > 0.01 || af.gear.is_empty() {
        let gst = Stroke::new(0.8_f32, a(cl.muted, 0.7));
        p.line_segment(
            [
                side_pr.p([x0 - 0.5, 0.0, gz]),
                side_pr.p([x1 + 0.5, 0.0, gz]),
            ],
            gst,
        );
        p.line_segment(
            [
                front_pr.p([0.0, yh + 0.3, gz]),
                front_pr.p([0.0, -yh - 0.3, gz]),
            ],
            gst,
        );
    }

    for pr in [&top_pr, &side_pr, &front_pr] {
        // Draw bodies largest first so nacelles sit on top of the fuselage.
        let mut bodies: Vec<&Body> = af.bodies.iter().collect();
        bodies.sort_by(|x, y| {
            (y.max_width() * y.max_height()).total_cmp(&(x.max_width() * x.max_height()))
        });
        for g in &af.gear {
            draw_gear(&p, pr, g, &cl, k_g);
        }
        for bd in bodies {
            draw_body(&p, pr, bd, &cl, body_k(bd));
        }
        if opts.compartments && pr.kind == Kind::Side {
            draw_compartments(&p, pr, af, &cl, k_i);
        }
        for sf in &af.surfaces {
            draw_surface(&p, pr, sf, &cl, surf_k(sf));
        }
        for r in &af.rotors {
            draw_rotor(&p, pr, r, af.blades.as_ref(), &cl, k_p);
        }
    }

    // CG range, centre of gravity, neutral point and MAC.
    if opts.marks && k_i > 0.01 {
        let z = cg[2];
        let band = |pr: &Proj, zz: f64| {
            let (a0, a1) = (pr.p([st.x_cg_fwd, 0.0, zz]), pr.p([st.x_cg_aft, 0.0, zz]));
            p.line_segment([a0, a1], Stroke::new(4.0_f32, a(cl.cg, k_i * 0.45)));
        };
        band(&top_pr, 0.0);
        band(&side_pr, z);
        mark_np(&p, top_pr.p([st.x_np, 0.0, 0.0]), &cl, k_i);
        mark_np(&p, side_pr.p([st.x_np, 0.0, z]), &cl, k_i);
        let cgx = ctx.animate_value_with_time(egui::Id::new("oml-cgx"), cg[0] as f32, 0.3) as f64;
        mark_cg(&p, top_pr.p([cgx, 0.0, 0.0]), &cl, k_i);
        mark_cg(&p, side_pr.p([cgx, 0.0, z]), &cl, k_i);
        if let Some(w) = wing {
            let (mac, ymac, xle) = w.mac();
            let xl = w.root_le[0] + xle;
            let st2 = Stroke::new(2.0_f32, a(cl.np, k_i));
            p.line_segment(
                [
                    top_pr.p([xl, ymac + w.root_le[1], 0.0]),
                    top_pr.p([xl + mac, ymac + w.root_le[1], 0.0]),
                ],
                st2,
            );
            p.text(
                top_pr.p([xl + mac / 2.0, ymac + w.root_le[1], 0.0]) + vec2(0.0, 10.0),
                Align2::CENTER_CENTER,
                {
                    let (q, lu) = in_units(opts.units, mac, "m");
                    format!("MAC {q:.2} {lu}")
                },
                FontId::proportional(10.0),
                a(cl.np, k_i),
            );
        }
        p.text(
            side_pr.p([cgx, 0.0, z]) + vec2(0.0, -12.0),
            Align2::CENTER_BOTTOM,
            "CG",
            FontId::proportional(10.5),
            a(cl.cg, k_i),
        );
        p.text(
            side_pr.p([st.x_np, 0.0, z]) + vec2(0.0, 14.0),
            Align2::CENTER_TOP,
            "NP",
            FontId::proportional(10.5),
            a(cl.np, k_i),
        );
    }

    // Dimensions.
    if opts.dims {
        let k = fresh;
        dim_line(
            &p,
            top_pr.p([x0, yh + 1.0, 0.0]),
            top_pr.p([x1, yh + 1.0, 0.0]),
            length(opts.units, l, 1),
            &cl,
            k,
            false,
        );
        dim_line(
            &p,
            top_pr.p([x1 + 0.8, -yh, 0.0]),
            top_pr.p([x1 + 0.8, yh, 0.0]),
            length(opts.units, b, 1),
            &cl,
            k,
            true,
        );
        dim_line(
            &p,
            front_pr.p([0.0, -yh - 0.9, z0]),
            front_pr.p([0.0, -yh - 0.9, z1]),
            length(opts.units, h, 1),
            &cl,
            k,
            true,
        );
    }

    // Legend and hover read-out.
    let rotor_label = if af.blades.is_some() {
        "rotor blades / swept disc"
    } else {
        "rotor disk"
    };
    let mut lg = rect.left_bottom() + vec2(10.0, -10.0);
    for (txt, col) in [
        ("CG (band: fwd to aft)", cl.cg),
        ("neutral point / MAC", cl.np),
        (rotor_label, cl.rotor),
    ] {
        if txt == rotor_label && (af.rotors.is_empty() || k_p < 0.01) {
            continue;
        }
        if txt != rotor_label && (!opts.marks || k_i < 0.01) {
            continue;
        }
        p.circle_filled(lg + vec2(0.0, -4.0), 3.5, a(col, 0.9));
        let r = p.text(
            lg + vec2(8.0, 0.0),
            Align2::LEFT_BOTTOM,
            txt,
            FontId::proportional(10.0),
            a(cl.muted, 1.0),
        );
        lg.x = r.right() + 14.0;
    }
    let hover = if std::env::var_os("ACD_OML_NOHOVER").is_some() {
        None
    } else {
        resp.hover_pos()
    };
    if let Some(hp) = hover {
        let in_left = hp.x >= left && hp.x <= left + l as f32 * s;
        if in_left && (hp.y >= top && hp.y <= side_top + h as f32 * s) {
            let x = (hp.x - top_pr.ox) / s;
            let gs = Stroke::new(0.8_f32, a(cl.accent_like(), 0.8));
            p.line_segment(
                [
                    Pos2::new(hp.x, top),
                    Pos2::new(hp.x, side_top + h as f32 * s),
                ],
                gs,
            );
            p.text(
                Pos2::new(hp.x + 5.0, rect.top() + 6.0),
                Align2::LEFT_TOP,
                format!(
                    "x = {}  ({:.0} % of length)",
                    length(opts.units, x as f64, 2),
                    100.0 * (x as f64 - x0) / l
                ),
                FontId::proportional(10.5),
                a(cl.text, 0.9),
            );
        }
    }
}

impl Colors {
    fn accent_like(&self) -> Color32 {
        self.rotor
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acd_oml::{OmlInputs, Overrides};

    fn design(path: &str) -> Design {
        let p = acd_core::Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
        let sol = acd_core::solve(&p);
        acd_oml::design(&OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap())
    }

    #[test]
    fn bbox_matches_model_extents_for_examples() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/");
        for f in [
            "fighter.toml",
            "tactical_airlifter.toml",
            "layout_vtol_tiltrotor.toml",
        ] {
            let d = design(&format!("{root}{f}"));
            let (x0, x1, y, z0, z1) = bbox(&d.airframe);
            let (l, b, h) = d.airframe.extents();
            assert!(x1 > x0 && z1 > z0, "{f}");
            // Same box as the model's own extents, within the gear and rotor details drawn here.
            assert!(
                ((x1 - x0) - l).abs() / l < 0.15,
                "{f}: length {} vs {l}",
                x1 - x0
            );
            assert!(
                ((2.0 * y) - b).abs() / b < 0.15,
                "{f}: span {} vs {b}",
                2.0 * y
            );
            assert!(
                // The model's own height ignores the lower half of rotor disks, so ours may be larger.
                (z1 - z0) >= 0.85 * h && (z1 - z0) <= 1.4 * h,
                "{f}: height {} vs {h}",
                z1 - z0
            );
        }
    }

    #[test]
    fn model_values_follow_the_project_units() {
        let (v, u) = in_units(UnitSystem::Imperial, 3.048, "m");
        assert!((v - 10.0).abs() < 1e-9 && u == "ft");
        assert_eq!(length(UnitSystem::Imperial, 3.048, 1), "10.0 ft");
        assert_eq!(length(UnitSystem::Si, 3.048, 2), "3.05 m");
        // Angles and percentages are the same in both systems.
        assert_eq!(
            in_units(UnitSystem::Imperial, 15.0, "deg"),
            (15.0, "deg".to_string())
        );
    }

    #[test]
    fn projection_orientation() {
        let top = Proj {
            kind: Kind::Top,
            ox: 0.0,
            oy: 0.0,
            s: 2.0,
        };
        let front = Proj {
            kind: Kind::Front,
            ox: 0.0,
            oy: 0.0,
            s: 2.0,
        };
        // Starboard (+y) is down in the top view and to the left in the front view.
        assert!(top.p([1.0, 1.0, 0.0]).y > 0.0);
        assert!(front.p([0.0, 1.0, 0.0]).x < 0.0);
    }

    #[test]
    fn paper_cycles_and_follows_app() {
        assert!(Paper::Follow.is_dark(true) && !Paper::Follow.is_dark(false));
        assert!(!Paper::Light.is_dark(true) && Paper::Dark.is_dark(false));
        assert_eq!(Paper::Dark.next(), Paper::Follow);
    }
}
