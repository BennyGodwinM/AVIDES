//! Rotors from rotorcraft data: when `[oml.rotorcraft]` is present (a `acd_core::rotorcraft::VtolProject`)
//! the rotor counts, radii, roles and tilt range come from it instead of the class tables.
//!
//! * `lift` groups become fixed vertical-axis `RotorKind::Lift` rotors in rows beside the fuselage, ahead
//!   of the wing leading edge and behind the trailing edge (so no disc sits over the wing or the body),
//!   joined by a boom each side.
//! * `tilt` groups become `RotorKind::Tilting` rotors on tip nacelles: hover axis up, cruise axis forward,
//!   tilt axis along y through the pivot on the nacelle, tilt range from the conversion corridor
//!   (`rotorcraft_ext::tilt_corridor`).
//! * `cruise` groups become fixed forward propellers (pushers at the tail or on the wing trailing edge).
//!
//! Every lifting rotor has the radius `rotorcraft::size` returns; a cruise propeller is `CRUISE_RADIUS_RATIO`
//! of it (the rotorcraft data has no propeller diameter). Spacing and disk loading are checked and put in the
//! report notes. Clearances are gaps between the disc edges (m); negative is an overlap.

use crate::model::*;
use acd_core::rotorcraft::{self, RotorRole, VtolProject, VtolSolution};

/// Cruise propeller radius as a fraction of the lifting rotor radius.
pub const CRUISE_RADIUS_RATIO: f64 = 0.4;
/// Centre spacing of neighbouring discs in radii (5 % gap between tips).
const SPACING: f64 = 2.1;
/// Fuselage side to the nearest disc edge, in radii.
const FUS_GAP: f64 = 0.15;
const G: f64 = 9.80665;

/// Sizing result and tilt corridor of the rotorcraft data, computed once per design.
#[derive(Clone, Debug)]
pub struct RotorPlan {
    pub project: VtolProject,
    pub sol: VtolSolution,
    pub n_lift: u32,
    pub n_tilt: u32,
    pub n_cruise: u32,
    /// Tilt range `[min, max]` (deg from the hover axis) over the conversion corridor.
    pub tilt_range: [f64; 2],
    pub blades: u32,
    pub notes: Vec<String>,
}

impl RotorPlan {
    /// Size the rotorcraft project and find the tilt range. `Err` carries a message for the notes.
    pub fn new(p: &VtolProject) -> Result<RotorPlan, String> {
        let sol = rotorcraft::size(p).map_err(|e| format!("rotorcraft data: {e}"))?;
        let count = |r: RotorRole| {
            p.rotors
                .iter()
                .filter(|g| g.role == r)
                .map(|g| g.count)
                .sum::<u32>()
        };
        let (n_lift, n_tilt, n_cruise) = (
            count(RotorRole::Lift),
            count(RotorRole::Tilt),
            count(RotorRole::Cruise),
        );
        let mut notes = Vec::new();
        let mut tilt_range = [0.0, 90.0];
        if n_tilt > 0 {
            match acd_core::rotorcraft_ext::tilt_corridor(p, sol.gross_weight_n, 21) {
                Ok(c) => {
                    let lo = c
                        .rows
                        .iter()
                        .filter_map(|r| r.tilt_min_deg)
                        .fold(f64::NAN, f64::min);
                    let hi = c
                        .rows
                        .iter()
                        .filter_map(|r| r.tilt_max_deg)
                        .fold(f64::NAN, f64::max);
                    if lo.is_finite() && hi.is_finite() {
                        tilt_range = [lo, hi];
                    } else {
                        notes.push("Tilt corridor has no feasible tilt angle; the tilt range is set to 0 to 90 deg.".into());
                    }
                }
                Err(e) => notes.push(format!(
                    "Tilt corridor not available ({e}); the tilt range is set to 0 to 90 deg."
                )),
            }
        }
        Ok(RotorPlan {
            project: p.clone(),
            sol,
            n_lift,
            n_tilt,
            n_cruise,
            tilt_range,
            blades: 3,
            notes,
        })
    }
    pub fn radius(&self) -> f64 {
        self.sol.rotor_radius_m
    }
    pub fn cruise_radius(&self) -> f64 {
        CRUISE_RADIUS_RATIO * self.sol.rotor_radius_m
    }
}

