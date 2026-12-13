//! Deterministic sampling: Monte Carlo and Latin hypercube, with Gaussian-copula correlation.
//!
//! Every random number is a pure function of `(seed, sample index, dimension)`, so a run gives the
//! same samples on any number of threads and in any order of evaluation.

use crate::dist::{norm_cdf, norm_inv, Dist};
use crate::spec::{Sampling, SpecError, UncertaintySpec};

/// SplitMix64 finaliser: a strong 64-bit mixing function.
#[inline]
pub fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Uniform in the open interval (0, 1) from `(seed, stream, k)`.
#[inline]
pub fn unit(seed: u64, stream: u64, k: u64) -> f64 {
    let h = mix(mix(seed ^ mix(stream)) ^ k.wrapping_mul(0xD1B5_4A32_D192_ED03));
    ((h >> 11) as f64 + 0.5) / (1u64 << 53) as f64
}

/// Lower-triangular Cholesky factor of the correlation matrix of the spec's inputs; `None` when
/// there are no correlations (identity).
pub fn cholesky_for(spec: &UncertaintySpec) -> Result<Option<Vec<Vec<f64>>>, SpecError> {
    if spec.correlations.is_empty() {
        return Ok(None);
    }
    let d = spec.inputs.len();
    let mut r = vec![vec![0.0; d]; d];
    for (i, row) in r.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    let idx = |n: &str| spec.inputs.iter().position(|i| i.name == n);
    for c in &spec.correlations {
        let (Some(i), Some(j)) = (idx(&c.a), idx(&c.b)) else {
            return Err(SpecError::Invalid(format!(
                "correlation {} / {} refers to an unknown input",
                c.a, c.b
            )));
        };
        if r[i][j] != 0.0 {
            return Err(SpecError::Invalid(format!(
                "correlation {} / {} is given twice",
                c.a, c.b
            )));
        }
        r[i][j] = c.rho;
        r[j][i] = c.rho;
    }
    let mut l = vec![vec![0.0; d]; d];
    for i in 0..d {
        for j in 0..=i {
            let s: f64 = (0..j).map(|k| l[i][k] * l[j][k]).sum();
            if i == j {
                let v = r[i][i] - s;
                if !(v > 1e-10) {
                    return Err(SpecError::Invalid(
                        "the correlation matrix is not positive definite (the stated correlations contradict each other)"
                            .into(),
                    ));
                }
                l[i][i] = v.sqrt();
            } else {
                l[i][j] = (r[i][j] - s) / l[j][j];
            }
        }
    }
    Ok(Some(l))
}

/// Matrix of independent uniforms `u[i * d + k]` in (0, 1) for `n` samples and `d` dimensions.
pub fn uniforms(method: Sampling, seed: u64, n: usize, d: usize) -> Vec<f64> {
    let mut u = vec![0.0; n * d];
    match method {
        Sampling::MonteCarlo => {
            for i in 0..n {
                for k in 0..d {
                    u[i * d + k] = unit(seed, i as u64, k as u64);
                }
            }
        }
        Sampling::Lhs => {
            // One random permutation of the n strata per dimension (Fisher-Yates driven by the
            // counter hash), with a random point inside each stratum.
            for k in 0..d {
                let mut perm: Vec<usize> = (0..n).collect();
                for i in (1..n).rev() {
                    let j = (unit(seed, 1 << 40 | k as u64, i as u64) * (i + 1) as f64) as usize;
                    perm.swap(i, j.min(i));
                }
                for i in 0..n {
                    let jitter = unit(seed, 2 << 40 | k as u64, i as u64);
                    u[i * d + k] = (perm[i] as f64 + jitter) / n as f64;
                }
            }
        }
    }
    u
}

/// Map independent uniforms to correlated uniforms through the Gaussian copula (in place per row).
pub fn correlate_row(row: &mut [f64], chol: &[Vec<f64>]) {
    let d = row.len();
    let z: Vec<f64> = row.iter().map(|&u| norm_inv(u)).collect();
    for i in 0..d {
        let s: f64 = (0..=i).map(|k| chol[i][k] * z[k]).sum();
        row[i] = norm_cdf(s).clamp(1e-12, 1.0 - 1e-12);
    }
}

/// Parameter values for every sample: `x[i * d + k]`, plus the (possibly correlated) uniforms.
pub struct SampleSet {
    pub n: usize,
    pub d: usize,
    pub x: Vec<f64>,
    pub u: Vec<f64>,
}

impl SampleSet {
    pub fn row(&self, i: usize) -> &[f64] {
        &self.x[i * self.d..(i + 1) * self.d]
    }
}

pub fn draw(
    spec: &UncertaintySpec,
    dists: &[Dist],
    n: usize,
    seed: u64,
) -> Result<SampleSet, SpecError> {
    let d = dists.len();
    let mut u = uniforms(spec.sampling, seed, n, d);
    if let Some(l) = cholesky_for(spec)? {
        for i in 0..n {
            correlate_row(&mut u[i * d..(i + 1) * d], &l);
        }
    }
    let mut x = vec![0.0; n * d];
    for i in 0..n {
        for k in 0..d {
            x[i * d + k] = dists[k].inv(u[i * d + k]);
        }
    }
    Ok(SampleSet { n, d, x, u })
}
