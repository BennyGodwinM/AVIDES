//! Derivative helpers for black-box functions.

/// Fourth-order central difference of every output of `f` with respect to coordinate `i` of `x`.
/// Relative step `h` (about 1e-3 gives roughly 1e-10 accurate gradients for smooth models).
pub fn central4<F: FnMut(&[f64]) -> Vec<f64>>(f: &mut F, x: &[f64], i: usize, h: f64) -> Vec<f64> {
    let step = h * x[i].abs().max(1.0);
    let mut xp = x.to_vec();
    let mut at = |d: f64, f: &mut F| {
        xp[i] = x[i] + d;
        f(&xp)
    };
    let f1 = at(step, f);
    let m1 = at(-step, f);
    let f2 = at(2.0 * step, f);
    let m2 = at(-2.0 * step, f);
    (0..f1.len())
        .map(|k| (8.0 * (f1[k] - m1[k]) - (f2[k] - m2[k])) / (12.0 * step))
        .collect()
}

/// Jacobian (rows = outputs, columns = inputs) by fourth-order central differences.
pub fn jacobian<F: FnMut(&[f64]) -> Vec<f64>>(mut f: F, x: &[f64], h: f64) -> Vec<Vec<f64>> {
    let cols: Vec<Vec<f64>> = (0..x.len()).map(|i| central4(&mut f, x, i, h)).collect();
    let m = cols.first().map_or(0, Vec::len);
    (0..m)
        .map(|r| cols.iter().map(|c| c[r]).collect())
        .collect()
}