/// What `place` builds. `cruise` is kept apart because the caller replaces the engine propellers with it.
#[derive(Default)]
pub struct Placed {
    pub lift_tilt: Vec<Rotor>,
    pub cruise: Vec<Rotor>,
    pub bodies: Vec<Body>,
    /// Engine centres for the mass model (tilt nacelles).
    pub engine_cgs: Vec<(f64, f64, f64)>,
}

fn nacelle(name: &str, y: f64, x0: f64, len: f64, d: f64, z: f64) -> Body {
    let n = 16;
    let sections = (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let f = if t < 0.12 {
                (1.0 - (1.0 - t / 0.12).powi(2)).sqrt()
            } else if t > 0.65 {
                1.0 - 0.45 * ((t - 0.65) / 0.35).powf(1.5)
            } else {
                1.0
            };
            BodySection {
                x: x0 + t * len,
                width: d * f.max(0.02),
                height: d * f.max(0.02),
                zc: z,
                n: 2.0,
            }
        })
        .collect();
    Body {
        name: name.into(),
        role: BodyRole::Nacelle,
        y,
        symmetric: false,
        sections,
    }
}

fn boom(name: &str, y: f64, xa: f64, xb: f64, r: f64, z: f64) -> Body {
    Body {
        name: name.into(),
        role: BodyRole::Boom,
        y,
        symmetric: false,
        sections: (0..=10)
            .map(|i| {
                let t = i as f64 / 10.0;
                let f = if t < 0.06 {
                    (t / 0.06).sqrt()
                } else if t > 0.9 {
                    1.0 - 0.7 * (t - 0.9) / 0.1
                } else {
                    1.0
                };
                BodySection {
                    x: xa + t * (xb - xa),
                    width: 0.28 * r.max(0.5) * f.max(0.05),
                    height: 0.22 * r.max(0.5) * f.max(0.05),
                    zc: z,
                    n: 2.0,
                }
            })
            .collect(),
    }
}

fn lift_rotor(tag: &str, hub: V3, radius: f64, blades: u32) -> Rotor {
    Rotor {
        name: format!("Lift rotor {tag}"),
        kind: RotorKind::Lift,
        hub,
        radius,
        blades,
        axis_hover: [0.0, 0.0, 1.0],
        axis_cruise: [0.0, 0.0, 1.0],
        tilt_deg: 0.0,
        pivot: None,
        tilt_axis: None,
        tilt_range_deg: None,
    }
}

fn side_name(sg: f64) -> &'static str {
    if sg > 0.0 {
        "R"
    } else {
        "L"
    }
}

