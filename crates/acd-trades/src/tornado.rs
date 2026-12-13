//! One-at-a-time sensitivity: perturb each numeric input by -X % and +X %, re-size the aircraft
//! and report the change of every metric, plus the elasticity `d ln y / d ln x`.
//!
//! The elasticity is the central difference `(ln y+ - ln y-) / (ln x+ - ln x-)` (one-sided when a
//! perturbed project is invalid or has no feasible design). An elasticity of 0.4 means a 1 percent
//! rise of the input raises the output by 0.4 percent.

use crate::eval::{evaluate, DesignMode, Out, Outputs};
use crate::params::{list_params, set_param, ParamInfo};
use crate::{Progress, TradeError};
use acd_core::Project;
use rayon::prelude::*;
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct TornadoOpts {
    /// Relative perturbation (0.10 = plus and minus 10 percent).
    pub delta: f64,
    /// Restrict to these ids (default: all non-virtual inputs).
    pub only: Option<Vec<String>>,
    /// Also vary the virtual L/D and SFC multipliers.
    pub include_virtual: bool,
    pub mode: DesignMode,
    /// Metric the entries are sorted by (swing, largest first).
    pub sort_by: Out,
}

impl Default for TornadoOpts {
    fn default() -> Self {
        TornadoOpts {
            delta: 0.10,
            only: None,
            include_virtual: false,
            mode: DesignMode::Optimum,
            sort_by: Out::W0,
        }
    }
}

/// Effect of one input on one metric.
#[derive(Clone, Debug, Serialize)]
pub struct Effect {
    pub out: Out,
    /// Metric at the baseline.
    pub base: f64,
    /// Metric with the input lowered / raised (None: no design).
    pub low: Option<f64>,
    pub high: Option<f64>,
    /// d ln y / d ln x (None when it cannot be formed).
    pub elasticity: Option<f64>,
}

