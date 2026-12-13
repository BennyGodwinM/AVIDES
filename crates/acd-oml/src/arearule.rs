//! Cross-sectional area distribution and area-rule waisting (Whitcomb; Sears-Haack ideal).
//!
//! `A(x)` is the area cut by a plane normal to x: fuselage and nacelles from their sections, wing
//! and tail from the airfoil thickness outside the fuselage. The Sears-Haack body of the same
//! length and volume has the least wave drag, `D/q = 128 V^2 / (pi L^4)`. Waisting scales the
//! fuselage sections where the total area exceeds the ideal, never below 80 % of the section.

use crate::airfoil::half_thickness;
use crate::model::*;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct AreaRuleResult {
    pub x: Vec<f64>,
    pub total: Vec<f64>,
    pub ideal: Vec<f64>,
    pub fuselage: Vec<f64>,
    pub volume: f64,
    pub length: f64,
    /// Wave drag area `D/q` of the ideal body, m2, and as a coefficient on the wing area.
    pub ideal_cdw: f64,
    /// RMS deviation of the area from the ideal, as a fraction of the peak area.
    pub deviation: f64,
    pub applied: bool,
    pub waist_min_scale: f64,
}

fn surface_area_at(s: &Surface, x: f64, fus: &Body) -> f64 {
    if s.vertical || s.role == SurfaceRole::VTail {
        // Vertical fins: thickness times height (one fin) - small, counted as is.
        let mut a = 0.0;
        let n = 30;
        let h = s.semi_span();
        for i in 0..n {
            let y = (i as f64 + 0.5) / n as f64 * h;
            let c = s.chord_at(y);
            let xl = s.root_le[0] + s.x_le_at(y);
            let xi = (x - xl) / c;
            if (0.0..=1.0).contains(&xi) {
                a += 2.0 * half_thickness(xi, s.interp(y, |q| q.tc)) * c * h / n as f64;
            }
        }
        return if s.role == SurfaceRole::VTail {
            2.0 * a * s.cant_deg.to_radians().cos().abs().max(0.5)
        } else {
            a
        };
    }
    let semi = s.semi_span();
    let n = 60;
    let mut a = 0.0;
    for i in 0..n {
        let y = (i as f64 + 0.5) / n as f64 * semi;
        let c = s.chord_at(y);
        let xl = s.root_le[0] + s.x_le_at(y);
        let xi = (x - xl) / c;
        if !(0.0..=1.0).contains(&xi) {
            continue;
        }
        if y < fus.at(x).width / 2.0 && s.root_le[1].abs() < 1e-9 {
            continue; // inside the fuselage
        }
        a += 2.0 * half_thickness(xi, s.interp(y, |q| q.tc)) * c * semi / n as f64;
    }
    2.0 * a
}

fn distribution(af: &Airframe, n: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>, f64) {
    let fus = af.fuselage().unwrap();
    let (x0, x1) = (
        af.bodies
            .iter()
            .flat_map(|b| b.sections.first().map(|s| s.x))
            .fold(f64::MAX, f64::min),
        af.bodies
            .iter()
            .flat_map(|b| b.sections.last().map(|s| s.x))
            .fold(f64::MIN, f64::max),
    );
    let l = x1 - x0;
    let mut xs = Vec::new();
    let mut tot = Vec::new();
    let mut fa = Vec::new();
    for i in 0..n {
        let x = x0 + (i as f64 + 0.5) / n as f64 * l;
        let f = fus.area_at(x);
        let mut a = f;
        for b in af.bodies.iter().filter(|b| b.role != BodyRole::Fuselage) {
            let k = if b.symmetric { 2.0 } else { 1.0 };
            a += k * b.area_at(x);
        }
        for s in &af.surfaces {
            a += surface_area_at(s, x, fus);
        }
        xs.push(x);
        tot.push(a);
        fa.push(f);
    }
    (xs, tot, fa, l)
}

fn sears_haack(xs: &[f64], x0: f64, l: f64, vol: f64) -> Vec<f64> {
    xs.iter()
        .map(|&x| {
            let t = ((x - x0) / l).clamp(0.0, 1.0);
            16.0 * vol / (3.0 * std::f64::consts::PI * l) * (4.0 * t * (1.0 - t)).powf(1.5)
        })
        .collect()
}

fn summary(
    xs: Vec<f64>,
    tot: Vec<f64>,
    fa: Vec<f64>,
    l: f64,
    sref: f64,
    applied: bool,
    wmin: f64,
) -> AreaRuleResult {
    let dx = l / xs.len() as f64;
    let vol: f64 = tot.iter().sum::<f64>() * dx;
    let x0 = xs[0] - 0.5 * dx;
    let ideal = sears_haack(&xs, x0, l, vol);
    let peak = tot.iter().cloned().fold(0.0, f64::max).max(1e-9);
    let dev = (tot
        .iter()
        .zip(&ideal)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        / tot.len() as f64)
        .sqrt()
        / peak;
    AreaRuleResult {
        x: xs,
        total: tot,
        ideal,
        fuselage: fa,
        volume: vol,
        length: l,
        ideal_cdw: 128.0 * vol * vol / (std::f64::consts::PI * l.powi(4)) / sref,
        deviation: dev,
        applied,
        waist_min_scale: wmin,
    }
}

pub fn analyze(af: &Airframe, sref: f64) -> AreaRuleResult {
    let (xs, tot, fa, l) = distribution(af, 200);
    summary(xs, tot, fa, l, sref, false, 1.0)
}

/// Waist the fuselage where the total area exceeds the Sears-Haack ideal of the same volume.
pub fn apply(af: &mut Airframe, sref: f64) -> AreaRuleResult {
    let (xs, tot, fa, l) = distribution(af, 200);
    let dx = l / xs.len() as f64;
    let vol: f64 = tot.iter().sum::<f64>() * dx;
    let x0 = xs[0] - 0.5 * dx;
    let ideal = sears_haack(&xs, x0, l, vol);
    // Scale per station so the total follows the ideal where it is too large; smooth the result.
    let mut sc: Vec<f64> = (0..xs.len())
        .map(|i| {
            let other = tot[i] - fa[i];
            if fa[i] <= 1e-9 {
                1.0
            } else {
                ((ideal[i] - other) / fa[i]).clamp(0.8, 1.0)
            }
        })
        .collect();
    for _ in 0..6 {
        let c = sc.clone();
        for i in 1..sc.len() - 1 {
            sc[i] = (0.25 * c[i - 1] + 0.5 * c[i] + 0.25 * c[i + 1]).min(1.0);
        }
    }
    let wmin = sc.iter().cloned().fold(1.0, f64::min);
    if wmin < 0.995 {
        let fus_idx = af
            .bodies
            .iter()
            .position(|b| b.role == BodyRole::Fuselage)
            .unwrap();
        let body = &mut af.bodies[fus_idx];
        for s in body.sections.iter_mut() {
            let t = ((s.x - xs[0]) / (l)).clamp(0.0, 1.0);
            let i = ((t * xs.len() as f64) as usize).min(xs.len() - 1);
            let k = sc[i].sqrt(); // area scale -> linear scale on width and height
            s.width *= k;
            s.height *= k;
        }
    }
    let (xs2, tot2, fa2, l2) = distribution(af, 200);
    let mut r = summary(xs2, tot2, fa2, l2, sref, wmin < 0.995, wmin);
    r.waist_min_scale = wmin;
    r
}
