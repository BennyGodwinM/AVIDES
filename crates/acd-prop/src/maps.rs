//! Efficiency maps and variable-pitch trim.
use crate::bemt::{solve_n, Condition};
use crate::blade::Propeller;
use crate::Result;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct MapPoint {
    pub j: f64,
    pub pitch_offset_deg: f64,
    pub beta_75_deg: f64,
    pub ct: f64,
    pub cp: f64,
    pub eta: f64,
    pub converged: bool,
}

/// CT, CP and efficiency over advance ratio `js` and pitch offsets (the pitch offsets are fixed
/// settings; a fixed-pitch propeller is one of the curves). `ref_cond` supplies air and rpm.
pub fn efficiency_map(
    prop: &Propeller,
    ref_cond: &Condition,
    js: &[f64],
    offsets_deg: &[f64],
) -> Vec<MapPoint> {
    let jobs: Vec<(f64, f64)> = offsets_deg
        .iter()
        .flat_map(|&o| js.iter().map(move |&j| (j, o)))
        .collect();
    jobs.par_iter()
        .filter_map(|&(j, o)| {
            let p = prop.with_pitch(o);
            let n = ref_cond.rpm / 60.0;
            let c = Condition {
                v: j * n * 2.0 * prop.blade.radius,
                ..*ref_cond
            };
            let r = solve_n(&p, &c, 30).ok()?;
            Some(MapPoint {
                j,
                pitch_offset_deg: o,
                beta_75_deg: p.beta_75_deg(),
                ct: r.ct,
                cp: r.cp,
                eta: r.eta,
                converged: r.converged,
            })
        })
        .collect()
}

/// Pitch offset (deg) at which the propeller absorbs `power` W in condition `cond`
/// (constant-speed, variable-pitch operation). Returns `None` when no offset in
/// [-30, +40] degrees gets there.
pub fn trim_pitch_for_power(prop: &Propeller, cond: &Condition, power: f64) -> Option<f64> {
    let f = |o: f64| solve_n(&prop.with_pitch(o), cond, 30).map(|r| r.power - power);
    let (mut lo, mut hi) = (-30.0, 40.0);
    let (mut fl, fh) = (f(lo).ok()?, f(hi).ok()?);
    if fl * fh > 0.0 {
        return None;
    }
    for _ in 0..45 {
        let m = 0.5 * (lo + hi);
        let fm = f(m).ok()?;
        if fl * fm <= 0.0 {
            hi = m
        } else {
            lo = m;
            fl = fm
        }
    }
    Some(0.5 * (lo + hi))
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SpeedPoint {
    pub v: f64,
    pub j: f64,
    pub pitch_offset_deg: f64,
    pub thrust: f64,
    pub eta: f64,
}

/// Constant-speed (variable-pitch) curve at fixed rpm and shaft power over airspeeds.
pub fn constant_speed_curve(
    prop: &Propeller,
    base: &Condition,
    power: f64,
    speeds: &[f64],
) -> Result<Vec<SpeedPoint>> {
    Ok(speeds
        .par_iter()
        .filter_map(|&v| {
            let c = Condition { v, ..*base };
            let o = trim_pitch_for_power(prop, &c, power)?;
            let r = solve_n(&prop.with_pitch(o), &c, 40).ok()?;
            Some(SpeedPoint {
                v,
                j: r.j,
                pitch_offset_deg: o,
                thrust: r.thrust,
                eta: r.eta,
            })
        })
        .collect())
}
