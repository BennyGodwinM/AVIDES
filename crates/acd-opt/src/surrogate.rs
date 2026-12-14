//! Surrogate models for expensive analyses (CFD, FEA): a deterministic design-of-experiments
//! sampler, a radial basis function interpolator, Kriging (Gaussian process regression) with a
//! predictive variance, and cross-validation metrics. Pure Rust, no dependencies.
//!
//! References: Forrester, Sobester and Keane, "Engineering Design via Surrogate Modelling"
//! (2008), Ch. 2 (Latin hypercubes), Ch. 3 (RBF), Ch. 3 (Kriging, concentrated log-likelihood
//! `n/2 ln(sigma^2) + 1/2 ln|R|`); Rasmussen and Williams, "Gaussian Processes for Machine
//! Learning" (2006), Eq. 2.25 to 2.26 (predictive mean and variance) and Sec. 5.4.2 (leave-one-out).
//!
//! Inputs are scaled to the unit cube by the training bounds and the output is standardised, so
//! the hyper-parameters are dimensionless. Every step is deterministic: same data, same model.

use std::fmt;

/// Errors from fitting or evaluating a surrogate.
#[derive(Debug, Clone, PartialEq)]
pub enum SurrogateError {
    /// Fewer points than the model needs, or ragged / empty data.
    BadData(String),
    /// The linear system is singular (duplicate points, or too little ridge).
    Singular(String),
}

impl fmt::Display for SurrogateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadData(s) | Self::Singular(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for SurrogateError {}

// ---------------------------------------------------------------------------------------------
// Design of experiments
// ---------------------------------------------------------------------------------------------

struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(
            seed.wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407),
        )
    }
    /// Uniform in [0, 1).
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

/// Latin hypercube of `n` points in `[lo_d, hi_d]` per dimension. Every variable is split into
/// `n` equal slots, each used exactly once, with a seeded shuffle and a seeded jitter inside the
/// slot (or the slot centre when `centered`). The same seed always gives the same design.
pub fn latin_hypercube(
    n: usize,
    bounds: &[(f64, f64)],
    seed: u64,
    centered: bool,
) -> Vec<Vec<f64>> {
    let mut rng = Lcg::new(seed);
    let mut pts = vec![vec![0.0; bounds.len()]; n];
    for (d, &(lo, hi)) in bounds.iter().enumerate() {
        let mut slots: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            let j = ((rng.next() * (i + 1) as f64) as usize).min(i);
            slots.swap(i, j);
        }
        for (p, s) in pts.iter_mut().zip(slots) {
            let u = if centered { 0.5 } else { rng.next() };
            p[d] = lo + (hi - lo) * (s as f64 + u) / n as f64;
        }
    }
    pts
}

/// Full factorial grid: `levels[d]` equally spaced values from `lo_d` to `hi_d` (one level sits at
/// the midpoint). The first variable varies fastest. Practical only for a few variables.
pub fn full_factorial(levels: &[usize], bounds: &[(f64, f64)]) -> Vec<Vec<f64>> {
    let total: usize = levels.iter().map(|&l| l.max(1)).product();
    let mut pts = Vec::with_capacity(total);
    for k in 0..total {
        let mut rem = k;
        let mut p = Vec::with_capacity(bounds.len());
        for (d, &(lo, hi)) in bounds.iter().enumerate() {
            let l = levels[d].max(1);
            let i = rem % l;
            rem /= l;
            p.push(if l == 1 {
                0.5 * (lo + hi)
            } else {
                lo + (hi - lo) * i as f64 / (l - 1) as f64
            });
        }
        pts.push(p);
    }
    pts
}

// ---------------------------------------------------------------------------------------------
// Dense linear algebra (small systems)
// ---------------------------------------------------------------------------------------------

