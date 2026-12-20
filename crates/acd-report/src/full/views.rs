//! Drawings and distributions from the OML design (`acd-oml`): 3-view, airfoil sections, span and
//! body distributions, area-rule plot and the CG envelope. Every number comes from `acd_oml::design`.

use super::model::{Figure, Series};
use acd_core::{Project, Solution};
use acd_oml::design::{design, Design};
use acd_oml::inputs::{OmlInputs, Overrides};
use acd_oml::model::*;

const NAN: (f64, f64) = (f64::NAN, f64::NAN);

/// Size the OML for the project's design point (deterministic and cheap).
pub(super) fn compute(p: &Project, s: &Solution) -> Option<Design> {
    let ov = Overrides::from_project(p).unwrap_or_default();
    let inp = OmlInputs::from_solution(p, s, ov)?;
    Some(design(&inp))
}

struct Units {
    len: f64,
    l: &'static str,
    mass: f64,
    m: &'static str,
    area: f64,
    a: &'static str,
}

fn units(si: bool) -> Units {
    if si {
        Units {
            len: 1.0,
            l: "m",
            mass: 1.0,
            m: "kg",
            area: 1.0,
            a: "m2",
        }
    } else {
        Units {
            len: 3.280_84,
            l: "ft",
            mass: 2.204_62,
            m: "lb",
            area: 10.7639,
            a: "ft2",
        }
    }
}

fn rot_x(p: V3, deg: f64) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
}

/// Point on a surface at a section and chord fraction (follows the OML mesh construction).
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

fn planform(s: &Surface, mirror: bool) -> Vec<V3> {
    let mut v: Vec<V3> = s
        .sections
        .iter()
        .map(|c| surf_pt(s, c, 0.0, mirror))
        .collect();
    v.extend(s.sections.iter().rev().map(|c| surf_pt(s, c, 1.0, mirror)));
    v
}

fn offsets(b: &Body) -> Vec<f64> {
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
            let th = 2.0 * std::f64::consts::PI * j as f64 / k as f64;
            let (s, c) = th.sin_cos();
            (
                0.5 * w * c.signum() * c.abs().powf(e),
                0.5 * h * s.signum() * s.abs().powf(e),
            )
        })
        .collect()
}

fn disk(r: &Rotor, n: usize) -> Vec<V3> {
    let ax = r.axis();
    let a: V3 = if ax[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let cross = |p: V3, q: V3| {
        [
            p[1] * q[2] - p[2] * q[1],
            p[2] * q[0] - p[0] * q[2],
            p[0] * q[1] - p[1] * q[0],
        ]
    };
    let norm = |p: V3| {
        let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-12);
        [p[0] / l, p[1] / l, p[2] / l]
    };
    let u = norm(cross(ax, a));
    let w = cross(ax, u);
    (0..=n)
        .map(|i| {
            let t = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
            let (s, c) = t.sin_cos();
            [
                r.hub[0] + r.radius * (c * u[0] + s * w[0]),
                r.hub[1] + r.radius * (c * u[1] + s * w[1]),
                r.hub[2] + r.radius * (c * u[2] + s * w[2]),
            ]
        })
        .collect()
}

/// Projection of the airframe on a plane: `h` and `v` pick the coordinates.
#[derive(Clone, Copy)]
enum View {
    Top,
    Side,
    Front,
}

impl View {
    fn pt(self, q: V3, k: f64) -> (f64, f64) {
        match self {
            View::Top => (q[0] * k, q[1] * k),
            View::Side => (q[0] * k, q[2] * k),
            View::Front => (q[1] * k, q[2] * k),
        }
    }
    fn polys(self, v: &[V3], k: f64) -> Vec<(f64, f64)> {
        v.iter().map(|q| self.pt(*q, k)).collect()
    }
}

fn series(name: &str, fill: bool, dashed: bool, pts: Vec<(f64, f64)>) -> Series {
    Series {
        name: name.into(),
        pts,
        fill,
        dashed,
        ..Default::default()
    }
}

fn push_closed(out: &mut Vec<(f64, f64)>, poly: Vec<(f64, f64)>) {
    if poly.len() > 1 {
        if !out.is_empty() {
            out.push(NAN);
        }
        out.extend(poly);
    }
}

