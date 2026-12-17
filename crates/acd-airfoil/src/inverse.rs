//! Inverse design: find the section whose inviscid pressure distribution matches a target.
//!
//! Campbell (NASA TP-3260, 1992) designs airfoils by driving an Euler solver to a target
//! pressure distribution with the DISC surface-curvature update. This module keeps the idea
//! (the target is a pressure distribution on each surface at a given condition) and replaces the
//! machinery: the shape is a CST vector, the analysis is the incompressible panel method in
//! [`crate::panel`], and the shape is found by damped least squares (Levenberg-Marquardt, finite
//! difference Jacobian) on the pressure mismatch. It is therefore an *inverse by optimisation*,
//! not DISC, and it is incompressible and inviscid (no transonic or viscous targets).
//!
//! The target is `Cp(x/c)` on the upper and the lower surface, with the angle of attack either
//! given or fitted. A target that no section can produce (it does not close, or violates the
//! Kutta condition) is fitted as well as it can be; the residual says how well.
use crate::geometry::{Airfoil, Cst};
use crate::linalg::solve;
use crate::panel::PanelSolution;
use crate::{AirfoilError, Result};

/// Target `Cp` at chord stations on each surface.
#[derive(Clone, Debug)]
pub struct TargetCp {
    pub x_upper: Vec<f64>,
    pub cp_upper: Vec<f64>,
    pub x_lower: Vec<f64>,
    pub cp_lower: Vec<f64>,
}

impl TargetCp {
    /// Parse text with one `x, cp_upper, cp_lower` row per line (comma, semicolon, tab or space
    /// separated; lines starting with `#` and a header line are skipped). The same stations are
    /// used for both surfaces; leave a value empty or write `nan` to skip it on one surface.
    pub fn from_text(text: &str) -> Result<TargetCp> {
        let mut t = TargetCp {
            x_upper: vec![],
            cp_upper: vec![],
            x_lower: vec![],
            cp_lower: vec![],
        };
        for line in text.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = l
                .split([',', ';', '\t', ' '])
                .filter(|s| !s.is_empty())
                .collect();
            let num = |i: usize| -> Option<f64> { f.get(i).and_then(|s| s.parse::<f64>().ok()) };
            let Some(x) = num(0) else { continue }; // header
            if f.len() < 3 {
                return Err(AirfoilError::Parse(format!(
                    "`{l}`: expected x, cp_upper, cp_lower"
                )));
            }
            if let Some(c) = num(1).filter(|c| c.is_finite()) {
                t.x_upper.push(x);
                t.cp_upper.push(c);
            }
            if let Some(c) = num(2).filter(|c| c.is_finite()) {
                t.x_lower.push(x);
                t.cp_lower.push(c);
            }
        }
        t.check()?;
        Ok(t)
    }

    fn check(&self) -> Result<()> {
        if self.x_upper.len() < 6 || self.x_lower.len() < 6 {
            return Err(AirfoilError::Invalid(
                "the target needs at least 6 stations on each surface".into(),
            ));
        }
        for x in self.x_upper.iter().chain(&self.x_lower) {
            if !(0.0..=1.0).contains(x) {
                return Err(AirfoilError::Invalid(format!(
                    "target station x/c = {x} is outside 0 to 1"
                )));
            }
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.x_upper.len() + self.x_lower.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Clone, Debug)]
pub struct InverseSpec {
    pub target: TargetCp,
    /// Angle of attack of the target (deg); the starting value when `fit_alpha`.
    pub alpha_deg: f64,
    pub fit_alpha: bool,
    /// Bernstein order per surface.
    pub order: usize,
    /// NACA designation of the starting shape.
    pub start: String,
    /// Panel points per surface in the analysis (60 is plenty for a fit).
    pub panels: usize,
    pub max_iter: usize,
}

impl InverseSpec {
    pub fn new(target: TargetCp, alpha_deg: f64) -> Self {
        InverseSpec {
            target,
            alpha_deg,
            fit_alpha: false,
            order: 7,
            start: "0012".into(),
            panels: 60,
            max_iter: 60,
        }
    }
}

