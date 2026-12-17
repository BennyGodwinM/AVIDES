//! Adkins-Liebeck minimum-induced-loss propeller design.
//!
//! Reference: Adkins and Liebeck, "Design of Optimum Propellers", J. Propulsion and Power 10(5),
//! 1994. For a displacement-velocity ratio `zeta` the optimum (Betz) loading gives the inflow
//! angle, the circulation and so the chord and twist at each station for a chosen section lift
//! coefficient. `zeta` is then solved so that the blade-element-momentum analysis of the finished
//! blade delivers the target thrust or power exactly (so the result does not depend on the closed
//! form thrust and power integrals of the paper).
use crate::bemt::{solve_n, Condition, Performance};
use crate::blade::{Blade, Propeller, Station};
use crate::polar::Polar;
use crate::{PropError, Result};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// Total propeller thrust, N.
    Thrust(f64),
    /// Shaft power absorbed, W.
    Power(f64),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignSpec {
    pub n_blades: usize,
    pub diameter: f64,
    /// Hub radius over tip radius.
    #[serde(default = "d_hub")]
    pub hub_ratio: f64,
    pub condition: Condition,
    pub target: Target,
    /// Section lift coefficient along the span; `None` uses the best lift-to-drag value locally.
    #[serde(default)]
    pub cl_design: Option<f64>,
    #[serde(default)]
    pub polar: Polar,
    #[serde(default = "d_stations")]
    pub n_stations: usize,
    /// Chord limit as a fraction of the radius (root of an optimum blade grows large).
    #[serde(default = "d_maxc")]
    pub max_chord_ratio: f64,
    #[serde(default = "d_tc_root")]
    pub t_c_root: f64,
    #[serde(default = "d_tc_tip")]
    pub t_c_tip: f64,
}