/// Place the rotors on `wing` (the main wing, at its final position) beside a fuselage of half width
/// `fus_half` (the widest section) and length `fus_len`; `tail_z` is the fuselage axis height at the tail.
pub fn place(plan: &RotorPlan, wing: &Surface, fus_half: f64, fus_len: f64, tail_z: f64) -> Placed {
    let r = plan.radius();
    let semi = wing.semi_span();
    let at = |y: f64| {
        let y = y.abs().min(semi);
        let le = wing.root_le[0] + wing.x_le_at(y);
        let c = wing.chord_at(y);
        let z = wing.root_le[2] + wing.interp(y, |s| s.z);
        (le, c, z)
    };
    let mut out = Placed::default();
    let y_clear = fus_half + (1.0 + FUS_GAP) * r;
    let mut y_outer = 0.0f64;

    // Tilt rotors: nacelle at the tip, pivot on the nacelle axis near its nose.
    if plan.n_tilt > 0 {
        let y_tip = y_clear.max(semi * 0.98);
        let nz = 0.30 * r;
        let ln = 1.3 * r;
        let per = [plan.n_tilt.div_ceil(2), plan.n_tilt / 2];
        for (si, sg) in [1.0f64, -1.0].iter().enumerate() {
            let mut stagger = 0;
            for k in 0..per[si] {
                let mut y = y_tip - k as f64 * SPACING * r;
                let mut dx = 0.0;
                if y < y_clear {
                    y = y_clear;
                    stagger += 1;
                    dx = -(stagger as f64) * SPACING * r;
                }
                let (le, c, z) = at(y);
                let x_hub = le + 0.25 * c - 0.3 * nz + dx;
                let z_hub = z + 0.6 * nz;
                let two = plan.n_tilt == 2;
                let label = if two {
                    format!("({})", if *sg > 0.0 { "right" } else { "left" })
                } else {
                    format!("{}{}", side_name(*sg), k + 1)
                };
                out.bodies.push(nacelle(
                    &format!("Nacelle {label}"),
                    sg * y,
                    x_hub - 0.2 * nz,
                    ln,
                    nz,
                    z_hub,
                ));
                let hub = [x_hub - 0.2 * nz, sg * y, z_hub];
                out.lift_tilt.push(Rotor {
                    name: if two {
                        format!("Rotor {label}")
                    } else {
                        format!("Tilt rotor {label}")
                    },
                    kind: RotorKind::Tilting,
                    hub,
                    radius: r,
                    blades: plan.blades,
                    axis_hover: [0.0, 0.0, 1.0],
                    axis_cruise: [1.0, 0.0, 0.0],
                    tilt_deg: 90.0,
                    pivot: Some(hub),
                    tilt_axis: Some([0.0, 1.0, 0.0]),
                    tilt_range_deg: Some(plan.tilt_range),
                });
                out.engine_cgs.push((x_hub + 1.0 * nz, sg * y, z_hub));
                y_outer = y_outer.max(y);
            }
        }
    }

    // Lift rotors: rows ahead of the wing leading edge and behind the trailing edge.
    if plan.n_lift > 0 {
        let y_b = y_clear;
        let (le, c, z_w) = at(y_b);
        let te = le + c;
        let z_h = z_w + 0.15 * r + 0.11 * r.max(0.5);
        let per = [plan.n_lift.div_ceil(2), plan.n_lift / 2];
        for (si, sg) in [1.0f64, -1.0].iter().enumerate() {
            let m = per[si] as usize;
            if m == 0 {
                continue;
            }
            let n_front = m.div_ceil(2);
            // Nearest to the wing first; a rotor that would touch a disc already placed (a tilt rotor in
            // either configuration, or another lift rotor) moves away from the wing in 0.25 R steps.
            let mut xs: Vec<f64> = Vec::new();
            let order = (0..n_front)
                .map(|k| (-1.0f64, k))
                .chain((0..m - n_front).map(|k| (1.0, k)));
            for (dir, k) in order {
                let mut x = if dir < 0.0 {
                    le - 1.1 * r - k as f64 * SPACING * r
                } else {
                    te + 1.1 * r + k as f64 * SPACING * r
                };
                for _ in 0..400 {
                    let clear = out.lift_tilt.iter().all(|o| {
                        let g = |cruise: bool| {
                            let ax = if cruise && o.kind == RotorKind::Tilting {
                                o.axis_cruise
                            } else {
                                o.axis_hover
                            };
                            disc_gap([x, sg * y_b, z_h], [0.0, 0.0, 1.0], r, o.hub, ax, o.radius)
                        };
                        g(false) > 0.05 * r && g(true) > 0.05 * r
                    });
                    if clear {
                        break;
                    }
                    x += dir * 0.25 * r;
                }
                xs.push(x);
                out.lift_tilt.push(lift_rotor(
                    &format!("{}{}", side_name(*sg), xs.len()),
                    [x, sg * y_b, z_h],
                    r,
                    plan.blades,
                ));
            }
            xs.sort_by(|a, b| a.total_cmp(b));
            // Names run fore to aft.
            let first = out.lift_tilt.len() - m;
            out.lift_tilt[first..].sort_by(|a, b| a.hub[0].total_cmp(&b.hub[0]));
            for (k, rt) in out.lift_tilt[first..].iter_mut().enumerate() {
                rt.name = format!("Lift rotor {}{}", side_name(*sg), k + 1);
            }
            let (xa, xb) = (xs[0] - 0.4 * r, xs[xs.len() - 1] + 0.4 * r);
            out.bodies.push(boom(
                &format!("Boom ({})", if *sg > 0.0 { "right" } else { "left" }),
                sg * y_b,
                xa,
                xb,
                r,
                z_h - 0.35 * r.min(1.0).max(0.3),
            ));
        }
        y_outer = y_outer.max(y_b);
    }

    // Cruise propellers: an odd one at the tail, pairs on the wing trailing edge outboard of the lift rows.
    if plan.n_cruise > 0 {
        let rc = plan.cruise_radius();
        let pairs = plan.n_cruise / 2;
        if plan.n_cruise % 2 == 1 {
            out.cruise.push(Rotor {
                name: "Cruise propeller (tail)".into(),
                kind: RotorKind::Propeller,
                hub: [fus_len + 0.15 * rc, 0.0, tail_z],
                radius: rc,
                blades: plan.blades,
                axis_hover: [1.0, 0.0, 0.0],
                axis_cruise: [1.0, 0.0, 0.0],
                tilt_deg: 90.0,
                pivot: None,
                tilt_axis: None,
                tilt_range_deg: None,
            });
        }
        let y0 = (y_outer + r + (1.0 + FUS_GAP) * rc)
            .max(fus_half + (1.0 + FUS_GAP) * rc)
            .max(if plan.n_lift + plan.n_tilt == 0 {
                semi * 0.5
            } else {
                0.0
            });
        for j in 0..pairs {
            let y = y0 + j as f64 * SPACING * rc;
            let (le, c, z) = at(y);
            for sg in [1.0f64, -1.0] {
                out.cruise.push(Rotor {
                    name: format!("Cruise propeller {}{}", side_name(sg), j + 1),
                    kind: RotorKind::Propeller,
                    hub: [le + c + 0.2 * rc, sg * y, z],
                    radius: rc,
                    blades: plan.blades,
                    axis_hover: [1.0, 0.0, 0.0],
                    axis_cruise: [1.0, 0.0, 0.0],
                    tilt_deg: 90.0,
                    pivot: None,
                    tilt_axis: None,
                    tilt_range_deg: None,
                });
            }
        }
    }
    out
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// Points on the circle of a disc (centre `c`, unit normal `n`, radius `r`).
fn ring(c: V3, n: V3, r: f64, k: usize) -> Vec<V3> {
    let h = if n[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let u = cross(n, h);
    let u = [u[0] / norm(u), u[1] / norm(u), u[2] / norm(u)];
    let v = cross(n, u);
    (0..k)
        .map(|i| {
            let t = 2.0 * std::f64::consts::PI * i as f64 / k as f64;
            let (s, co) = t.sin_cos();
            [
                c[0] + r * (co * u[0] + s * v[0]),
                c[1] + r * (co * u[1] + s * v[1]),
                c[2] + r * (co * u[2] + s * v[2]),
            ]
        })
        .collect()
}

/// Depth by which `a`'s circle pierces the disc `b` (m, positive), or `None`.
fn pierce(ra: &[V3], cb: V3, nb: V3, rb: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for i in 0..ra.len() {
        let (p, q) = (ra[i], ra[(i + 1) % ra.len()]);
        let (dp, dq) = (dot(sub(p, cb), nb), dot(sub(q, cb), nb));
        if dp * dq <= 0.0 && (dp - dq).abs() > 1e-12 {
            let t = dp / (dp - dq);
            let x = [
                p[0] + t * (q[0] - p[0]),
                p[1] + t * (q[1] - p[1]),
                p[2] + t * (q[2] - p[2]),
            ];
            let d = norm(sub(x, cb));
            if d < rb {
                best = Some(best.map_or(rb - d, |b: f64| b.max(rb - d)));
            }
        }
    }
    best
}

/// Gap between the edges of two discs (m): negative when they intersect. Parallel discs in different
/// planes (stacked) do not collide; their gap is the plane separation.
pub fn disc_gap(ca: V3, na: V3, ra: f64, cb: V3, nb: V3, rb: f64) -> f64 {
    let x = cross(na, nb);
    let d = sub(cb, ca);
    if norm(x) < 1e-6 {
        let dn = dot(d, na).abs();
        let s = (norm(d).powi(2) - dn * dn).max(0.0).sqrt();
        if dn > 0.02 * (ra + rb) {
            return dn;
        }
        return s - ra - rb;
    }
    let (a, b) = (ring(ca, na, ra, 96), ring(cb, nb, rb, 96));
    let pa = pierce(&a, cb, nb, rb);
    let pb = pierce(&b, ca, na, ra);
    if let Some(depth) = pa.into_iter().chain(pb).reduce(f64::max) {
        return -depth;
    }
    let mut m = f64::INFINITY;
    for p in &a {
        for q in &b {
            m = m.min(norm(sub(*p, *q)));
        }
    }
    m
}

/// Closest pair of discs among `rotors` with the thrust axes at hover (`cruise = false`, tilting rotors up,
/// cruise propellers forward) or in cruise (tilting rotors forward). Returns `(gap, name a, name b)`.
pub fn min_rotor_gap(rotors: &[Rotor], cruise: bool) -> Option<(f64, String, String)> {
    let axis = |r: &Rotor| {
        if cruise && r.kind == RotorKind::Tilting {
            r.axis_cruise
        } else {
            r.axis_hover
        }
    };
    let mut best: Option<(f64, String, String)> = None;
    for i in 0..rotors.len() {
        for j in i + 1..rotors.len() {
            let (a, b) = (&rotors[i], &rotors[j]);
            let g = disc_gap(a.hub, axis(a), a.radius, b.hub, axis(b), b.radius);
            if best.as_ref().is_none_or(|x| g < x.0) {
                best = Some((g, a.name.clone(), b.name.clone()));
            }
        }
    }
    best
}

/// Smallest gap (m) between a lifting rotor's hover disc and the wing planform; `None` without such a rotor.
/// Negative: the disc is over the wing. Tilting rotors on the tip nacelles are not counted.
pub fn lift_wing_gap(rotors: &[Rotor], wing: &Surface) -> Option<f64> {
    let semi = wing.semi_span();
    let mut best: Option<f64> = None;
    for r in rotors.iter().filter(|r| r.kind == RotorKind::Lift) {
        let k = 40;
        for i in 0..=k {
            let y = r.hub[1] - r.radius + 2.0 * r.radius * i as f64 / k as f64;
            let w = (r.radius * r.radius - (y - r.hub[1]).powi(2))
                .max(0.0)
                .sqrt();
            let ya = y.abs();
            if ya > semi {
                continue;
            }
            let le = wing.root_le[0] + wing.x_le_at(ya);
            let te = le + wing.chord_at(ya);
            let g = (le - (r.hub[0] + w)).max((r.hub[0] - w) - te);
            best = Some(best.map_or(g, |b: f64| b.min(g)));
        }
    }
    best
}

/// Lateral gap (m) from the fuselage side to the nearest hover disc edge of a lift or tilt rotor.
pub fn fuselage_gap(rotors: &[Rotor], fus_half: f64) -> Option<f64> {
    rotors
        .iter()
        .filter(|r| matches!(r.kind, RotorKind::Lift | RotorKind::Tilting))
        .map(|r| r.hub[1].abs() - r.radius - fus_half)
        .reduce(f64::min)
}

/// Report notes: counts and roles, disk loading, tilt range, spacing, tip speed.
pub fn notes(
    plan: &RotorPlan,
    rotors: &[Rotor],
    wing: &Surface,
    fus_half: f64,
    w0_n: f64,
) -> Vec<String> {
    let mut n = plan.notes.clone();
    let r = plan.radius();
    let area: f64 = rotors
        .iter()
        .filter(|x| matches!(x.kind, RotorKind::Lift | RotorKind::Tilting))
        .map(|x| x.disk_area())
        .sum();
    n.push(format!(
        "Rotors from rotorcraft data `{}`: {} lift, {} tilt, {} cruise; lifting rotor radius {:.3} m (rotorcraft sizing), cruise propeller radius {:.3} m ({:.0} % of it).",
        plan.project.name,
        plan.n_lift,
        plan.n_tilt,
        plan.n_cruise,
        r,
        plan.cruise_radius(),
        CRUISE_RADIUS_RATIO * 100.0
    ));
    if area > 0.0 {
        let dl = plan.sol.gross_weight_n / area;
        let dl_oml = w0_n / area;
        n.push(format!(
            "Disk loading {:.0} N/m2 at the rotorcraft gross weight ({:.0} kg) over {:.2} m2 of lifting disk; rotorcraft input {:.0} N/m2; {:.0} N/m2 at the OML takeoff mass.",
            dl,
            plan.sol.gross_mass_kg,
            area,
            plan.project.disk_loading,
            dl_oml
        ));
        if (dl / plan.project.disk_loading - 1.0).abs() > 0.05 {
            n.push(format!(
                "CHECK: disk loading {:.0} N/m2 differs from the rotorcraft input {:.0} N/m2 by more than 5 %: the rotor count of the groups does not match the lifting disk area.",
                dl, plan.project.disk_loading
            ));
        }
        if (w0_n / plan.sol.gross_weight_n - 1.0).abs() > 0.10 {
            n.push(format!(
                "CHECK: the OML takeoff mass {:.0} kg and the rotorcraft gross mass {:.0} kg differ by more than 10 %: the rotors are sized for the rotorcraft mass.",
                w0_n / G,
                plan.sol.gross_mass_kg
            ));
        }
    }
    if plan.n_tilt > 0 {
        n.push(format!(
            "Tilt rotors on tip nacelles, pivot on the nacelle axis about the y axis; tilt range {:.1} to {:.1} deg from the hover axis (conversion corridor).",
            plan.tilt_range[0], plan.tilt_range[1]
        ));
    }
    let tip = plan
        .project
        .rotors
        .iter()
        .map(|g| format!("{} {:.0} m/s", g.name, g.tip_speed))
        .collect::<Vec<_>>()
        .join(", ");
    n.push(format!("Tip speeds: {tip}."));
    for (label, cruise) in [("hover", false), ("cruise", true)] {
        if let Some((g, a, b)) = min_rotor_gap(rotors, cruise) {
            let ok = g > 0.0;
            n.push(format!(
                "Rotor spacing in {label} configuration: closest pair {a} and {b}, tip gap {:.3} m ({:.2} R){}.",
                g,
                g / r,
                if ok { "" } else { "; CHECK: the discs overlap" }
            ));
        }
    }
    if let Some(g) = fuselage_gap(rotors, fus_half) {
        n.push(format!(
            "Rotor tip to fuselage side: {:.3} m ({:.2} R){}.",
            g,
            g / r,
            if g > 0.0 {
                ""
            } else {
                "; CHECK: the disc overlaps the fuselage"
            }
        ));
    }
    if let Some(g) = lift_wing_gap(rotors, wing) {
        n.push(format!(
            "Lift rotor disc to wing planform: {:.3} m ({:.2} R){}.",
            g,
            g / r,
            if g > 0.0 {
                ""
            } else {
                "; CHECK: a lift disc is over the wing"
            }
        ));
    }
    n
}