fn view_figure(d: &Design, v: View, u: &Units, title: &str) -> Figure {
    let af = &d.airframe;
    let k = u.len;
    let mut bodies = Vec::new();
    let mut surf = Vec::new();
    let mut gear = Vec::new();
    let mut rot = Vec::new();
    for b in &af.bodies {
        if b.sections.is_empty() {
            continue;
        }
        for off in offsets(b) {
            match v {
                View::Top => {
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
                    push_closed(&mut bodies, v.polys(&pts, k));
                }
                View::Side => {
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
                    push_closed(&mut bodies, v.polys(&pts, k));
                }
                View::Front => {
                    if let Some(big) = b
                        .sections
                        .iter()
                        .max_by(|a, c| (a.width * a.height).total_cmp(&(c.width * c.height)))
                    {
                        let ring: Vec<V3> = superellipse(big.width, big.height, big.n, 60)
                            .into_iter()
                            .map(|(y, z)| [0.0, off + y, big.zc + z])
                            .collect();
                        push_closed(&mut bodies, v.polys(&ring, k));
                    }
                }
            }
        }
    }
    for s in &af.surfaces {
        if s.sections.len() < 2 {
            continue;
        }
        match v {
            View::Top => {
                for m in halves(s) {
                    push_closed(&mut surf, v.polys(&planform(s, m), k));
                }
            }
            View::Side => {
                if s.vertical || s.cant_deg.abs() > 1e-9 {
                    push_closed(&mut surf, v.polys(&planform(s, false), k));
                } else {
                    let sec = &s.sections[0];
                    let pts: Vec<V3> =
                        acd_oml::airfoil::outline(sec.tc, sec.camber, sec.camber_pos, 24)
                            .into_iter()
                            .map(|q| {
                                [
                                    s.root_le[0] + sec.x_le + q[0] * sec.chord,
                                    0.0,
                                    s.root_le[2] + sec.z + q[1] * sec.chord,
                                ]
                            })
                            .collect();
                    push_closed(&mut surf, v.polys(&pts, k));
                }
            }
            View::Front => {
                for m in halves(s) {
                    let line: Vec<V3> = s.sections.iter().map(|c| surf_pt(s, c, 0.25, m)).collect();
                    if !surf.is_empty() {
                        surf.push(NAN);
                    }
                    surf.extend(v.polys(&line, k));
                }
            }
        }
    }
    for g in &af.gear {
        let mut legs = vec![1.0];
        if g.symmetric {
            legs.push(-1.0);
        }
        for sg in legs {
            let (a, w) = (
                [g.attach[0], g.attach[1] * sg, g.attach[2]],
                [g.wheel[0], g.wheel[1] * sg, g.wheel[2]],
            );
            if !gear.is_empty() {
                gear.push(NAN);
            }
            gear.extend(v.polys(&[a, w], k));
            // Wheel as a rectangle (top, front) or a circle (side).
            let (dd, ww) = (g.tire_diameter, g.tire_width);
            let wheel: Vec<(f64, f64)> = match v {
                View::Side => (0..=24)
                    .map(|i| {
                        let t = 2.0 * std::f64::consts::PI * i as f64 / 24.0;
                        (
                            (w[0] + dd / 2.0 * t.cos()) * k,
                            (w[2] + dd / 2.0 * t.sin()) * k,
                        )
                    })
                    .collect(),
                View::Top => vec![
                    ((w[0] - dd / 2.0) * k, (w[1] - ww / 2.0) * k),
                    ((w[0] + dd / 2.0) * k, (w[1] - ww / 2.0) * k),
                    ((w[0] + dd / 2.0) * k, (w[1] + ww / 2.0) * k),
                    ((w[0] - dd / 2.0) * k, (w[1] + ww / 2.0) * k),
                    ((w[0] - dd / 2.0) * k, (w[1] - ww / 2.0) * k),
                ],
                View::Front => vec![
                    ((w[1] - ww / 2.0) * k, (w[2] - dd / 2.0) * k),
                    ((w[1] + ww / 2.0) * k, (w[2] - dd / 2.0) * k),
                    ((w[1] + ww / 2.0) * k, (w[2] + dd / 2.0) * k),
                    ((w[1] - ww / 2.0) * k, (w[2] + dd / 2.0) * k),
                    ((w[1] - ww / 2.0) * k, (w[2] - dd / 2.0) * k),
                ],
            };
            gear.push(NAN);
            gear.extend(wheel);
        }
    }
    for r in &af.rotors {
        let ring = disk(r, 48);
        if !rot.is_empty() {
            rot.push(NAN);
        }
        rot.extend(v.polys(&ring, k));
    }
    let mut fig = Figure {
        caption: format!("{title} of the sized outer mold line"),
        x_label: match v {
            View::Front => format!("y ({})", u.l),
            _ => format!("x, aft ({})", u.l),
        },
        y_label: match v {
            View::Top => format!("y ({})", u.l),
            _ => format!("z, up ({})", u.l),
        },
        equal: true,
        note:
            "Dimensions in the OML module's coordinates: x aft from the nose, y to starboard, z up."
                .into(),
        ..Default::default()
    };
    if !bodies.is_empty() {
        fig.series
            .push(series("Fuselage, nacelles, booms", true, false, bodies));
    }
    if !surf.is_empty() {
        fig.series
            .push(series("Lifting surfaces", true, false, surf));
    }
    if !gear.is_empty() {
        fig.series.push(series("Landing gear", false, false, gear));
    }
    if !rot.is_empty() {
        fig.series
            .push(series("Rotor and propeller disks", false, true, rot));
    }
    // Reference points on the side and top views.
    if !matches!(v, View::Front) {
        let st = &d.report.stability;
        let zc = af.fuselage().map(|b| b.at(st.x_np).zc).unwrap_or(0.0);
        let cg: Vec<(f64, f64)> = d
            .report
            .cg_cases
            .iter()
            .map(|c| match v {
                View::Top => (c.x_cg * k, 0.0),
                _ => (
                    c.x_cg * k,
                    af.fuselage().map(|b| b.at(c.x_cg).zc).unwrap_or(0.0) * k,
                ),
            })
            .collect();
        if !cg.is_empty() {
            fig.series.push(Series {
                name: "CG, each loading case".into(),
                pts: cg,
                marker: true,
                ..Default::default()
            });
        }
        fig.series.push(Series {
            name: "Neutral point".into(),
            pts: vec![(
                st.x_np * k,
                if matches!(v, View::Top) { 0.0 } else { zc * k },
            )],
            marker: true,
            ..Default::default()
        });
    }
    fig
}