#[derive(Clone, Debug)]
pub struct InverseResult {
    pub cst: Cst,
    pub alpha_deg: f64,
    /// Root-mean-square `Cp` mismatch of the start and of the design.
    pub rms_start: f64,
    pub rms: f64,
    /// Largest `|Cp - target|` of the design.
    pub max_err: f64,
    pub iterations: usize,
    pub converged: bool,
    /// Design `Cp` at the target stations (upper, lower), for plotting against the target.
    pub cp_upper: Vec<f64>,
    pub cp_lower: Vec<f64>,
}

fn interp(pts: &[(f64, f64)], x: f64) -> f64 {
    if x <= pts[0].0 {
        return pts[0].1;
    }
    for w in pts.windows(2) {
        if x <= w[1].0 {
            let t = (x - w[0].0) / (w[1].0 - w[0].0).max(1e-12);
            return w[0].1 + t * (w[1].1 - w[0].1);
        }
    }
    pts[pts.len() - 1].1
}

/// Model `Cp` at the target stations: `(upper, lower)`.
pub fn model_cp(af: &Airfoil, alpha_deg: f64, target: &TargetCp) -> Result<(Vec<f64>, Vec<f64>)> {
    let sol = PanelSolution::solve(af)?;
    let (u, l) = sol.cp_surfaces(alpha_deg);
    if u.len() < 3 || l.len() < 3 {
        return Err(AirfoilError::Invalid("degenerate section".into()));
    }
    Ok((
        target.x_upper.iter().map(|&x| interp(&u, x)).collect(),
        target.x_lower.iter().map(|&x| interp(&l, x)).collect(),
    ))
}

fn residuals(x: &[f64], spec: &InverseSpec) -> Option<Vec<f64>> {
    let k = spec.order + 1;
    let cst = Cst::new(x[..k].to_vec(), x[k..2 * k].to_vec(), 0.0).ok()?;
    let alpha = if spec.fit_alpha {
        x[2 * k]
    } else {
        spec.alpha_deg
    };
    let af = cst.to_airfoil("inv", spec.panels).ok()?;
    let (u, l) = model_cp(&af, alpha, &spec.target).ok()?;
    let t = &spec.target;
    let r: Vec<f64> = u
        .iter()
        .zip(&t.cp_upper)
        .chain(l.iter().zip(&t.cp_lower))
        .map(|(a, b)| a - b)
        .collect();
    r.iter().all(|v| v.is_finite()).then_some(r)
}

fn cost(r: &[f64]) -> f64 {
    r.iter().map(|v| v * v).sum()
}

