//! Design-space sweep over diameter, rpm and blade count.
use crate::acoustics::certification::{flyover, FlyoverInput};
use crate::acoustics::tonal::{tonal, Observer};
use crate::config::PropFile;
use crate::design::design;
use crate::polar::Polar;
use crate::{PropError, Result};
use rayon::prelude::*;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct SweepRow {
    pub n_blades: usize,
    pub diameter_m: f64,
    pub rpm: f64,
    pub eta: f64,
    pub thrust: f64,
    pub power: f64,
    pub tip_mach: f64,
    /// Flyover LAmax (dB(A)) when the design speed is above 5 m/s, else tonal dB(A) at the arc.
    pub level_dba: f64,
    pub feasible: bool,
    /// True when no other feasible row is both more efficient and quieter.
    pub pareto: bool,
    pub note: String,
}

fn range(v: &[f64], d: f64) -> Vec<f64> {
    if v.is_empty() {
        vec![d]
    } else {
        v.to_vec()
    }
}

pub fn sweep(file: &PropFile, polar: Polar) -> Result<Vec<SweepRow>> {
    let sw = file.sweep.clone().unwrap_or_default();
    let ds = range(&sw.diameters_m, file.design.diameter);
    let rs = range(&sw.rpms, file.design.point.rpm);
    let bs: Vec<usize> = if sw.blades.is_empty() {
        vec![file.design.n_blades]
    } else {
        sw.blades.clone()
    };
    let max_m = sw.max_tip_mach.unwrap_or(0.85);
    if ds.len() * rs.len() * bs.len() > 600 {
        return Err(PropError::Invalid(
            "sweep is limited to 600 combinations".into(),
        ));
    }
    let mut jobs = vec![];
    for &d in &ds {
        for &r in &rs {
            for &b in &bs {
                jobs.push((d, r, b));
            }
        }
    }
    let mut rows: Vec<SweepRow> = jobs
        .par_iter()
        .map(|&(d, rpm, b)| {
            let mut f = file.clone();
            f.design.diameter = d;
            f.design.n_blades = b;
            f.design.point.rpm = rpm;
            let fail = |note: String| SweepRow {
                n_blades: b,
                diameter_m: d,
                rpm,
                eta: 0.0,
                thrust: 0.0,
                power: 0.0,
                tip_mach: 0.0,
                level_dba: f64::NAN,
                feasible: false,
                pareto: false,
                note,
            };
            let spec = match f.design_spec(polar.clone()) {
                Ok(s) => s,
                Err(e) => return fail(e.to_string()),
            };
            let des = match design(&spec) {
                Ok(x) => x,
                Err(e) => return fail(e.to_string()),
            };
            let c = spec.condition;
            let p = &des.performance;
            let n = &file.noise;
            let level = if c.v > 5.0 {
                let mut fi = FlyoverInput::new(n.flyover_height_m, c.v);
                fi.n_harm = 4;
                fi.n_psi = 64;
                flyover(&des.propeller, p, &c, &fi)
                    .map(|x| x.la_max)
                    .unwrap_or(f64::NAN)
            } else {
                tonal(
                    &des.propeller,
                    p,
                    &c,
                    Observer {
                        s: n.distance_m,
                        theta_deg: 90.0,
                    },
                    4,
                    64,
                )
                .oaspl_a
            };
            let ok = p.helical_tip_mach <= max_m && p.converged;
            SweepRow {
                n_blades: b,
                diameter_m: d,
                rpm,
                eta: p.eta,
                thrust: p.thrust,
                power: p.power,
                tip_mach: p.helical_tip_mach,
                level_dba: level,
                feasible: ok,
                pareto: false,
                note: if ok {
                    String::new()
                } else {
                    format!(
                        "helical tip Mach {:.2} above {max_m:.2}",
                        p.helical_tip_mach
                    )
                },
            }
        })
        .collect();
    let snap = rows.clone();
    for r in rows.iter_mut() {
        if !r.feasible || r.level_dba.is_nan() {
            continue;
        }
        r.pareto = !snap.iter().any(|o| {
            o.feasible
                && !o.level_dba.is_nan()
                && o.eta >= r.eta
                && o.level_dba <= r.level_dba
                && (o.eta > r.eta || o.level_dba < r.level_dba)
        });
    }
    Ok(rows)
}
