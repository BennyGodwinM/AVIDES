//! Ordinary least squares, linear and log-log, with R2, residual sigma and prediction bands.

/// Natural log of the gamma function (Lanczos, g = 7).
fn ln_gamma(x: f64) -> f64 {
    const C: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        return (std::f64::consts::PI / (std::f64::consts::PI * x).sin()).ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = C[0];
    let t = x + 7.5;
    for (i, c) in C.iter().enumerate().skip(1) {
        a += c / (x + i as f64);
    }
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

/// Regularised incomplete beta function I_x(a, b) (continued fraction).
fn inc_beta(x: f64, a: f64, b: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let bt = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    let cf = |x: f64, a: f64, b: f64| {
        let tiny = 1e-300;
        let (qab, qap, qam) = (a + b, a + 1.0, a - 1.0);
        let mut c = 1.0;
        let mut d = 1.0 - qab * x / qap;
        if d.abs() < tiny {
            d = tiny;
        }
        d = 1.0 / d;
        let mut h = d;
        for m in 1..300 {
            let m = m as f64;
            let m2 = 2.0 * m;
            let aa = m * (b - m) * x / ((qam + m2) * (a + m2));
            d = 1.0 + aa * d;
            if d.abs() < tiny {
                d = tiny;
            }
            c = 1.0 + aa / c;
            if c.abs() < tiny {
                c = tiny;
            }
            d = 1.0 / d;
            h *= d * c;
            let aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2));
            d = 1.0 + aa * d;
            if d.abs() < tiny {
                d = tiny;
            }
            c = 1.0 + aa / c;
            if c.abs() < tiny {
                c = tiny;
            }
            d = 1.0 / d;
            let del = d * c;
            h *= del;
            if (del - 1.0).abs() < 1e-14 {
                break;
            }
        }
        h
    };
    if x < (a + 1.0) / (a + b + 2.0) {
        bt * cf(x, a, b) / a
    } else {
        1.0 - bt * cf(1.0 - x, b, a) / b
    }
}

/// Student t cumulative distribution with `nu` degrees of freedom.
pub fn t_cdf(t: f64, nu: f64) -> f64 {
    let x = nu / (nu + t * t);
    let p = 0.5 * inc_beta(x, 0.5 * nu, 0.5);
    if t > 0.0 {
        1.0 - p
    } else {
        p
    }
}