fn wing(d: &Design) -> Option<&Surface> {
    d.airframe.surface(SurfaceRole::Wing)
}

/// All OML figures, in report order.
pub(super) fn figures(d: &Design, si: bool) -> Vec<Figure> {
    let u = units(si);
    let af = &d.airframe;
    let mut out = vec![
        view_figure(d, View::Top, &u, "Top view (planform)"),
        view_figure(d, View::Side, &u, "Side view"),
        view_figure(d, View::Front, &u, "Front view"),
    ];
    // Airfoil sections (root and tip of the wing, root of the horizontal tail).
    let mut sec_fig = Figure {
        caption: "Airfoil sections used for the lofted surfaces (NACA 4-digit family), to scale"
            .into(),
        x_label: "x/c".into(),
        y_label: "z/c".into(),
        equal: true,
        ..Default::default()
    };
    let mut add = |name: String, s: &Section| {
        let pts: Vec<(f64, f64)> = acd_oml::airfoil::outline(s.tc, s.camber, s.camber_pos, 60)
            .into_iter()
            .map(|q| (q[0], q[1]))
            .collect();
        sec_fig.series.push(series(&name, true, false, pts));
    };
    if let Some(w) = wing(d) {
        if let (Some(a), Some(b)) = (w.sections.first(), w.sections.last()) {
            add(format!("Wing root, t/c = {:.3}", a.tc), a);
            if w.sections.len() > 1 {
                add(format!("Wing tip, t/c = {:.3}", b.tc), b);
            }
        }
    }
    if let Some(t) = af.surface(SurfaceRole::HorizontalTail) {
        if let Some(a) = t.sections.first() {
            add(format!("Horizontal tail root, t/c = {:.3}", a.tc), a);
        }
    }
    if !sec_fig.series.is_empty() {
        // Offset the sections vertically so they do not overlap.
        let mut dz = 0.0;
        for s in sec_fig.series.iter_mut() {
            let top = s
                .pts
                .iter()
                .filter(|p| p.1.is_finite())
                .map(|p| p.1)
                .fold(f64::MIN, f64::max);
            let bot = s
                .pts
                .iter()
                .filter(|p| p.1.is_finite())
                .map(|p| p.1)
                .fold(f64::MAX, f64::min);
            for p in s.pts.iter_mut() {
                p.1 -= dz + top;
            }
            dz += top - bot + 0.08;
        }
        sec_fig.y_label = "z/c (sections stacked)".into();
        out.push(sec_fig);
    }
    // Span distributions of the wing.
    if let Some(w) = wing(d) {
        let semi = w.semi_span();
        let ys: Vec<f64> = (0..=40).map(|i| semi * i as f64 / 40.0).collect();
        let chord: Vec<(f64, f64)> = ys
            .iter()
            .map(|&y| (y * u.len, w.chord_at(y) * u.len))
            .collect();
        let xle: Vec<(f64, f64)> = ys
            .iter()
            .map(|&y| (y * u.len, w.x_le_at(y) * u.len))
            .collect();
        out.push(Figure {
            caption: "Wing chord and leading-edge position along the semi-span".into(),
            x_label: format!("Span station y ({})", u.l),
            y_label: format!("Length ({})", u.l),
            series: vec![
                series("Chord", false, false, chord),
                series("Leading-edge x offset", false, true, xle),
            ],
            ..Default::default()
        });
        let tw: Vec<(f64, f64)> = ys
            .iter()
            .map(|&y| (y * u.len, w.interp(y, |s| s.twist)))
            .collect();
        let tc: Vec<(f64, f64)> = ys
            .iter()
            .map(|&y| (y * u.len, 100.0 * w.interp(y, |s| s.tc)))
            .collect();
        out.push(Figure {
            caption: "Wing twist and thickness ratio along the semi-span".into(),
            x_label: format!("Span station y ({})", u.l),
            y_label: "Twist (deg), t/c (%)".into(),
            series: vec![
                series("Twist (deg, nose up)", false, false, tw),
                series("Thickness ratio t/c (%)", false, true, tc),
            ],
            ..Default::default()
        });
    }
    // Fuselage width and height along its length.
    if let Some(f) = af.fuselage() {
        let wd: Vec<(f64, f64)> = f
            .sections
            .iter()
            .map(|s| (s.x * u.len, s.width * u.len))
            .collect();
        let ht: Vec<(f64, f64)> = f
            .sections
            .iter()
            .map(|s| (s.x * u.len, s.height * u.len))
            .collect();
        out.push(Figure {
            caption: "Fuselage width and height along its length".into(),
            x_label: format!("x, aft ({})", u.l),
            y_label: format!("Dimension ({})", u.l),
            series: vec![
                series("Width", false, false, wd),
                series("Height", false, true, ht),
            ],
            ..Default::default()
        });
    }
    // Cross-sectional area distribution and the area rule.
    if let Some(a) = &d.report.area_rule {
        let pair = |v: &Vec<f64>| -> Vec<(f64, f64)> {
            a.x.iter()
                .zip(v)
                .map(|(&x, &y)| (x * u.len, y * u.area))
                .collect()
        };
        out.push(Figure {
            caption: format!(
                "Cross-sectional area distribution against the ideal (Sears-Haack) body; RMS deviation {:.1} % of peak",
                a.deviation * 100.0
            ),
            x_label: format!("x, aft ({})", u.l),
            y_label: format!("Cross-section area ({})", u.a),
            series: vec![
                series("Total (all components)", false, false, pair(&a.total)),
                series("Ideal body", false, true, pair(&a.ideal)),
                series("Fuselage alone", false, false, pair(&a.fuselage)),
            ],
            ..Default::default()
        });
    }
    // CG envelope.
    let st = &d.report.stability;
    if !d.report.cg_cases.is_empty() && st.mac > 0.0 {
        let pct = |x: f64| (x - st.x_mac_le) / st.mac * 100.0;
        let ms: Vec<f64> = d.report.cg_cases.iter().map(|c| c.mass * u.mass).collect();
        let (lo, hi) = (
            ms.iter().cloned().fold(f64::MAX, f64::min),
            ms.iter().cloned().fold(f64::MIN, f64::max),
        );
        let (lo, hi) = (lo * 0.95, hi * 1.05);
        out.push(Figure {
            caption: "Centre-of-gravity envelope: loading cases between the forward and aft limits (percent of the wing MAC)".into(),
            x_label: "CG position (% MAC)".into(),
            y_label: format!("Mass ({})", u.m),
            series: vec![
                series("Forward limit", false, true, vec![(pct(st.x_cg_fwd), lo), (pct(st.x_cg_fwd), hi)]),
                series("Aft limit", false, true, vec![(pct(st.x_cg_aft), lo), (pct(st.x_cg_aft), hi)]),
                series(
                    "Neutral point",
                    false,
                    true,
                    vec![(pct(st.x_np), lo), (pct(st.x_np), hi)],
                ),
                Series {
                    name: "Loading cases".into(),
                    pts: d.report.cg_cases.iter().map(|c| (c.pct_mac, c.mass * u.mass)).collect(),
                    marker: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
    }
    out
}