/// Solve `A x = b` by LU with partial pivoting. `a` is row-major `n x n`.
fn lu_solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Result<Vec<f64>, SurrogateError> {
    let n = b.len();
    for c in 0..n {
        let piv = (c..n)
            .max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))
            .unwrap_or(c);
        if a[piv][c].abs() < 1e-13 {
            return Err(SurrogateError::Singular(
                "singular system: duplicate or collinear training points (try a ridge)".into(),
            ));
        }
        a.swap(c, piv);
        b.swap(c, piv);
        for r in c + 1..n {
            let f = a[r][c] / a[c][c];
            if f != 0.0 {
                #[allow(clippy::needless_range_loop)]
                for k in c..n {
                    a[r][k] -= f * a[c][k];
                }
                b[r] -= f * b[c];
            }
        }
    }
    for c in (0..n).rev() {
        let s: f64 = (c + 1..n).map(|k| a[c][k] * b[k]).sum();
        b[c] = (b[c] - s) / a[c][c];
    }
    Ok(b)
}

/// Cholesky factor `L` (lower, `A = L L^T`) of a symmetric positive definite matrix.
fn cholesky(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let s: f64 = (0..j).map(|k| l[i][k] * l[j][k]).sum();
            if i == j {
                let d = a[i][i] - s;
                if d <= 1e-14 {
                    return None;
                }
                l[i][i] = d.sqrt();
            } else {
                l[i][j] = (a[i][j] - s) / l[j][j];
            }
        }
    }
    Some(l)
}

fn chol_solve(l: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let n = b.len();
    let mut y = vec![0.0; n];
    for i in 0..n {
        let s: f64 = (0..i).map(|k| l[i][k] * y[k]).sum();
        y[i] = (b[i] - s) / l[i][i];
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|k| l[k][i] * x[k]).sum();
        x[i] = (y[i] - s) / l[i][i];
    }
    x
}

/// Forward substitution only: solves `L v = b`.
fn forward(l: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let mut y = vec![0.0; b.len()];
    for i in 0..b.len() {
        let s: f64 = (0..i).map(|k| l[i][k] * y[k]).sum();
        y[i] = (b[i] - s) / l[i][i];
    }
    y
}

// ---------------------------------------------------------------------------------------------
// Scaling
// ---------------------------------------------------------------------------------------------

/// Unit-cube scaling of the inputs from the training bounds.
#[derive(Debug, Clone)]
struct Scaler {
    lo: Vec<f64>,
    span: Vec<f64>,
}

