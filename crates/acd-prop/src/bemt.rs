//! Blade-element-momentum analysis.
//!
//! Each radial element solves the single-variable inflow-angle residual of Ning (2014, "A simple
//! solution method for the blade element momentum equations with guaranteed convergence"), with
//! Prandtl tip and hub loss and Du-Selig rotational augmentation. Axial and swirl induction follow from momentum with the loss factor
//! `F`; loads come from the blade element with the section polar at the local Reynolds and Mach
//! number. The method also handles zero airspeed (static thrust).
use crate::blade::Propeller;
use crate::{PropError, Result};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Operating condition. `rho`, `sound_speed` and `mu` come from the atmosphere.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Condition {
    pub rho: f64,
    pub sound_speed: f64,
    /// Dynamic viscosity (Pa s).
    pub mu: f64,
    /// True airspeed along the axis (m/s).
    pub v: f64,
    pub rpm: f64,
}

impl Condition {
    /// ISA conditions at geometric altitude `h` (m) with `delta_isa` kelvin offset.
    pub fn isa(h: f64, delta_isa: f64, v: f64, rpm: f64) -> Condition {
        let a = acd_core::atmosphere::isa_offset(h, delta_isa);
        // Sutherland's law.
        let t = a.temperature;
        let mu = 1.458e-6 * t.powf(1.5) / (t + 110.4);
        Condition {
            rho: a.density,
            sound_speed: a.sound_speed,
            mu,
            v,
            rpm,
        }
    }

    pub fn omega(&self) -> f64 {
        self.rpm * PI / 30.0
    }
}

/// Result of one radial element.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Element {
    pub r: f64,
    pub dr: f64,
    pub chord: f64,
    pub t_c: f64,
    /// Inflow angle (rad), angle of attack (rad).
    pub phi: f64,
    pub alpha: f64,
    pub cl: f64,
    pub cd: f64,
    /// Axial and swirl induction factors.
    pub a: f64,
    pub a_prime: f64,
    /// Resultant velocity at the blade element (m/s).
    pub w: f64,
    pub mach: f64,
    pub reynolds: f64,
    /// Whole-propeller thrust and torque per unit radius (N/m, N m/m).
    pub dt_dr: f64,
    pub dq_dr: f64,
    pub tip_loss: f64,
    pub converged: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Performance {
    pub thrust: f64,
    pub torque: f64,
    pub power: f64,
    pub j: f64,
    pub ct: f64,
    pub cp: f64,
    pub cq: f64,
    pub eta: f64,
    /// Static figure of merit (momentum-ideal power over actual power); meaningful near J = 0.
    pub figure_of_merit: f64,
    pub tip_mach: f64,
    pub helical_tip_mach: f64,
    pub converged: bool,
    pub elements: Vec<Element>,
}

/// Prandtl tip and hub loss factor.
fn prandtl(b: f64, r: f64, rt: f64, rh: f64, phi: f64) -> f64 {
    let s = phi.sin().abs().max(1e-6);
    let ft = b / 2.0 * (rt - r) / (r * s);
    let mut f = 2.0 / PI * (-ft).exp().clamp(0.0, 1.0).acos();
    if rh > 0.0 {
        let fh = b / 2.0 * (r - rh) / (rh * s);
        f *= 2.0 / PI * (-fh).exp().clamp(0.0, 1.0).acos();
    }
    f.max(1e-3)
}

struct Inputs<'a> {
    prop: &'a Propeller,
    cond: &'a Condition,
    omega: f64,
}

