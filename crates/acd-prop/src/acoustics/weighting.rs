//! A-weighting (IEC 61672) and level arithmetic.
pub const P_REF: f64 = 20.0e-6;

/// A-weighting correction in dB at frequency `f` Hz.
pub fn a_weight_db(f: f64) -> f64 {
    let f2 = f * f;
    let ra = 12194.0_f64.powi(2) * f2 * f2
        / ((f2 + 20.6_f64.powi(2))
            * ((f2 + 107.7_f64.powi(2)) * (f2 + 737.9_f64.powi(2))).sqrt()
            * (f2 + 12194.0_f64.powi(2)));
    20.0 * ra.log10() + 2.0
}

pub fn spl(p_rms: f64) -> f64 {
    20.0 * (p_rms.max(1e-30) / P_REF).log10()
}

/// Sum of levels (energy sum) in dB.
pub fn sum_db(levels: &[f64]) -> f64 {
    10.0 * levels
        .iter()
        .map(|l| 10f64.powf(l / 10.0))
        .sum::<f64>()
        .max(1e-30)
        .log10()
}