impl Effect {
    /// Swing `|high - low|` in the metric's SI unit (0 when a side is missing).
    pub fn swing(&self) -> f64 {
        match (self.low, self.high) {
            (Some(l), Some(h)) => (h - l).abs(),
            _ => 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct TornadoEntry {
    pub param: ParamInfo,
    pub low_x: f64,
    pub high_x: f64,
    /// False for a side whose perturbed project is invalid or has no design.
    pub low_ok: bool,
    pub high_ok: bool,
    /// One effect per metric in `Out::ALL` order.
    pub effects: Vec<Effect>,
}

impl TornadoEntry {
    pub fn effect(&self, o: Out) -> &Effect {
        self.effects
            .iter()
            .find(|e| e.out == o)
            .expect("all metrics present")
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Tornado {
    pub delta: f64,
    pub sort_by: Out,
    pub base: Outputs,
    /// Sorted by the swing of `sort_by`, largest first.
    pub entries: Vec<TornadoEntry>,
}

fn ln_ratio(a: f64, b: f64) -> Option<f64> {
    (a > 0.0 && b > 0.0).then(|| (a / b).ln())
}

fn elasticity(
    base: f64,
    lo: Option<f64>,
    hi: Option<f64>,
    x0: f64,
    xl: f64,
    xh: f64,
) -> Option<f64> {
    match (lo, hi) {
        (Some(l), Some(h)) => Some(ln_ratio(h, l)? / ln_ratio(xh, xl)?),
        (None, Some(h)) => Some(ln_ratio(h, base)? / ln_ratio(xh, x0)?),
        (Some(l), None) => Some(ln_ratio(base, l)? / ln_ratio(x0, xl)?),
        (None, None) => None,
    }
}

fn perturbed(p: &Project, id: &str, x: f64, mode: DesignMode) -> Option<Outputs> {
    let mut q = p.clone();
    set_param(&mut q, id, x).ok()?;
    q.validate().ok()?;
    evaluate(&q, mode)
}

/// Run the study. Fails only when the baseline project has no design.
pub fn tornado(
    p: &Project,
    opts: &TornadoOpts,
    progress: Option<&Progress>,
) -> Result<Tornado, TradeError> {
    if !(opts.delta > 0.0 && opts.delta < 1.0) {
        return Err("delta must be between 0 and 1 (0.1 = 10 percent)"
            .to_string()
            .into());
    }
    let base = evaluate(p, opts.mode)
        .ok_or_else(|| TradeError("the baseline project has no feasible design".into()))?;
    let params: Vec<ParamInfo> = list_params(p)
        .into_iter()
        .filter(|x| opts.include_virtual || !x.is_virtual)
        .filter(|x| opts.only.as_ref().is_none_or(|o| o.contains(&x.id)))
        .filter(|x| x.value.is_finite() && x.value != 0.0)
        .collect();
    Progress::start(progress, params.len());
    let d = opts.delta;
    let mut entries: Vec<TornadoEntry> = params
        .into_par_iter()
        .filter_map(|param| {
            if Progress::stopped(progress) {
                return None;
            }
            let x0 = param.value;
            let (xl, xh) = (x0 * (1.0 - d), x0 * (1.0 + d));
            let lo = perturbed(p, &param.id, xl, opts.mode);
            let hi = perturbed(p, &param.id, xh, opts.mode);
            Progress::tick(progress);
            let effects = Out::ALL
                .iter()
                .map(|&o| {
                    let b = base.get(o);
                    let (l, h) = (lo.as_ref().map(|r| r.get(o)), hi.as_ref().map(|r| r.get(o)));
                    Effect {
                        out: o,
                        base: b,
                        low: l,
                        high: h,
                        elasticity: elasticity(b, l, h, x0, xl, xh),
                    }
                })
                .collect();
            Some(TornadoEntry {
                low_ok: lo.is_some(),
                high_ok: hi.is_some(),
                param,
                low_x: xl,
                high_x: xh,
                effects,
            })
        })
        .collect();
    let key = opts.sort_by;
    entries.sort_by(|a, b| {
        b.effect(key)
            .swing()
            .total_cmp(&a.effect(key).swing())
            .then_with(|| a.param.id.cmp(&b.param.id))
    });
    Ok(Tornado {
        delta: d,
        sort_by: key,
        base,
        entries,
    })
}

impl Tornado {
    /// Tidy CSV: one row per input with low/high/elasticity for every metric.
    pub fn to_csv(&self) -> String {
        let mut s = String::from("id,label,group,base_value,low_value,high_value");
        for o in Out::ALL {
            let k = o.key();
            s += &format!(",{k}_base,{k}_low,{k}_high,{k}_elasticity");
        }
        s.push('\n');
        for e in &self.entries {
            s += &format!(
                "{},\"{}\",{},{},{},{}",
                e.param.id, e.param.label, e.param.group, e.param.value, e.low_x, e.high_x
            );
            for f in &e.effects {
                let c = |v: Option<f64>| v.map(|x| x.to_string()).unwrap_or_default();
                s += &format!(",{},{},{},{}", f.base, c(f.low), c(f.high), c(f.elasticity));
            }
            s.push('\n');
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    #[test]
    fn payload_elasticity_is_positive_and_sorted() {
        let t = tornado(&fighter(), &TornadoOpts::default(), None).unwrap();
        assert!(t.entries.len() > 15);
        let pl = t
            .entries
            .iter()
            .find(|e| e.param.id == "mass.payload")
            .unwrap();
        let el = pl.effect(Out::W0).elasticity.unwrap();
        assert!(el > 0.5 && el < 3.0, "payload elasticity {el}");
        for w in t.entries.windows(2) {
            assert!(w[0].effect(Out::W0).swing() >= w[1].effect(Out::W0).swing());
        }
    }

    /// With the simple closure W0 = Wpl / (1 - f_fuel - f_fixed - wing - engine), W0 is exactly
    /// proportional to payload when the design point is pinned, so the elasticity is 1.
    #[test]
    fn pinned_design_payload_elasticity_is_one() {
        let p = fighter();
        let o = evaluate(&p, DesignMode::Optimum).unwrap();
        let opts = TornadoOpts {
            mode: DesignMode::Fixed {
                ws: Some(o.ws),
                loading: Some(o.loading),
            },
            only: Some(vec!["mass.payload".into()]),
            ..Default::default()
        };
        let t = tornado(&p, &opts, None).unwrap();
        let e = t.entries[0].effect(Out::W0).elasticity.unwrap();
        assert!((e - 1.0).abs() < 1e-9, "{e}");
    }

    #[test]
    fn bad_delta_rejected() {
        let o = TornadoOpts {
            delta: 1.5,
            ..Default::default()
        };
        assert!(tornado(&fighter(), &o, None).is_err());
    }
}