#[allow(clippy::too_many_arguments)]
fn element(inp: &Inputs, r: f64, dr: f64, chord: f64, beta: f64, tc: f64) -> Element {
    let b = inp.prop.blade.n_blades as f64;
    let (rt, rh) = (inp.prop.blade.radius, inp.prop.blade.hub_radius);
    let c = inp.cond;
    let omr = inp.omega * r;
    let sigma = b * chord / (2.0 * PI * r);
    let mut w_est = (c.v * c.v + omr * omr).sqrt();

    // Outer loop only updates Reynolds and Mach from the current resultant velocity.
    let mut out = None;
    for _ in 0..4 {
        let re = c.rho * w_est * chord / c.mu;
        let mach = w_est / c.sound_speed;
        let resid = |phi: f64| -> (f64, f64, f64, f64, f64, f64, f64) {
            let alpha = beta - phi;
            let (mut cl, mut cd) = inp.prop.polar.eval(alpha, re, mach);
            let (a0, al0) = inp.prop.polar.linear_lift();
            let cl_inv = a0 * (alpha - al0);
            // Rotational augmentation (Du and Selig, 1998): spanwise flow delays stall near the root
            // and lowers drag. f_L and f_D depend on c/r, R/r and Lambda = Omega R / sqrt(V^2 + (Omega R)^2).
            let lam = inp.omega * rt / (c.v * c.v + (inp.omega * rt).powi(2)).sqrt();
            let cr = (chord / r).max(1e-6);
            let fac = |p: f64| {
                let x = cr.powf(p);
                ((1.6 * cr / 0.1267) * (1.0 - x) / (1.0 + x) - 1.0) / (2.0 * PI)
            };
            // Exponents d R / (Lambda r) for lift and d R / (2 Lambda r) for drag, d = 1.
            let aug = inp.prop.rotational_augmentation;
            let fl = if aug {
                fac(rt / (lam * r)).max(0.0)
            } else {
                0.0
            };
            let fd = if aug {
                fac(rt / (lam * r) / 2.0).max(0.0)
            } else {
                0.0
            };
            if cl_inv > cl && cl_inv > 0.0 {
                cl += fl * (cl_inv - cl);
            }
            cd -= fd * (cd - inp.prop.polar.cd_min()).max(0.0);
            let (sp, cp) = (phi.sin(), phi.cos());
            let f = prandtl(b, r, rt, rh, phi);
            let cn = cl * cp - cd * sp;
            let ct = cl * sp + cd * cp;
            let k = sigma * cn / (4.0 * f * sp * sp);
            let kp = sigma * ct / (4.0 * f * sp * cp);
            let a_p = kp / (1.0 + kp);
            let res = sp * omr * (1.0 - a_p) * (1.0 - k) - cp * c.v;
            (res, cl, cd, k, a_p, alpha, f)
        };
        // Scan for a sign change over (0, pi/2), then bisect.
        let n = 90;
        let (lo_lim, hi_lim) = (1e-5, PI / 2.0 - 1e-5);
        let mut prev_phi = lo_lim;
        let mut prev = resid(prev_phi).0;
        let mut root = None;
        let mut best = (prev.abs(), prev_phi);
        for i in 1..=n {
            let phi = lo_lim + (hi_lim - lo_lim) * i as f64 / n as f64;
            let v = resid(phi).0;
            if v.abs() < best.0 {
                best = (v.abs(), phi);
            }
            if prev.is_finite() && v.is_finite() && prev * v <= 0.0 {
                // First (smallest-phi) root: the physical branch. Larger roots are poles of the
                // swirl term where the loading has already reversed.
                if root.is_none() {
                    root = Some((prev_phi, phi, prev));
                }
            }
            prev_phi = phi;
            prev = v;
        }
        let (phi, ok) = match root {
            Some((mut l, mut h, fl)) => {
                let mut fl = fl;
                for _ in 0..60 {
                    let m = 0.5 * (l + h);
                    let fm = resid(m).0;
                    if fl * fm <= 0.0 {
                        h = m
                    } else {
                        l = m;
                        fl = fm
                    }
                }
                (0.5 * (l + h), true)
            }
            None => (best.1, false),
        };
        let (_, cl, cd, k, a_p, alpha, f) = resid(phi);
        let a = if (1.0 - k).abs() > 1e-9 {
            k / (1.0 - k)
        } else {
            1e6
        };
        let vt = omr * (1.0 - a_p);
        let w = vt / phi.cos();
        let cn = cl * phi.cos() - cd * phi.sin();
        let ctn = cl * phi.sin() + cd * phi.cos();
        let q = 0.5 * c.rho * w * w * b * chord;
        out = Some(Element {
            r,
            dr,
            chord,
            t_c: tc,
            phi,
            alpha,
            cl,
            cd,
            a,
            a_prime: a_p,
            w,
            mach: w / c.sound_speed,
            reynolds: c.rho * w * chord / c.mu,
            dt_dr: q * cn,
            dq_dr: q * ctn * r,
            tip_loss: f,
            converged: ok,
        });
        if (w - w_est).abs() < 1e-3 * w_est.max(1.0) {
            break;
        }
        w_est = w.clamp(1e-3, 3.0 * (c.v * c.v + omr * omr).sqrt() + 1.0);
    }
    out.unwrap()
}

/// Analyse the propeller at one operating condition with `n_el` radial elements (cosine-free,
/// midpoint rule). 40 elements give converged integrals for ordinary blades.
pub fn solve_n(prop: &Propeller, cond: &Condition, n_el: usize) -> Result<Performance> {
    prop.validate()?;
    if cond.rpm <= 0.0 || cond.rho <= 0.0 {
        return Err(PropError::Invalid("rpm and density must be > 0".into()));
    }
    let blade = &prop.blade;
    let omega = cond.omega();
    let inp = Inputs { prop, cond, omega };
    let rt = blade.radius;
    let r0 = blade.hub_radius.max(blade.stations[0].r).max(0.02 * rt);
    let dr = (rt - r0) / n_el as f64;
    let mut elements = Vec::with_capacity(n_el);
    for i in 0..n_el {
        let r = r0 + (i as f64 + 0.5) * dr;
        let (c, beta_deg, tc) = blade.at(r);
        elements.push(element(
            &inp,
            r,
            dr,
            c,
            (beta_deg + prop.pitch_offset_deg).to_radians(),
            tc,
        ));
    }
    let thrust: f64 = elements.iter().map(|e| e.dt_dr * e.dr).sum();
    let torque: f64 = elements.iter().map(|e| e.dq_dr * e.dr).sum();
    let power = torque * omega;
    let n = cond.rpm / 60.0;
    let d = 2.0 * rt;
    let j = cond.v / (n * d);
    let ct = thrust / (cond.rho * n * n * d.powi(4));
    let cp = power / (cond.rho * n.powi(3) * d.powi(5));
    let cq = torque / (cond.rho * n * n * d.powi(5));
    let eta = if cp > 1e-12 && thrust > 0.0 {
        (j * ct / cp).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fom = if power > 0.0 && thrust > 0.0 {
        (thrust * (thrust / (2.0 * cond.rho * blade.disc_area())).sqrt() / power).clamp(0.0, 1.5)
    } else {
        0.0
    };
    let tip = omega * rt / cond.sound_speed;
    Ok(Performance {
        thrust,
        torque,
        power,
        j,
        ct,
        cp,
        cq,
        eta,
        figure_of_merit: fom,
        tip_mach: tip,
        helical_tip_mach: ((omega * rt).powi(2) + cond.v.powi(2)).sqrt() / cond.sound_speed,
        converged: elements.iter().all(|e| e.converged),
        elements,
    })
}

/// [`solve_n`] with 40 elements.
pub fn solve(prop: &Propeller, cond: &Condition) -> Result<Performance> {
    solve_n(prop, cond, 40)
}