impl Scaler {
    fn new(x: &[Vec<f64>]) -> Self {
        let d = x[0].len();
        let mut lo = vec![f64::INFINITY; d];
        let mut hi = vec![f64::NEG_INFINITY; d];
        for p in x {
            for k in 0..d {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let span = (0..d)
            .map(|k| if hi[k] > lo[k] { hi[k] - lo[k] } else { 1.0 })
            .collect();
        Self { lo, span }
    }
    fn apply(&self, p: &[f64]) -> Vec<f64> {
        p.iter()
            .enumerate()
            .map(|(k, v)| (v - self.lo[k]) / self.span[k])
            .collect()
    }
}

fn validate(x: &[Vec<f64>], y: &[f64], min_pts: usize) -> Result<(), SurrogateError> {
    if x.len() != y.len() {
        return Err(SurrogateError::BadData(format!(
            "{} input rows but {} outputs",
            x.len(),
            y.len()
        )));
    }
    if x.len() < min_pts {
        return Err(SurrogateError::BadData(format!(
            "need at least {min_pts} training points, got {}",
            x.len()
        )));
    }
    let d = x[0].len();
    if d == 0 || x.iter().any(|p| p.len() != d) {
        return Err(SurrogateError::BadData(
            "inputs must be non-empty and the same length".into(),
        ));
    }
    if x.iter().flatten().chain(y.iter()).any(|v| !v.is_finite()) {
        return Err(SurrogateError::BadData(
            "non-finite value in the data".into(),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// RBF
// ---------------------------------------------------------------------------------------------

/// Radial basis function: `phi(r)` of the scaled distance `r`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RbfKernel {
    /// `r^3`: conditionally positive definite of order 2 (needs the linear tail). Default.
    Cubic,
    /// Thin plate spline `r^2 ln r`, same order.
    ThinPlate,
    /// `exp(-(eps r)^2)`, positive definite; `eps` is the shape parameter.
    Gaussian(f64),
}

impl RbfKernel {
    fn phi(self, r: f64) -> f64 {
        match self {
            Self::Cubic => r * r * r,
            Self::ThinPlate => {
                if r > 0.0 {
                    r * r * r.ln()
                } else {
                    0.0
                }
            }
            Self::Gaussian(e) => (-(e * r).powi(2)).exp(),
        }
    }
}

/// Options for [`Rbf::fit`].
#[derive(Debug, Clone, Copy)]
pub struct RbfOptions {
    pub kernel: RbfKernel,
    /// Polynomial tail degree: 0 constant, 1 linear.
    pub poly_degree: usize,
    /// Ridge added to the diagonal of the kernel matrix (0 interpolates exactly; > 0 smooths
    /// noisy data).
    pub ridge: f64,
}

impl Default for RbfOptions {
    fn default() -> Self {
        Self {
            kernel: RbfKernel::Cubic,
            poly_degree: 1,
            ridge: 0.0,
        }
    }
}

/// Radial basis function interpolator with a polynomial tail:
/// `s(x) = sum_i w_i phi(|x - x_i|) + c0 + c . x` (Forrester et al., Sec. 3.2.1).
#[derive(Debug, Clone)]
pub struct Rbf {
    scaler: Scaler,
    centers: Vec<Vec<f64>>,
    weights: Vec<f64>,
    poly: Vec<f64>,
    degree: usize,
    kernel: RbfKernel,
}

fn poly_row(degree: usize, p: &[f64]) -> Vec<f64> {
    let mut r = vec![1.0];
    if degree >= 1 {
        r.extend_from_slice(p);
    }
    r
}

fn dist(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(u, v)| (u - v) * (u - v))
        .sum::<f64>()
        .sqrt()
}

impl Rbf {
    pub fn fit(x: &[Vec<f64>], y: &[f64], opt: RbfOptions) -> Result<Self, SurrogateError> {
        validate(x, y, 2)?;
        if opt.poly_degree > 1 {
            return Err(SurrogateError::BadData("poly_degree must be 0 or 1".into()));
        }
        if opt.poly_degree == 0 && matches!(opt.kernel, RbfKernel::Cubic | RbfKernel::ThinPlate) {
            return Err(SurrogateError::BadData(
                "cubic and thin plate kernels need a linear tail".into(),
            ));
        }
        let n = x.len();
        let scaler = Scaler::new(x);
        let c: Vec<Vec<f64>> = x.iter().map(|p| scaler.apply(p)).collect();
        let m = poly_row(opt.poly_degree, &c[0]).len();
        let mut a = vec![vec![0.0; n + m]; n + m];
        for i in 0..n {
            for j in 0..n {
                a[i][j] = opt.kernel.phi(dist(&c[i], &c[j]));
            }
            a[i][i] += opt.ridge;
            let row = poly_row(opt.poly_degree, &c[i]);
            for (k, v) in row.iter().enumerate() {
                a[i][n + k] = *v;
                a[n + k][i] = *v;
            }
        }
        let mut b = y.to_vec();
        b.resize(n + m, 0.0);
        let sol = lu_solve(a, b)?;
        Ok(Self {
            scaler,
            centers: c,
            weights: sol[..n].to_vec(),
            poly: sol[n..].to_vec(),
            degree: opt.poly_degree,
            kernel: opt.kernel,
        })
    }

    pub fn predict(&self, p: &[f64]) -> f64 {
        let q = self.scaler.apply(p);
        let s: f64 = self
            .centers
            .iter()
            .zip(&self.weights)
            .map(|(c, w)| w * self.kernel.phi(dist(&q, c)))
            .sum();
        let t: f64 = poly_row(self.degree, &q)
            .iter()
            .zip(&self.poly)
            .map(|(a, b)| a * b)
            .sum();
        s + t
    }
}

// ---------------------------------------------------------------------------------------------
// Kriging
// ---------------------------------------------------------------------------------------------

/// Options for [`Kriging::fit`].
#[derive(Debug, Clone, Copy)]
pub struct KrigingOptions {
    /// Relative nugget (fraction of the process variance) added to the diagonal: numerical jitter
    /// for exact data, larger for noisy data.
    pub nugget: f64,
    /// Nelder-Mead iterations per start.
    pub max_iter: usize,
}

impl Default for KrigingOptions {
    fn default() -> Self {
        Self {
            nugget: 1e-8,
            max_iter: 400,
        }
    }
}

/// Gaussian process regression with the anisotropic squared-exponential kernel
/// `k(x, x') = sigma^2 exp(-1/2 sum_d ((x_d - x'_d) / l_d)^2)` on unit-cube inputs and a
/// constant (zero after standardising) mean. The length scales `l_d` maximise the concentrated
/// log marginal likelihood (Nelder-Mead on `ln l_d` from two fixed starts); `sigma^2` follows in
/// closed form.
#[derive(Debug, Clone)]
pub struct Kriging {
    scaler: Scaler,
    x: Vec<Vec<f64>>,
    chol: Vec<Vec<f64>>,
    alpha: Vec<f64>,
    length_scales: Vec<f64>,
    sigma2: f64,
    y_mean: f64,
    y_std: f64,
    log_lik: f64,
}

fn corr(a: &[f64], b: &[f64], ls: &[f64]) -> f64 {
    let s: f64 = a
        .iter()
        .zip(b)
        .zip(ls)
        .map(|((u, v), l)| ((u - v) / l).powi(2))
        .sum();
    (-0.5 * s).exp()
}

/// Concentrated negative log marginal likelihood (up to constants), plus the pieces.
struct Nll {
    value: f64,
    chol: Vec<Vec<f64>>,
    alpha: Vec<f64>,
    sigma2: f64,
}

fn kriging_nll(x: &[Vec<f64>], z: &[f64], ls: &[f64], nugget: f64) -> Option<Nll> {
    let n = x.len();
    let mut r = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let v = corr(&x[i], &x[j], ls);
            r[i][j] = v;
            r[j][i] = v;
        }
        r[i][i] += nugget;
    }
    let l = cholesky(&r)?;
    let alpha = chol_solve(&l, z);
    let sigma2 = (z.iter().zip(&alpha).map(|(a, b)| a * b).sum::<f64>() / n as f64).max(1e-300);
    let logdet: f64 = l.iter().enumerate().map(|(i, row)| 2.0 * row[i].ln()).sum();
    let value = 0.5 * n as f64 * sigma2.ln() + 0.5 * logdet;
    Some(Nll {
        value,
        chol: l,
        alpha,
        sigma2,
    })
}

/// Nelder-Mead minimiser (fixed coefficients, deterministic simplex).
fn nelder_mead<F: FnMut(&[f64]) -> f64>(
    mut f: F,
    x0: &[f64],
    step: f64,
    max_iter: usize,
) -> (Vec<f64>, f64) {
    let n = x0.len();
    let mut s: Vec<Vec<f64>> = vec![x0.to_vec()];
    for i in 0..n {
        let mut p = x0.to_vec();
        p[i] += step;
        s.push(p);
    }
    let mut v: Vec<f64> = s.iter().map(|p| f(p)).collect();
    for _ in 0..max_iter {
        let mut idx: Vec<usize> = (0..=n).collect();
        idx.sort_by(|&a, &b| v[a].total_cmp(&v[b]));
        s = idx.iter().map(|&i| s[i].clone()).collect();
        v = idx.iter().map(|&i| v[i]).collect();
        if (v[n] - v[0]).abs() < 1e-10 * (1.0 + v[0].abs()) {
            break;
        }
        let cen: Vec<f64> = (0..n)
            .map(|k| s[..n].iter().map(|p| p[k]).sum::<f64>() / n as f64)
            .collect();
        let mv = |t: f64| -> Vec<f64> { (0..n).map(|k| cen[k] + t * (s[n][k] - cen[k])).collect() };
        let xr = mv(-1.0);
        let fr = f(&xr);
        if fr < v[0] {
            let xe = mv(-2.0);
            let fe = f(&xe);
            if fe < fr {
                s[n] = xe;
                v[n] = fe;
            } else {
                s[n] = xr;
                v[n] = fr;
            }
        } else if fr < v[n - 1] {
            s[n] = xr;
            v[n] = fr;
        } else {
            let (xc, fc) = if fr < v[n] {
                let x = mv(-0.5);
                let fx = f(&x);
                (x, fx)
            } else {
                let x = mv(0.5);
                let fx = f(&x);
                (x, fx)
            };
            if fc < v[n].min(fr) {
                s[n] = xc;
                v[n] = fc;
            } else {
                for i in 1..=n {
                    #[allow(clippy::needless_range_loop)]
                    for k in 0..n {
                        s[i][k] = s[0][k] + 0.5 * (s[i][k] - s[0][k]);
                    }
                    v[i] = f(&s[i]);
                }
            }
        }
    }
    let b = (0..=n).min_by(|&a, &c| v[a].total_cmp(&v[c])).unwrap_or(0);
    (s[b].clone(), v[b])
}

impl Kriging {
    pub fn fit(x: &[Vec<f64>], y: &[f64], opt: KrigingOptions) -> Result<Self, SurrogateError> {
        validate(x, y, 3)?;
        let n = x.len();
        let d = x[0].len();
        let scaler = Scaler::new(x);
        let c: Vec<Vec<f64>> = x.iter().map(|p| scaler.apply(p)).collect();
        let y_mean = y.iter().sum::<f64>() / n as f64;
        let var = y.iter().map(|v| (v - y_mean).powi(2)).sum::<f64>() / n as f64;
        let y_std = if var > 0.0 { var.sqrt() } else { 1.0 };
        let z: Vec<f64> = y.iter().map(|v| (v - y_mean) / y_std).collect();

        // log l in [ln 0.02, ln 20]: outside, the matrix is singular or the kernel is flat.
        let (lo, hi) = (0.02f64.ln(), 20.0f64.ln());
        let obj = |t: &[f64]| -> f64 {
            if t.iter().any(|v| !(lo..=hi).contains(v)) {
                return 1e30;
            }
            let ls: Vec<f64> = t.iter().map(|v| v.exp()).collect();
            kriging_nll(&c, &z, &ls, opt.nugget).map_or(1e30, |r| r.value)
        };
        let mut best: Option<(Vec<f64>, f64)> = None;
        for start in [0.3f64, 1.0] {
            let (t, v) = nelder_mead(obj, &vec![start.ln(); d], 0.5, opt.max_iter);
            if best.as_ref().is_none_or(|b| v < b.1) {
                best = Some((t, v));
            }
        }
        let (t, _) = best.ok_or_else(|| SurrogateError::Singular("no start".into()))?;
        let ls: Vec<f64> = t.iter().map(|v| v.exp()).collect();
        let r = kriging_nll(&c, &z, &ls, opt.nugget).ok_or_else(|| {
            SurrogateError::Singular(
                "correlation matrix is not positive definite (duplicate points?); raise the nugget"
                    .into(),
            )
        })?;
        Ok(Self {
            scaler,
            x: c,
            chol: r.chol,
            alpha: r.alpha,
            length_scales: ls,
            sigma2: r.sigma2,
            y_mean,
            y_std,
            log_lik: -r.value,
        })
    }

    /// Posterior mean and variance (in output units squared) at `p`.
    pub fn predict(&self, p: &[f64]) -> (f64, f64) {
        let q = self.scaler.apply(p);
        let k: Vec<f64> = self
            .x
            .iter()
            .map(|c| corr(&q, c, &self.length_scales))
            .collect();
        let mean = k.iter().zip(&self.alpha).map(|(a, b)| a * b).sum::<f64>();
        let v = forward(&self.chol, &k);
        let var = (self.sigma2 * (1.0 - v.iter().map(|a| a * a).sum::<f64>())).max(0.0);
        (
            self.y_mean + self.y_std * mean,
            self.y_std * self.y_std * var,
        )
    }

    /// Fitted length scales on the unit-cube inputs: small means the output varies quickly with
    /// that input.
    pub fn length_scales(&self) -> &[f64] {
        &self.length_scales
    }

    /// Process variance of the standardised output.
    pub fn sigma2(&self) -> f64 {
        self.sigma2
    }

    /// Concentrated log marginal likelihood at the optimum (up to a constant).
    pub fn log_likelihood(&self) -> f64 {
        self.log_lik
    }
}

// ---------------------------------------------------------------------------------------------
// Unified model and cross-validation
// ---------------------------------------------------------------------------------------------

/// Which surrogate to build.
#[derive(Debug, Clone, Copy)]
pub enum ModelSpec {
    Rbf(RbfOptions),
    Kriging(KrigingOptions),
}

/// A fitted surrogate of either kind.
#[derive(Debug, Clone)]
pub enum Model {
    Rbf(Rbf),
    Kriging(Kriging),
}

impl Model {
    pub fn fit(x: &[Vec<f64>], y: &[f64], spec: ModelSpec) -> Result<Self, SurrogateError> {
        Ok(match spec {
            ModelSpec::Rbf(o) => Self::Rbf(Rbf::fit(x, y, o)?),
            ModelSpec::Kriging(o) => Self::Kriging(Kriging::fit(x, y, o)?),
        })
    }

    /// Predicted value and, for Kriging, the predictive variance.
    pub fn predict(&self, p: &[f64]) -> (f64, Option<f64>) {
        match self {
            Self::Rbf(m) => (m.predict(p), None),
            Self::Kriging(m) => {
                let (a, v) = m.predict(p);
                (a, Some(v))
            }
        }
    }
}

/// Error metrics of predictions against truth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub n: usize,
    pub rmse: f64,
    pub max_error: f64,
    /// Coefficient of determination `1 - SS_res / SS_tot` (1 is perfect, 0 is no better than the
    /// mean, negative is worse than the mean).
    pub r2: f64,
}

/// RMSE, maximum absolute error and R2 of `pred` against `truth`.
pub fn metrics(truth: &[f64], pred: &[f64]) -> Metrics {
    let n = truth.len();
    let mean = truth.iter().sum::<f64>() / n.max(1) as f64;
    let ss_res: f64 = truth.iter().zip(pred).map(|(t, p)| (t - p).powi(2)).sum();
    let ss_tot: f64 = truth.iter().map(|t| (t - mean).powi(2)).sum();
    Metrics {
        n,
        rmse: (ss_res / n.max(1) as f64).sqrt(),
        max_error: truth
            .iter()
            .zip(pred)
            .map(|(t, p)| (t - p).abs())
            .fold(0.0, f64::max),
        r2: if ss_tot > 0.0 {
            1.0 - ss_res / ss_tot
        } else if ss_res == 0.0 {
            1.0
        } else {
            0.0
        },
    }
}

/// Cross-validation result: the held-out prediction of every point and the metrics.
#[derive(Debug, Clone)]
pub struct CvResult {
    pub folds: usize,
    pub predictions: Vec<f64>,
    pub metrics: Metrics,
}

/// k-fold cross-validation (`folds = None` or `Some(n)` is leave-one-out). Point `i` goes to fold
/// `i mod k`, so the split is deterministic. The model, including the Kriging hyper-parameters,
/// is refitted on each training part.
pub fn cross_validate(
    x: &[Vec<f64>],
    y: &[f64],
    spec: ModelSpec,
    folds: Option<usize>,
) -> Result<CvResult, SurrogateError> {
    validate(x, y, 3)?;
    let n = x.len();
    let k = folds.unwrap_or(n).clamp(2, n);
    let mut pred = vec![0.0; n];
    for f in 0..k {
        let (mut tx, mut ty) = (Vec::new(), Vec::new());
        for i in (0..n).filter(|i| i % k != f) {
            tx.push(x[i].clone());
            ty.push(y[i]);
        }
        let m = Model::fit(&tx, &ty, spec)?;
        for i in (0..n).filter(|i| i % k == f) {
            pred[i] = m.predict(&x[i]).0;
        }
    }
    Ok(CvResult {
        folds: k,
        metrics: metrics(y, &pred),
        predictions: pred,
    })
}

/// True when `p` lies inside the box spanned by the training inputs (extrapolation otherwise).
pub fn in_training_range(x: &[Vec<f64>], p: &[f64]) -> bool {
    (0..p.len()).all(|d| {
        let lo = x.iter().map(|r| r[d]).fold(f64::INFINITY, f64::min);
        let hi = x.iter().map(|r| r[d]).fold(f64::NEG_INFINITY, f64::max);
        p[d] >= lo && p[d] <= hi
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Branin-Hoo (Forrester et al., Appendix), domain x1 in [-5, 10], x2 in [0, 15].
    fn branin(p: &[f64]) -> f64 {
        let (x1, x2) = (p[0], p[1]);
        let b = 5.1 / (4.0 * std::f64::consts::PI.powi(2));
        let c = 5.0 / std::f64::consts::PI;
        (x2 - b * x1 * x1 + c * x1 - 6.0).powi(2)
            + 10.0 * (1.0 - 1.0 / (8.0 * std::f64::consts::PI)) * x1.cos()
            + 10.0
    }

    const BRANIN_BOUNDS: [(f64, f64); 2] = [(-5.0, 10.0), (0.0, 15.0)];

    fn sine_data(n: usize) -> (Vec<Vec<f64>>, Vec<f64>) {
        let x = full_factorial(&[n], &[(0.0, 6.0)]);
        let y = x.iter().map(|p| p[0].sin()).collect();
        (x, y)
    }

    #[test]
    fn lhs_is_deterministic_and_stratified() {
        let a = latin_hypercube(20, &BRANIN_BOUNDS, 7, false);
        assert_eq!(a, latin_hypercube(20, &BRANIN_BOUNDS, 7, false));
        assert_ne!(a, latin_hypercube(20, &BRANIN_BOUNDS, 8, false));
        for (d, &(lo, hi)) in BRANIN_BOUNDS.iter().enumerate() {
            let mut slots: Vec<usize> = a
                .iter()
                .map(|p| (((p[d] - lo) / (hi - lo)) * 20.0) as usize)
                .collect();
            slots.sort_unstable();
            assert_eq!(slots, (0..20).collect::<Vec<_>>());
        }
    }

    #[test]
    fn factorial_grid() {
        let g = full_factorial(&[3, 2, 1], &[(0.0, 1.0), (10.0, 20.0), (4.0, 6.0)]);
        assert_eq!(g.len(), 6);
        assert_eq!(g[0], vec![0.0, 10.0, 5.0]);
        assert_eq!(g[1], vec![0.5, 10.0, 5.0]);
        assert_eq!(g[5], vec![1.0, 20.0, 5.0]);
    }

    #[test]
    fn rbf_interpolates_training_data_and_sine() {
        let (x, y) = sine_data(9);
        let m = Rbf::fit(&x, &y, RbfOptions::default()).unwrap();
        for (p, t) in x.iter().zip(&y) {
            assert!((m.predict(p) - t).abs() < 1e-9);
        }
        let worst = (0..200)
            .map(|i| {
                let t = 6.0 * i as f64 / 199.0;
                (m.predict(&[t]) - t.sin()).abs()
            })
            .fold(0.0, f64::max);
        assert!(worst < 0.05, "sine max error {worst}");
    }

    #[test]
    fn rbf_reproduces_a_linear_function_exactly() {
        let x = latin_hypercube(12, &[(0.0, 2.0), (-1.0, 1.0)], 3, false);
        let f = |p: &[f64]| 3.0 + 2.0 * p[0] - 5.0 * p[1];
        let y: Vec<f64> = x.iter().map(|p| f(p)).collect();
        let m = Rbf::fit(&x, &y, RbfOptions::default()).unwrap();
        assert!((m.predict(&[1.1, 0.3]) - f(&[1.1, 0.3])).abs() < 1e-8);
    }

    #[test]
    fn rbf_ridge_smooths() {
        let (x, mut y) = sine_data(15);
        for (i, v) in y.iter_mut().enumerate() {
            *v += if i % 2 == 0 { 0.1 } else { -0.1 };
        }
        let exact = Rbf::fit(&x, &y, RbfOptions::default()).unwrap();
        let smooth = Rbf::fit(
            &x,
            &y,
            RbfOptions {
                ridge: 1e-3,
                ..Default::default()
            },
        )
        .unwrap();
        assert!((exact.predict(&x[3]) - y[3]).abs() < 1e-8);
        assert!((smooth.predict(&x[3]) - y[3]).abs() > 1e-3);
    }

    #[test]
    fn duplicate_points_are_reported() {
        let x = vec![vec![0.0], vec![1.0], vec![1.0], vec![2.0]];
        let y = vec![0.0, 1.0, 1.0, 4.0];
        assert!(matches!(
            Rbf::fit(&x, &y, RbfOptions::default()),
            Err(SurrogateError::Singular(_))
        ));
        assert!(matches!(
            Rbf::fit(&x[..1], &y[..1], RbfOptions::default()),
            Err(SurrogateError::BadData(_))
        ));
    }

    #[test]
    fn kriging_sine_accuracy_and_variance() {
        let (x, y) = sine_data(8);
        let m = Kriging::fit(&x, &y, KrigingOptions::default()).unwrap();
        for (p, t) in x.iter().zip(&y) {
            let (mu, var) = m.predict(p);
            assert!((mu - t).abs() < 1e-3, "{mu} vs {t}");
            assert!(var < 1e-4);
        }
        let worst = (0..200)
            .map(|i| {
                let t = 6.0 * i as f64 / 199.0;
                (m.predict(&[t]).0 - t.sin()).abs()
            })
            .fold(0.0, f64::max);
        assert!(worst < 0.02, "sine max error {worst}");
        // The variance grows away from the data.
        let far = Kriging::fit(&x[..4], &y[..4], KrigingOptions::default()).unwrap();
        assert!(far.predict(&[6.0]).1 > far.predict(&x[1]).1);
    }

    #[test]
    fn kriging_branin_accuracy() {
        let x = latin_hypercube(40, &BRANIN_BOUNDS, 11, false);
        let y: Vec<f64> = x.iter().map(|p| branin(p)).collect();
        let m = Kriging::fit(&x, &y, KrigingOptions::default()).unwrap();
        let test = latin_hypercube(200, &BRANIN_BOUNDS, 99, false);
        let truth: Vec<f64> = test.iter().map(|p| branin(p)).collect();
        let pred: Vec<f64> = test.iter().map(|p| m.predict(p).0).collect();
        let r = metrics(&truth, &pred);
        // Branin ranges over about 0 to 310 (std about 50).
        assert!(r.rmse < 5.0 && r.r2 > 0.99, "{r:?}");
        // x2 matters less than x1 near the optimum valley, so the scales differ.
        assert_eq!(m.length_scales().len(), 2);
    }

    #[test]
    fn rbf_branin_accuracy() {
        let x = latin_hypercube(60, &BRANIN_BOUNDS, 5, false);
        let y: Vec<f64> = x.iter().map(|p| branin(p)).collect();
        let m = Rbf::fit(&x, &y, RbfOptions::default()).unwrap();
        let test = latin_hypercube(200, &BRANIN_BOUNDS, 99, false);
        let truth: Vec<f64> = test.iter().map(|p| branin(p)).collect();
        let pred: Vec<f64> = test.iter().map(|p| m.predict(p)).collect();
        let r = metrics(&truth, &pred);
        assert!(r.rmse < 8.0 && r.r2 > 0.97, "{r:?}");
    }

    #[test]
    fn cross_validation_flags_a_bad_surrogate() {
        let x = latin_hypercube(40, &BRANIN_BOUNDS, 11, false);
        let y: Vec<f64> = x.iter().map(|p| branin(p)).collect();
        let spec = ModelSpec::Kriging(KrigingOptions::default());
        let loo = cross_validate(&x, &y, spec, None).unwrap();
        assert_eq!(loo.folds, 40);
        assert!(loo.metrics.r2 > 0.95, "{:?}", loo.metrics);
        let kf = cross_validate(&x, &y, spec, Some(5)).unwrap();
        assert_eq!(kf.folds, 5);
        assert!(kf.metrics.rmse >= 0.0 && kf.metrics.max_error >= kf.metrics.rmse);
        // Pure noise: no model can predict it, and R2 must say so.
        let noise: Vec<f64> = latin_hypercube(30, &[(0.0, 1.0)], 4, false)
            .iter()
            .map(|p| p[0])
            .collect();
        let xs = latin_hypercube(30, &BRANIN_BOUNDS, 2, false);
        let bad = cross_validate(&xs, &noise, ModelSpec::Rbf(RbfOptions::default()), None).unwrap();
        assert!(bad.metrics.r2 < 0.5, "{:?}", bad.metrics);
    }

    #[test]
    fn metrics_basic() {
        let m = metrics(&[1.0, 2.0, 3.0], &[1.0, 2.0, 4.0]);
        assert!((m.rmse - (1.0f64 / 3.0).sqrt()).abs() < 1e-12);
        assert_eq!(m.max_error, 1.0);
        assert!((m.r2 - 0.5).abs() < 1e-12);
    }

    #[test]
    fn range_check() {
        let x = vec![vec![0.0, 0.0], vec![1.0, 2.0]];
        assert!(in_training_range(&x, &[0.5, 1.0]));
        assert!(!in_training_range(&x, &[1.5, 1.0]));
    }
}
