//! NACA 4-digit airfoil generator and thin-airfoil camber selection.
//!
//! Airfoil selection here is analytic: thickness from the Korn/Mach rule (see `design`), camber
//! from the design lift coefficient by thin-airfoil theory. The chosen section is a NACA 4-digit
//! (Abbott and von Doenhoff thickness distribution, closed trailing edge). Real airfoil files and
//! XFOIL polars come from the tools tab; this gives a consistent starting geometry.

use std::f64::consts::PI;

/// Half thickness (fraction of chord) of a NACA 4-digit section at `x` (0..1), thickness ratio `t`,
/// closed trailing edge.
pub fn half_thickness(x: f64, t: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    5.0 * t
        * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
            - 0.1036 * x.powi(4))
}

/// Camber line height and slope for NACA 4-digit camber `m` at position `p`.
pub fn camber_line(x: f64, m: f64, p: f64) -> (f64, f64) {
    if m.abs() < 1e-9 || p <= 0.0 {
        return (0.0, 0.0);
    }
    if x < p {
        (
            m / (p * p) * (2.0 * p * x - x * x),
            2.0 * m / (p * p) * (p - x),
        )
    } else {
        (
            m / ((1.0 - p).powi(2)) * ((1.0 - 2.0 * p) + 2.0 * p * x - x * x),
            2.0 * m / ((1.0 - p).powi(2)) * (p - x),
        )
    }
}

/// Section lift coefficient at zero angle of attack from thin-airfoil theory,
/// `cl0 = -2 pi alpha_L0`, `alpha_L0 = -(1/pi) integral dz/dx (cos(theta) - 1) dtheta`.
pub fn cl_at_zero_alpha(m: f64, p: f64) -> f64 {
    let n = 2000;
    let mut a = 0.0;
    for i in 0..n {
        let th = (i as f64 + 0.5) / n as f64 * PI;
        let x = 0.5 * (1.0 - th.cos());
        let (_, s) = camber_line(x, m, p);
        a += s * (th.cos() - 1.0) * PI / n as f64;
    }
    let alpha_l0 = -a / PI;
    -2.0 * PI * alpha_l0
}

/// Camber fraction giving `cl_design` at zero angle of attack, camber at 40 % chord, limited to 6 %.
pub fn camber_for_cl(cl_design: f64) -> (f64, f64) {
    let p = 0.4;
    let unit = cl_at_zero_alpha(0.01, p);
    let m = (cl_design / unit * 0.01).clamp(0.0, 0.06);
    (m, p)
}

/// Closed airfoil outline, trailing edge (upper) -> leading edge -> trailing edge (lower), as
/// `[x, z]` in chord units. `n` points per side, cosine spacing.
pub fn outline(t: f64, m: f64, p: f64, n: usize) -> Vec<[f64; 2]> {
    let xs: Vec<f64> = (0..=n)
        .map(|i| 0.5 * (1.0 - (PI * i as f64 / n as f64).cos()))
        .collect();
    let pt = |x: f64, upper: bool| {
        let yt = half_thickness(x, t);
        let (yc, dy) = camber_line(x, m, p);
        let th = dy.atan();
        if upper {
            [x - yt * th.sin(), yc + yt * th.cos()]
        } else {
            [x + yt * th.sin(), yc - yt * th.cos()]
        }
    };
    let mut v: Vec<[f64; 2]> = xs.iter().rev().map(|&x| pt(x, true)).collect();
    v.extend(xs.iter().skip(1).map(|&x| pt(x, false)));
    v
}

/// NACA designation string, e.g. "NACA 2412".
pub fn designation(t: f64, m: f64, p: f64) -> String {
    format!(
        "NACA {}{}{:02}",
        (m * 100.0).round() as i32,
        (p * 10.0).round() as i32,
        (t * 100.0).round() as i32
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn naca2412_cl0() {
        // NACA 2412: alpha_L0 is about -2.0 deg (thin-airfoil theory -2.07 deg), so cl0 about 0.23-0.25.
        let cl0 = cl_at_zero_alpha(0.02, 0.4);
        assert!((cl0 - 0.23).abs() < 0.05, "{cl0}");
    }
    #[test]
    fn thickness_max_at_30_percent() {
        let t = half_thickness(0.3, 0.12);
        assert!((t - 0.06).abs() < 0.0005, "{t}");
    }
    #[test]
    fn camber_roundtrip() {
        let (m, p) = camber_for_cl(0.4);
        assert!((cl_at_zero_alpha(m, p) - 0.4).abs() < 0.01);
    }
}