/// Run the inverse design.
pub fn design_inverse(spec: &InverseSpec) -> Result<InverseResult> {
    spec.target.check()?;
    if !(2..=11).contains(&(spec.order + 1)) {
        return Err(AirfoilError::Invalid("use order 1 to 10".into()));
    }
    let af0 = crate::geometry::naca(&spec.start, 80, true)?;
    let c0 = Cst::fit(&af0, spec.order)?;
    let k = spec.order + 1;
    let mut x: Vec<f64> = c0.upper.clone();
    x.extend(&c0.lower);
    if spec.fit_alpha {
        x.push(spec.alpha_deg);
    }
    let n = x.len();
    let nr = spec.target.len() as f64;
    let mut r = residuals(&x, spec).ok_or_else(|| {
        AirfoilError::Invalid("the starting section could not be analysed".into())
    })?;
    let rms_start = (cost(&r) / nr).sqrt();
    let mut c = cost(&r);
    let mut lambda = 1e-3;
    let mut iterations = 0;
    let mut converged = false;
    for _ in 0..spec.max_iter {
        iterations += 1;
        // finite-difference Jacobian
        let mut jac: Vec<Vec<f64>> = vec![];
        for i in 0..n {
            let h = 1e-6 * x[i].abs().max(0.1);
            let mut xp = x.clone();
            xp[i] += h;
            let rp = residuals(&xp, spec)
                .ok_or_else(|| AirfoilError::Invalid("analysis failed in the Jacobian".into()))?;
            jac.push(r.iter().zip(&rp).map(|(a, b)| (b - a) / h).collect());
        }
        let mut jtj = vec![vec![0.0; n]; n];
        let mut jtr = vec![0.0; n];
        for i in 0..n {
            for j in 0..n {
                jtj[i][j] = jac[i].iter().zip(&jac[j]).map(|(a, b)| a * b).sum();
            }
            jtr[i] = jac[i].iter().zip(&r).map(|(a, b)| a * b).sum();
        }
        let mut stepped = false;
        for _ in 0..12 {
            let mut m = jtj.clone();
            for (i, row) in m.iter_mut().enumerate() {
                row[i] += lambda * (jtj[i][i] + 1e-9);
            }
            let rhs: Vec<f64> = jtr.iter().map(|v| -v).collect();
            let Some(dx) = solve(m, rhs) else {
                lambda *= 10.0;
                continue;
            };
            let xn: Vec<f64> = x.iter().zip(&dx).map(|(a, b)| a + b).collect();
            if let Some(rn) = residuals(&xn, spec) {
                let cn = cost(&rn);
                if cn < c {
                    let gain = (c - cn) / c.max(1e-300);
                    x = xn;
                    r = rn;
                    c = cn;
                    lambda = (lambda * 0.3).max(1e-9);
                    stepped = true;
                    if gain < 1e-9 {
                        converged = true;
                    }
                    break;
                }
            }
            lambda *= 5.0;
        }
        if !stepped {
            converged = true; // no step lowers the mismatch: a (local) minimum
        }
        if converged {
            break;
        }
    }
    let cst = Cst::new(x[..k].to_vec(), x[k..2 * k].to_vec(), 0.0)?;
    let alpha_deg = if spec.fit_alpha {
        x[2 * k]
    } else {
        spec.alpha_deg
    };
    let af = cst.to_airfoil("inverse", 100)?;
    let (cp_upper, cp_lower) = model_cp(&af, alpha_deg, &spec.target)?;
    let t = &spec.target;
    let errs: Vec<f64> = cp_upper
        .iter()
        .zip(&t.cp_upper)
        .chain(cp_lower.iter().zip(&t.cp_lower))
        .map(|(a, b)| (a - b).abs())
        .collect();
    Ok(InverseResult {
        cst,
        alpha_deg,
        rms_start,
        rms: (cost(&r) / nr).sqrt(),
        max_err: errs.iter().cloned().fold(0.0, f64::max),
        iterations,
        converged,
        cp_upper,
        cp_lower,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exact incompressible flow past a Joukowski airfoil (conformal map z = zeta + c^2/zeta of
    /// the flow past a circle through zeta = c, with the Kutta condition at z = 2c). Returns the
    /// outline in Selig order (chord 1, leading edge at the origin) and a function giving the
    /// exact surface `Cp` for each outline point at `alpha_deg`. No tabulated values are used:
    /// the numbers follow from the map.
    #[allow(clippy::type_complexity)]
    pub(crate) fn joukowski(
        n: usize,
        alpha_deg: f64,
    ) -> (Airfoil, Vec<(f64, f64)>, Vec<(f64, f64)>) {
        let (c, z0) = (1.0_f64, (-0.1_f64, 0.08_f64));
        let a = ((c - z0.0).powi(2) + z0.1.powi(2)).sqrt();
        let al = alpha_deg.to_radians();
        let cmul = |p: (f64, f64), q: (f64, f64)| (p.0 * q.0 - p.1 * q.1, p.0 * q.1 + p.1 * q.0);
        let cinv = |p: (f64, f64)| {
            let d = p.0 * p.0 + p.1 * p.1;
            (p.0 / d, -p.1 / d)
        };
        let e_m = (al.cos(), -al.sin()); // e^{-i alpha}
        let e_p = (al.cos(), al.sin());
        // dw/dzeta = e^{-ia} - a^2 e^{ia}/(zeta-z0)^2 + i G/(2 pi (zeta - z0)); the last term's
        // coefficient K = iG/(2pi) is fixed by dw/dzeta(c) = 0.
        let dw0 = |zeta: (f64, f64)| {
            let d = (zeta.0 - z0.0, zeta.1 - z0.1);
            let d2 = cinv(cmul(d, d));
            let t = cmul((a * a * e_p.0, a * a * e_p.1), d2);
            (e_m.0 - t.0, e_m.1 - t.1)
        };
        let dc = (c - z0.0, -z0.1);
        let w = dw0((c, 0.0));
        let kk = {
            let m = cmul(dc, w);
            (-m.0, -m.1)
        };
        // surface points: theta from 0 (trailing edge) round the circle; Selig order runs over the
        // upper surface from the trailing edge, so theta increases counter-clockwise (upper first).
        let mut pts: Vec<(f64, f64, f64)> = vec![]; // (x, y, cp)
        for i in 0..n {
            let th = 2.0 * std::f64::consts::PI * (i as f64 + 0.5) / n as f64;
            let zeta = (z0.0 + a * th.cos(), z0.1 + a * th.sin());
            let zc = cinv(zeta);
            let z = (zeta.0 + c * c * zc.0, zeta.1 + c * c * zc.1);
            let dz = {
                let t = cmul(zc, zc);
                (1.0 - c * c * t.0, -c * c * t.1)
            };
            let d = (zeta.0 - z0.0, zeta.1 - z0.1);
            let dd = cmul(kk, cinv(d));
            let dw = dw0(zeta);
            let w = (dw.0 + dd.0, dw.1 + dd.1);
            let v2 = (w.0 * w.0 + w.1 * w.1) / (dz.0 * dz.0 + dz.1 * dz.1);
            pts.push((z.0, z.1, 1.0 - v2));
        }
        let xmin = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let xmax = pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        let ch = xmax - xmin;
        let pts: Vec<(f64, f64, f64)> = pts
            .iter()
            .map(|p| ((p.0 - xmin) / ch, p.1 / ch, p.2))
            .collect();
        // upper surface = larger y at the same x; split at the leading edge
        let le = (0..n)
            .min_by(|&i, &j| pts[i].0.partial_cmp(&pts[j].0).unwrap())
            .unwrap();
        let mut up: Vec<(f64, f64, f64)> = vec![];
        let mut lo: Vec<(f64, f64, f64)> = vec![];
        for k in 0..n {
            let p = pts[(le + k) % n];
            // walking counter-clockwise from the nose goes along the lower surface first
            if k < n / 2 {
                lo.push(p);
            } else {
                up.push(p);
            }
        }
        // make sure `up` really is the upper one
        let ymean = |v: &Vec<(f64, f64, f64)>| v.iter().map(|p| p.1).sum::<f64>() / v.len() as f64;
        if ymean(&up) < ymean(&lo) {
            std::mem::swap(&mut up, &mut lo);
        }
        up.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        lo.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        // The exact section has a zero-angle cusp; panels shrink to nothing there, so the outline
        // stops at 0.99 chord and the last panel closes the small gap.
        let mut x: Vec<f64> = up
            .iter()
            .rev()
            .filter(|p| p.0 < 0.99)
            .map(|p| p.0)
            .collect();
        let mut y: Vec<f64> = up
            .iter()
            .rev()
            .filter(|p| p.0 < 0.99)
            .map(|p| p.1)
            .collect();
        x.extend(lo.iter().filter(|p| p.0 < 0.99).map(|p| p.0));
        y.extend(lo.iter().filter(|p| p.0 < 0.99).map(|p| p.1));
        let af = Airfoil {
            name: "joukowski".into(),
            x,
            y,
        };
        (
            af,
            up.iter().map(|p| (p.0, p.2)).collect(),
            lo.iter().map(|p| (p.0, p.2)).collect(),
        )
    }

    fn stations() -> Vec<f64> {
        crate::geometry::cosine_stations(40)
            .into_iter()
            .filter(|&x| (0.01..=0.95).contains(&x))
            .collect()
    }

    fn exact_target(alpha: f64) -> (TargetCp, Airfoil) {
        let (af, up, lo) = joukowski(1600, alpha);
        let xs = stations();
        let t = TargetCp {
            x_upper: xs.clone(),
            cp_upper: xs.iter().map(|&x| interp(&up, x)).collect(),
            x_lower: xs.clone(),
            cp_lower: xs.iter().map(|&x| interp(&lo, x)).collect(),
        };
        (t, af)
    }

    #[test]
    fn panel_method_matches_the_exact_joukowski_flow() {
        let (t, _) = exact_target(2.0);
        // Panel analysis of the exact outline. The exact section has a zero-angle cusp at the
        // trailing edge, which a panel outline can only approximate (it is cut at 0.99 chord), so
        // a small, nearly uniform offset (about 0.03 in Cp) from the changed circulation is
        // expected; the bound allows for it.
        let (af, _, _) = joukowski(240, 2.0);
        let (u, l) = model_cp(&af, 2.0, &t).unwrap();
        let rms = |a: &[f64], b: &[f64]| {
            (a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f64>() / a.len() as f64).sqrt()
        };
        let (eu, el) = (rms(&u, &t.cp_upper), rms(&l, &t.cp_lower));
        eprintln!("panel vs exact Joukowski Cp rms: upper {eu:.4}, lower {el:.4}");
        assert!(eu < 0.06 && el < 0.06, "{eu} {el}");
    }

    #[test]
    fn inverse_recovers_the_joukowski_section() {
        let (t, af) = exact_target(2.0);
        let spec = InverseSpec::new(t, 2.0);
        let r = design_inverse(&spec).unwrap();
        eprintln!(
            "rms {:.4} -> {:.4}, max {:.4}, {} iterations, converged {}",
            r.rms_start, r.rms, r.max_err, r.iterations, r.converged
        );
        assert!(r.rms < 0.5 * r.rms_start);
        // geometry: compare surface heights of the recovered CST with the exact outline
        let mut worst: f64 = 0.0;
        for x in [0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9] {
            worst = worst.max((r.cst.y_upper(x) - af.surface_y(x, true)).abs());
            worst = worst.max((r.cst.y_lower(x) - af.surface_y(x, false)).abs());
        }
        eprintln!("worst surface height error {worst:.4} chord");
        assert!(worst < 0.01, "{worst}");
    }

    #[test]
    fn inverse_fits_the_angle_of_attack() {
        let (t, _) = exact_target(3.0);
        let mut spec = InverseSpec::new(t, 0.5);
        spec.fit_alpha = true;
        let r = design_inverse(&spec).unwrap();
        eprintln!("fitted alpha {:.3} (true 3.0)", r.alpha_deg);
        assert!((r.alpha_deg - 3.0).abs() < 0.5, "{}", r.alpha_deg);
    }

    #[test]
    fn target_text_parses_and_rejects() {
        let txt = "x,cp_upper,cp_lower\n0.01,-1.0,0.5\n0.05,-0.8,0.3\n0.1,-0.7,0.2\n0.2,-0.5,0.1\n0.3,-0.4,0.0\n0.5,-0.3,-0.1\n";
        let t = TargetCp::from_text(txt).unwrap();
        assert_eq!((t.x_upper.len(), t.x_lower.len()), (6, 6));
        assert!(TargetCp::from_text("0.1,1\n").is_err());
        assert!(TargetCp::from_text("0.1,1,2\n").is_err()); // too few
        let bad = "1.5,0,0\n0.1,0,0\n0.2,0,0\n0.3,0,0\n0.4,0,0\n0.5,0,0\n";
        assert!(TargetCp::from_text(bad).is_err());
    }
}