fn d_hub() -> f64 {
    0.15
}
fn d_stations() -> usize {
    21
}
fn d_maxc() -> f64 {
    0.30
}
fn d_tc_root() -> f64 {
    0.18
}
fn d_tc_tip() -> f64 {
    0.07
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Design {
    pub propeller: Propeller,
    /// Displacement velocity ratio w/V of the optimum wake.
    pub zeta: f64,
    pub performance: Performance,
}

fn tip_hub_f(b: f64, xi: f64, xi_h: f64, phi_t: f64) -> f64 {
    let st = phi_t.sin();
    let ft = b / 2.0 * (1.0 - xi) / st;
    let mut f = 2.0 / PI * (-ft).exp().clamp(0.0, 1.0).acos();
    if xi_h > 0.0 {
        let phi_h = (phi_t.tan() / xi_h).atan();
        let fh = b / 2.0 * (xi - xi_h) / (xi_h * phi_h.sin());
        f *= 2.0 / PI * (-fh).exp().clamp(0.0, 1.0).acos();
    }
    f
}

/// Blade for a given `zeta`.
pub fn blade_for_zeta(spec: &DesignSpec, zeta: f64, v: f64) -> Blade {
    let r = spec.diameter / 2.0;
    let c = &spec.condition;
    let omega = c.omega();
    let lambda = v / (omega * r);
    let b = spec.n_blades as f64;
    let xi_h = spec.hub_ratio;
    let phi_t = (lambda * (1.0 + zeta / 2.0)).atan();
    let n = spec.n_stations.max(6);
    let mut stations = Vec::with_capacity(n);
    for i in 0..n {
        let s = 0.5 * (1.0 - (PI * i as f64 / (n - 1) as f64).cos());
        let xi = xi_h + (1.0 - xi_h) * s;
        let tc = spec.t_c_root + (spec.t_c_tip - spec.t_c_root) * s;
        if i == n - 1 {
            // Tip: zero chord (loading vanishes); keep the twist of the previous station.
            let prev: &Station = &stations[i - 1];
            stations.push(Station {
                r,
                chord: 0.0,
                beta_deg: prev.beta_deg,
                t_c: tc,
            });
            continue;
        }
        let phi = (phi_t.tan() / xi).atan();
        let f = tip_hub_f(b, xi, xi_h, phi_t);
        let x = xi / lambda;
        let g = f * x * phi.cos() * phi.sin();
        let mut w = v / phi.sin();
        let mut chord = 0.1 * r;
        let mut alpha = 0.0;
        let mut eps = 0.01;
        let mut cl = spec.cl_design.unwrap_or(0.6);
        for _ in 0..12 {
            let re = c.rho * w * chord / c.mu;
            let mach = w / c.sound_speed;
            cl = spec
                .cl_design
                .unwrap_or_else(|| spec.polar.cl_best_ld(re.max(1e4), mach));
            alpha = spec.polar.alpha_for_cl(cl, re.max(1e4), mach);
            let (cl_e, cd_e) = spec.polar.eval(alpha, re.max(1e4), mach);
            eps = cd_e / cl_e.max(0.05);
            let a = zeta / 2.0 * phi.cos().powi(2) * (1.0 - eps * phi.tan());
            w = v * (1.0 + a) / phi.sin();
            let cnew = 4.0 * PI * lambda * g * v * r * zeta / (b * cl * w);
            chord = cnew.min(spec.max_chord_ratio * r).max(1e-4);
        }
        let _ = (eps, cl);
        stations.push(Station {
            r: xi * r,
            chord,
            beta_deg: (phi + alpha).to_degrees(),
            t_c: tc,
        });
    }
    Blade {
        n_blades: spec.n_blades,
        radius: r,
        hub_radius: xi_h * r,
        stations,
    }
}

fn target_value(p: &Performance, t: Target) -> f64 {
    match t {
        Target::Thrust(_) => p.thrust,
        Target::Power(_) => p.power,
    }
}

/// Design a propeller for the specification.
pub fn design(spec: &DesignSpec) -> Result<Design> {
    if spec.n_blades == 0 || spec.diameter <= 0.0 || !(0.0..0.6).contains(&spec.hub_ratio) {
        return Err(PropError::Invalid(
            "design needs blades >= 1, diameter > 0, hub ratio in [0, 0.6)".into(),
        ));
    }
    if spec.condition.rpm <= 0.0 {
        return Err(PropError::Invalid("design rpm must be > 0".into()));
    }
    spec.polar.validate()?;
    let goal = match spec.target {
        Target::Thrust(t) | Target::Power(t) => t,
    };
    if goal <= 0.0 {
        return Err(PropError::Invalid("design target must be > 0".into()));
    }
    // The optimum-wake theory needs a forward speed; for a static point design at a small
    // nominal speed (2 percent of tip speed) and the blade is then analysed at the real speed.
    let omega_r = spec.condition.omega() * spec.diameter / 2.0;
    let v_design = spec.condition.v.max(0.02 * omega_r);
    let build = |zeta: f64| -> Result<(Propeller, Performance)> {
        let blade = blade_for_zeta(spec, zeta, v_design);
        let prop = Propeller {
            blade,
            polar: spec.polar.clone(),
            pitch_offset_deg: 0.0,
            rotational_augmentation: true,
        };
        let perf = solve_n(&prop, &spec.condition, 40)?;
        Ok((prop, perf))
    };
    // Bracket zeta on a geometric grid, then bisect. The target rises monotonically with zeta
    // until the chord limit and stall flatten it.
    let grid: Vec<f64> = (0..28).map(|i| 0.004 * 1.3_f64.powi(i)).collect();
    let mut prev: Option<(f64, f64)> = None;
    let mut bracket = None;
    for &z in &grid {
        let (_, p) = build(z)?;
        let v = target_value(&p, spec.target) - goal;
        if let Some((zp, vp)) = prev {
            if vp < 0.0 && v >= 0.0 {
                bracket = Some((zp, z));
                break;
            }
        }
        prev = Some((z, v));
    }
    let (mut lo, mut hi) = bracket.ok_or_else(|| {
        PropError::NoSolution(
            "the target is outside what this diameter, rpm and speed can deliver; raise the diameter, speed, blade count or rpm".into(),
        )
    })?;
    for _ in 0..45 {
        let m = 0.5 * (lo + hi);
        let (_, p) = build(m)?;
        if target_value(&p, spec.target) < goal {
            lo = m
        } else {
            hi = m
        }
    }
    let zeta = 0.5 * (lo + hi);
    let (propeller, performance) = build(zeta)?;
    Ok(Design {
        propeller,
        zeta,
        performance,
    })
}
