//! Where the blade-element-momentum analysis has been compared with measurements (P-PROP-01), and
//! the warnings for results outside it. The boxes are the ranges the validation cases in
//! `tests/validation.rs` cover; that file checks every measured point lies inside them.
//!
//! Reynolds number is the section value at 0.75 R.

use crate::bemt::Performance;

pub struct Envelope {
    pub name: &'static str,
    pub re75: (f64, f64),
    pub tip_mach: (f64, f64),
    pub j: (f64, f64),
}

/// Number of blades of every validation propeller.
pub const BLADES: usize = 2;

pub static CASES: [Envelope; 2] = [
    Envelope {
        name: "small model propellers (UIUC APC Sport 10x6 and 14x13)",
        re75: (2.6e4, 8.6e4),
        tip_mach: (0.079, 0.26),
        j: (0.0, 0.69),
    },
    Envelope {
        name: "full-scale Clark Y propeller (NACA Report 640)",
        re75: (1.2e6, 2.0e6),
        tip_mach: (0.37, 0.57),
        j: (0.29, 2.01),
    },
];

/// Below this advance ratio the small-propeller cases under-predict power badly.
pub const LOW_J: f64 = 0.3;

/// Section Reynolds number at the station nearest 0.75 R.
pub fn re75(perf: &Performance, radius: f64) -> f64 {
    perf.elements
        .iter()
        .min_by(|a, b| {
            (a.r - 0.75 * radius)
                .abs()
                .total_cmp(&(b.r - 0.75 * radius).abs())
        })
        .map_or(0.0, |e| e.reynolds)
}

fn within(x: f64, r: (f64, f64)) -> bool {
    x >= r.0 && x <= r.1
}

/// The validation case whose ranges contain this operating point, if any.
pub fn covering(perf: &Performance, radius: f64) -> Option<&'static Envelope> {
    let re = re75(perf, radius);
    // J is zero to rounding at static conditions.
    CASES.iter().find(|c| {
        within(re, c.re75) && within(perf.tip_mach, c.tip_mach) && within(perf.j.max(0.0), c.j)
    })
}

/// Warnings for named operating points, one line per kind of problem.
pub fn warnings(n_blades: usize, radius: f64, points: &[(&str, &Performance)]) -> Vec<String> {
    let mut out = Vec::new();
    if n_blades != BLADES {
        out.push(format!(
            "{n_blades} blades: the analysis has only been compared with measurements of \
             {BLADES}-blade propellers."
        ));
    }
    let outside: Vec<String> = points
        .iter()
        .filter(|(_, p)| covering(p, radius).is_none())
        .map(|(name, p)| {
            format!(
                "{name} (Re {:.2e}, tip Mach {:.2}, J {:.2})",
                re75(p, radius),
                p.tip_mach,
                p.j
            )
        })
        .collect();
    if !outside.is_empty() {
        out.push(format!(
            "Outside the measured validation cases: {}. Thrust, power and efficiency there are \
             extrapolations.",
            outside.join(", ")
        ));
    }
    let low: Vec<&str> = points
        .iter()
        .filter(|(_, p)| p.j < LOW_J && covering(p, radius).is_some_and(|c| c.j.0 == 0.0))
        .map(|(n, _)| *n)
        .collect();
    if !low.is_empty() {
        out.push(format!(
            "{}: at advance ratio below {LOW_J} the small-propeller cases under-predicted measured \
             thrust by up to 21 % and power by up to 49 % (worst at standstill).",
            low.join(", ")
        ));
    }
    out
}

/// Noise has no comparison with measured propeller noise.
pub const NOISE_WARNING: &str =
    "Noise levels have not been compared with measured propeller noise; treat them as screening \
     values.";
