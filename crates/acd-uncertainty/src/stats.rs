//! Descriptive statistics, rank correlation and variance-based sensitivity indices.

use crate::sampling::unit;
use serde::{Deserialize, Serialize};

/// Quantile by linear interpolation of the sorted sample (Hyndman-Fan type 7). `sorted` ascending.
pub fn quantile(sorted: &[f64], p: f64) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return f64::NAN;
    }
    if n == 1 {
        return sorted[0];
    }
    let h = p.clamp(0.0, 1.0) * (n - 1) as f64;
    let i = h.floor() as usize;
    let j = (i + 1).min(n - 1);
    sorted[i] + (h - i as f64) * (sorted[j] - sorted[i])
}

pub fn sorted_finite(v: &[f64]) -> Vec<f64> {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    s.sort_by(|a, b| a.total_cmp(b));
    s
}

pub fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

/// Sample standard deviation (n - 1).
pub fn sd(v: &[f64]) -> f64 {
    if v.len() < 2 {
        return 0.0;
    }
    let m = mean(v);
    (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (v.len() - 1) as f64).sqrt()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Summary {
    pub n: usize,
    pub mean: f64,
    pub sd: f64,
    pub min: f64,
    pub p05: f64,
    pub p25: f64,
    pub p50: f64,
    pub p75: f64,
    pub p95: f64,
    pub max: f64,
}

impl Summary {
    pub fn of(v: &[f64]) -> Summary {
        let s = sorted_finite(v);
        if s.is_empty() {
            return Summary::default();
        }
        Summary {
            n: s.len(),
            mean: mean(&s),
            sd: sd(&s),
            min: s[0],
            p05: quantile(&s, 0.05),
            p25: quantile(&s, 0.25),
            p50: quantile(&s, 0.5),
            p75: quantile(&s, 0.75),
            p95: quantile(&s, 0.95),
            max: s[s.len() - 1],
        }
    }
}

/// Wilson score interval for a binomial proportion (95 percent).
pub fn wilson(successes: usize, n: usize) -> (f64, f64) {
    if n == 0 {
        return (0.0, 1.0);
    }
    let z = 1.959_963_984_540_054;
    let nf = n as f64;
    let p = successes as f64 / nf;
    let d = 1.0 + z * z / nf;
    let c = (p + z * z / (2.0 * nf)) / d;
    let h = z * (p * (1.0 - p) / nf + z * z / (4.0 * nf * nf)).sqrt() / d;
    ((c - h).max(0.0), (c + h).min(1.0))
}

/// Average ranks (ties share the mean rank), 1-based.
pub fn ranks(v: &[f64]) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by(|&a, &b| v[a].total_cmp(&v[b]));
    let mut r = vec![0.0; v.len()];
    let mut i = 0;
    while i < idx.len() {
        let mut j = i;
        while j + 1 < idx.len() && v[idx[j + 1]] == v[idx[i]] {
            j += 1;
        }
        let avg = 0.5 * (i + j) as f64 + 1.0;
        for &k in &idx[i..=j] {
            r[k] = avg;
        }
        i = j + 1;
    }
    r
}

pub fn pearson(x: &[f64], y: &[f64]) -> f64 {
    let (mx, my) = (mean(x), mean(y));
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (a, b) in x.iter().zip(y) {
        sxy += (a - mx) * (b - my);
        sxx += (a - mx) * (a - mx);
        syy += (b - my) * (b - my);
    }
    if sxx <= 0.0 || syy <= 0.0 {
        return 0.0;
    }
    sxy / (sxx * syy).sqrt()
}

/// Spearman rank correlation.
pub fn spearman(x: &[f64], y: &[f64]) -> f64 {
    pearson(&ranks(x), &ranks(y))
}

/// First-order variance share of `x` in `y` from one sample (binned conditional means, bias
/// corrected for the within-bin noise). Valid for correlated inputs. In [0, 1].
pub fn first_order_binned(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len();
    let bins = (n / 40).clamp(4, 30);
    let vy = {
        let m = mean(y);
        y.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / n as f64
    };
    if vy <= 0.0 || n < 8 {
        return 0.0;
    }
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&a, &b| x[a].total_cmp(&x[b]));
    let gm = mean(y);
    let (mut between, mut within) = (0.0, 0.0);
    for b in 0..bins {
        let lo = b * n / bins;
        let hi = (b + 1) * n / bins;
        let ys: Vec<f64> = idx[lo..hi].iter().map(|&i| y[i]).collect();
        let m = mean(&ys);
        let w = ys.len() as f64 / n as f64;
        between += w * (m - gm) * (m - gm);
        // Expected contribution of pure noise to the between-bin variance: sample variance / bin size.
        let s2 = if ys.len() > 1 {
            ys.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / (ys.len() - 1) as f64
        } else {
            0.0
        };
        within += w * s2 / ys.len() as f64;
    }
    ((between - within) / vy).clamp(0.0, 1.0)
}

/// Mean of `y` over the lowest and the highest `frac` of `x` (the ends of a tornado bar).
pub fn conditional_ends(x: &[f64], y: &[f64], frac: f64) -> (f64, f64) {
    let n = x.len();
    if n == 0 {
        return (f64::NAN, f64::NAN);
    }
    let k = ((n as f64 * frac).round() as usize).clamp(1, n);
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&a, &b| x[a].total_cmp(&x[b]));
    let lo: Vec<f64> = idx[..k].iter().map(|&i| y[i]).collect();
    let hi: Vec<f64> = idx[n - k..].iter().map(|&i| y[i]).collect();
    (mean(&lo), mean(&hi))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SobolIndices {
    pub first: Vec<f64>,
    pub total: Vec<f64>,
    pub evaluations: usize,
}

/// Saltelli (2010) first-order and Jansen total-order indices for independent inputs uniform on
/// (0, 1)^d. `f` maps a point of the unit cube to the output. Costs `n (d + 2)` evaluations.
pub fn sobol_indices<F>(d: usize, n: usize, seed: u64, f: F) -> SobolIndices
where
    F: Fn(&[f64]) -> f64 + Sync,
{
    use rayon::prelude::*;
    let a: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..d).map(|k| unit(seed, i as u64, k as u64)).collect())
        .collect();
    let b: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            (0..d)
                .map(|k| unit(seed ^ 0xABCD_EF01, i as u64, k as u64))
                .collect()
        })
        .collect();
    let fa: Vec<f64> = a.par_iter().map(|r| f(r)).collect();
    let fb: Vec<f64> = b.par_iter().map(|r| f(r)).collect();
    let all: Vec<f64> = fa.iter().chain(fb.iter()).copied().collect();
    let m = mean(&all);
    let var = all.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / all.len() as f64;
    let mut first = vec![0.0; d];
    let mut total = vec![0.0; d];
    for k in 0..d {
        let fab: Vec<f64> = (0..n)
            .into_par_iter()
            .map(|i| {
                let mut x = a[i].clone();
                x[k] = b[i][k];
                f(&x)
            })
            .collect();
        let s1: f64 = (0..n).map(|i| fb[i] * (fab[i] - fa[i])).sum::<f64>() / n as f64;
        let st: f64 = (0..n)
            .map(|i| (fa[i] - fab[i]) * (fa[i] - fab[i]))
            .sum::<f64>()
            / (2.0 * n as f64);
        if var > 0.0 {
            first[k] = s1 / var;
            total[k] = st / var;
        }
    }
    SobolIndices {
        first,
        total,
        evaluations: n * (d + 2),
    }
}