/// Student t quantile (inverse CDF) by bisection.
pub fn t_quantile(p: f64, nu: f64) -> f64 {
    let (mut lo, mut hi) = (-1e3, 1e3);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if t_cdf(mid, nu) < p {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Standard normal CDF (Abramowitz and Stegun 26.2.17, error below 1e-7).
pub fn normal_cdf(z: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.231_641_9 * z.abs());
    let d = 0.398_942_28 * (-z * z / 2.0).exp();
    let p = d
        * t
        * (0.319_381_53
            + t * (-0.356_563_782
                + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
    if z > 0.0 {
        1.0 - p
    } else {
        p
    }
}

/// A fitted straight line `v = intercept + slope * u` in transformed variables
/// (`u = ln x` when `log_x`, `v = ln y` when `log_y`).
#[derive(Clone, Debug)]
pub struct Fit {
    pub slope: f64,
    pub intercept: f64,
    pub r2: f64,
    /// Residual standard deviation in the transformed variable (n - 2 degrees of freedom).
    pub sigma: f64,
    pub n: usize,
    /// Root mean square of the percentage error of the fit, on y itself (not its logarithm).
    pub rmspe: f64,
    /// Largest absolute percentage error of any fitted point.
    pub worst: f64,
    pub log_x: bool,
    pub log_y: bool,
    u_mean: f64,
    suu: f64,
    pub x_min: f64,
    pub x_max: f64,
}

impl Fit {
    /// Fit `y` against `x`; pairs with non-finite values (or non-positive when logged) are skipped.
    /// Returns `None` with fewer than 3 usable points or no spread in x.
    pub fn new(xs: &[f64], ys: &[f64], log_x: bool, log_y: bool) -> Option<Fit> {
        let pts: Vec<(f64, f64, f64)> = xs
            .iter()
            .zip(ys)
            .filter(|(x, y)| {
                x.is_finite() && y.is_finite() && (!log_x || **x > 0.0) && (!log_y || **y > 0.0)
            })
            .map(|(x, y)| {
                (
                    *x,
                    if log_x { x.ln() } else { *x },
                    if log_y { y.ln() } else { *y },
                )
            })
            .collect();
        let n = pts.len();
        if n < 3 {
            return None;
        }
        let nf = n as f64;
        let um = pts.iter().map(|p| p.1).sum::<f64>() / nf;
        let vm = pts.iter().map(|p| p.2).sum::<f64>() / nf;
        let suu: f64 = pts.iter().map(|p| (p.1 - um).powi(2)).sum();
        let svv: f64 = pts.iter().map(|p| (p.2 - vm).powi(2)).sum();
        let suv: f64 = pts.iter().map(|p| (p.1 - um) * (p.2 - vm)).sum();
        if suu <= 0.0 {
            return None;
        }
        let slope = suv / suu;
        let intercept = vm - slope * um;
        let sse: f64 = pts
            .iter()
            .map(|p| (p.2 - intercept - slope * p.1).powi(2))
            .sum();
        let r2 = if svv > 0.0 { 1.0 - sse / svv } else { 1.0 };
        let sigma = (sse / (nf - 2.0)).sqrt();
        // Percentage errors on y itself; points at y = 0 have none.
        let pe: Vec<f64> = pts
            .iter()
            .filter_map(|p| {
                let y = if log_y { p.2.exp() } else { p.2 };
                let v = intercept + slope * p.1;
                let pred = if log_y { v.exp() } else { v };
                (y != 0.0).then_some(100.0 * (pred - y) / y)
            })
            .collect();
        let rmspe = (pe.iter().map(|e| e * e).sum::<f64>() / pe.len().max(1) as f64).sqrt();
        let worst = pe.iter().fold(0.0_f64, |m, e| m.max(e.abs()));
        Some(Fit {
            rmspe,
            worst,
            slope,
            intercept,
            r2,
            sigma,
            n,
            log_x,
            log_y,
            u_mean: um,
            suu,
            x_min: pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min),
            x_max: pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max),
        })
    }

    /// Whether `x` lies inside the range of x the line was fitted to; outside it the line is an
    /// extrapolation.
    pub fn covers(&self, x: f64) -> bool {
        x >= self.x_min && x <= self.x_max
    }

    fn u(&self, x: f64) -> f64 {
        if self.log_x {
            x.ln()
        } else {
            x
        }
    }

    fn back(&self, v: f64) -> f64 {
        if self.log_y {
            v.exp()
        } else {
            v
        }
    }

    /// Fitted y at x.
    pub fn predict(&self, x: f64) -> f64 {
        self.back(self.intercept + self.slope * self.u(x))
    }

    /// Two-sided prediction interval (new observation) at x for confidence `level` (e.g. 0.95).
    pub fn band(&self, x: f64, level: f64) -> (f64, f64) {
        self.band_with(x, self.band_t(level))
    }

    /// Student-t quantile used by [`Fit::band`]; it depends only on `n` and `level`, so callers
    /// drawing many points compute it once and use [`Fit::band_with`].
    pub fn band_t(&self, level: f64) -> f64 {
        t_quantile(0.5 + 0.5 * level, (self.n - 2) as f64)
    }

    /// [`Fit::band`] with a precomputed quantile from [`Fit::band_t`].
    pub fn band_with(&self, x: f64, t: f64) -> (f64, f64) {
        let u = self.u(x);
        let se =
            self.sigma * (1.0 + 1.0 / self.n as f64 + (u - self.u_mean).powi(2) / self.suu).sqrt();
        let v = self.intercept + self.slope * u;
        (self.back(v - t * se), self.back(v + t * se))
    }

    /// Standardised residual of an observation: (v - fitted) / sigma in the transformed variable.
    pub fn z(&self, x: f64, y: f64) -> Option<f64> {
        if (self.log_y && y <= 0.0) || (self.log_x && x <= 0.0) || self.sigma <= 0.0 {
            return None;
        }
        let v = if self.log_y { y.ln() } else { y };
        Some((v - self.intercept - self.slope * self.u(x)) / self.sigma)
    }

    /// Power-law form `y = a x^b` for log-log fits.
    pub fn power_law(&self) -> Option<(f64, f64)> {
        (self.log_x && self.log_y).then(|| (self.intercept.exp(), self.slope))
    }
}

/// Linear-interpolated percentile (0 to 1) of a sample.
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let pos = q.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let (i, f) = (pos.floor() as usize, pos.fract());
    if i + 1 < sorted.len() {
        sorted[i] * (1.0 - f) + sorted[i + 1] * f
    } else {
        sorted[i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_with_matches_band() {
        let f = Fit::new(&AX, &AY, false, false).unwrap();
        let t = f.band_t(0.95);
        assert_eq!(f.band(9.5, 0.95), f.band_with(9.5, t));
    }

    /// Run with `--ignored --nocapture`: cost of one quantile (the per-point cost before).
    #[test]
    #[ignore]
    fn quantile_cost() {
        let f = Fit::new(&AX, &AY, false, false).unwrap();
        let t0 = std::time::Instant::now();
        let mut s = 0.0;
        for i in 0..160 {
            s += f.band_t(0.90 + 0.0001 * i as f64);
        }
        println!("160 quantiles: {:?} (sum {s})", t0.elapsed());
    }

    const AX: [f64; 11] = [10., 8., 13., 9., 11., 14., 6., 4., 12., 7., 5.];
    const AY: [f64; 11] = [
        8.04, 6.95, 7.58, 8.81, 8.33, 9.96, 7.24, 4.26, 10.84, 4.82, 5.68,
    ];

    #[test]
    fn anscombe_one_known_answer() {
        // Anscombe (1973) set I: y = 3.0001 + 0.5001 x, R2 = 0.6665, residual sd = 1.2366.
        let f = Fit::new(&AX, &AY, false, false).unwrap();
        assert!((f.slope - 0.5001).abs() < 1e-3, "{}", f.slope);
        assert!((f.intercept - 3.0001).abs() < 1e-3);
        assert!((f.r2 - 0.6665).abs() < 1e-3);
        assert!((f.sigma - 1.2366).abs() < 1e-3, "{}", f.sigma);
        // 95 percent prediction band at the mean of x: t(0.975, 9) = 2.262
        let (lo, hi) = f.band(9.0, 0.95);
        let se = 1.2366 * (1.0 + 1.0 / 11.0f64).sqrt();
        let mid = 3.0001 + 0.5001 * 9.0;
        assert!((lo - (mid - 2.262 * se)).abs() < 0.01, "{lo}");
        assert!((hi - (mid + 2.262 * se)).abs() < 0.01);
    }

    #[test]
    fn exact_power_law_is_recovered() {
        let xs: Vec<f64> = (1..20).map(|i| 100.0 * i as f64).collect();
        let ys: Vec<f64> = xs.iter().map(|x| 3.0 * x.powf(0.8)).collect();
        let f = Fit::new(&xs, &ys, true, true).unwrap();
        let (a, b) = f.power_law().unwrap();
        assert!((a - 3.0).abs() < 1e-9 && (b - 0.8).abs() < 1e-12);
        assert!(f.r2 > 1.0 - 1e-12 && f.sigma < 1e-9);
        assert!((f.predict(1000.0) - 3.0 * 1000f64.powf(0.8)).abs() < 1e-6);
    }

    #[test]
    fn t_quantiles_match_tables() {
        assert!((t_quantile(0.975, 9.0) - 2.2622).abs() < 1e-3);
        assert!((t_quantile(0.975, 30.0) - 2.0423).abs() < 1e-3);
        assert!((t_quantile(0.975, 2.0) - 4.3027).abs() < 1e-3);
        assert!((normal_cdf(1.96) - 0.975).abs() < 1e-4);
    }

    #[test]
    fn rejects_degenerate_input() {
        assert!(Fit::new(&[1.0, 2.0], &[1.0, 2.0], false, false).is_none());
        assert!(Fit::new(&[1.0; 5], &[1., 2., 3., 4., 5.], false, false).is_none());
        // non-positive values are skipped when logged
        assert!(Fit::new(&[-1.0, 0.0, 1.0, 2.0], &[1.0, 1.0, 2.0, 3.0], true, true).is_none());
    }

    #[test]
    fn quantiles() {
        let v = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(quantile(&v, 0.5), 3.0);
        assert_eq!(quantile(&v, 0.25), 2.0);
        assert!((quantile(&v, 0.9) - 4.6).abs() < 1e-12);
    }

    #[test]
    fn percentage_errors_and_range_match_a_hand_calculation() {
        // x 1..4, y 2 4 5 8: the line is y = 1.9 x, errors -5, -5, +14 and -5 percent.
        let f = Fit::new(&[1.0, 2.0, 3.0, 4.0], &[2.0, 4.0, 5.0, 8.0], false, false).unwrap();
        assert!((f.slope - 1.9).abs() < 1e-12 && f.intercept.abs() < 1e-12);
        let rmspe = ((3.0 * 25.0 + 196.0) / 4.0_f64).sqrt();
        assert!((f.rmspe - rmspe).abs() < 1e-9, "{}", f.rmspe);
        assert!((f.worst - 14.0).abs() < 1e-9, "{}", f.worst);
        assert!(f.covers(1.0) && f.covers(4.0) && !f.covers(4.1) && !f.covers(0.9));
    }
}
