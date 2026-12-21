//! A drag polar taken from a CFD run (the SU2 tool) and used as the sizing polar.
//!
//! `[aero_cfd]` replaces `aero.cd0` and `aero.k1` (and wins over `[aero_buildup]`); the lift
//! limits, `k2` and the takeoff flap drag still come from `[aero]`. The values are the output
//! of `acd tools run su2` (keys `cd0` and `k1`), so a CFD result is carried into the constraint
//! diagram and the optimizer without retyping.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AeroCfd {
    /// Zero-lift drag coefficient from the CFD polar.
    pub cd0: f64,
    /// Induced-drag factor k1 (CD = cd0 + k1 CL^2).
    pub k1: f64,
    /// Lift-curve slope per degree, recorded for reference.
    #[serde(default)]
    pub cl_alpha_per_deg: Option<f64>,
    /// Free text: which run produced the numbers.
    #[serde(default)]
    pub source: String,
    /// Quadratic response surface of cd0 and k1 over wing geometry, fitted from a CFD design of
    /// experiments (`acd tools su2-doe`). Used by the optimizer when wing geometry varies.
    #[serde(default)]
    pub surrogate: Option<Surrogate>,
}

impl AeroCfd {
    /// Notes for the result: the CFD polar replaces `[aero]` and `[aero_buildup]`, and absolute CD0
    /// from the CFD tools is not validated (PH-VAL-01). The NACA 0012 check at M 0.15, Re 6e6 gives
    /// CD 0.00809 (NASA Turbulence Modeling Resource, SST); the OpenFOAM tool missed it by 11 % or
    /// more (docs/external-tools/index.md), and an Euler run has no skin friction at all.
    pub fn notes(&self) -> Vec<String> {
        let src = if self.source.trim().is_empty() {
            "no source recorded".to_string()
        } else {
            format!("source: {}", self.source.trim())
        };
        let mut v = vec![format!(
            "The drag polar comes from a CFD run ({src}) and replaces [aero] and [aero_buildup]. Absolute CD0 from the CFD tools is not validated (the OpenFOAM tool misses the NASA NACA 0012 CD of 0.00809 by 11 % or more); use it to compare designs, not as an absolute drag level."
        )];
        let low = self.source.to_lowercase();
        if low.contains("euler") && !low.contains("friction") {
            v.push("This polar looks like an Euler run without a skin-friction add-on, so its CD0 leaves out friction drag and is too low.".to_string());
        }
        v
    }
}

/// Quadratic response surface in normalised coordinates `u = 2 (x - lo) / (hi - lo) - 1`.
/// Terms, in order: 1, u1..un, u1^2..un^2, then the cross terms u_i u_j (i < j).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Surrogate {
    /// Geometry variable names, in order (`aspect_ratio`, `sweep`, `thickness`).
    pub vars: Vec<String>,
    pub lo: Vec<f64>,
    pub hi: Vec<f64>,
    pub cd0_coeffs: Vec<f64>,
    pub k1_coeffs: Vec<f64>,
    /// Training points and the RMS error of the fit, for the report.
    #[serde(default)]
    pub points: usize,
    #[serde(default)]
    pub rms_cd0: f64,
    #[serde(default)]
    pub rms_k1: f64,
}

/// Number of terms of a full quadratic in `n` variables.
pub fn n_terms(n: usize) -> usize {
    1 + 2 * n + n * (n - 1) / 2
}

fn terms(u: &[f64]) -> Vec<f64> {
    let n = u.len();
    let mut t = Vec::with_capacity(n_terms(n));
    t.push(1.0);
    t.extend_from_slice(u);
    t.extend(u.iter().map(|x| x * x));
    for i in 0..n {
        for j in i + 1..n {
            t.push(u[i] * u[j]);
        }
    }
    t
}

impl Surrogate {
    fn normalise(&self, x: &[f64]) -> Vec<f64> {
        x.iter()
            .zip(self.lo.iter().zip(&self.hi))
            .map(|(x, (lo, hi))| 2.0 * (x - lo) / (hi - lo) - 1.0)
            .collect()
    }

    /// (cd0, k1) at a geometry point (not clamped; see `inside`).
    pub fn eval(&self, x: &[f64]) -> (f64, f64) {
        let t = terms(&self.normalise(x));
        let dot = |c: &[f64]| c.iter().zip(&t).map(|(a, b)| a * b).sum::<f64>();
        (dot(&self.cd0_coeffs), dot(&self.k1_coeffs))
    }

    /// True when the point lies inside the training ranges.
    pub fn inside(&self, x: &[f64]) -> bool {
        x.iter()
            .zip(self.lo.iter().zip(&self.hi))
            .all(|(x, (lo, hi))| x >= lo && x <= hi)
    }

    pub fn validate(&self) -> Result<(), String> {
        let n = self.vars.len();
        if n == 0 || self.lo.len() != n || self.hi.len() != n {
            return Err("[aero_cfd.surrogate] vars, lo and hi must have the same length".into());
        }
        if self.lo.iter().zip(&self.hi).any(|(l, h)| h <= l) {
            return Err("[aero_cfd.surrogate] needs lo < hi for every variable".into());
        }
        let m = n_terms(n);
        if self.cd0_coeffs.len() != m || self.k1_coeffs.len() != m {
            return Err(format!(
                "[aero_cfd.surrogate] needs {m} coefficients per response for {n} variables"
            ));
        }
        Ok(())
    }

    /// Least-squares fit of both responses. `points` are `(x, cd0, k1)`; at least as many
    /// points as terms are needed.
    pub fn fit(
        vars: &[&str],
        lo: &[f64],
        hi: &[f64],
        points: &[(Vec<f64>, f64, f64)],
    ) -> Result<Surrogate, String> {
        let n = vars.len();
        let m = n_terms(n);
        if points.len() < m {
            return Err(format!(
                "a quadratic surrogate in {n} variables needs at least {m} CFD points, got {}",
                points.len()
            ));
        }
        let mut s = Surrogate {
            vars: vars.iter().map(|v| v.to_string()).collect(),
            lo: lo.to_vec(),
            hi: hi.to_vec(),
            cd0_coeffs: vec![],
            k1_coeffs: vec![],
            points: points.len(),
            rms_cd0: 0.0,
            rms_k1: 0.0,
        };
        s.validate_ranges()?;
        let rows: Vec<Vec<f64>> = points
            .iter()
            .map(|(x, _, _)| terms(&s.normalise(x)))
            .collect();
        let solve = |y: Vec<f64>| -> Result<Vec<f64>, String> {
            // normal equations with a whisper of ridge so a degenerate design still solves
            let mut a = vec![vec![0.0; m]; m];
            let mut b = vec![0.0; m];
            for (r, yi) in rows.iter().zip(&y) {
                for i in 0..m {
                    b[i] += r[i] * yi;
                    for j in 0..m {
                        a[i][j] += r[i] * r[j];
                    }
                }
            }
            for (i, row) in a.iter_mut().enumerate() {
                row[i] += 1e-10;
            }
            gauss(a, b)
        };
        s.cd0_coeffs = solve(points.iter().map(|p| p.1).collect())?;
        s.k1_coeffs = solve(points.iter().map(|p| p.2).collect())?;
        let (mut e0, mut e1) = (0.0, 0.0);
        for (x, c, k) in points {
            let (pc, pk) = s.eval(x);
            e0 += (pc - c).powi(2);
            e1 += (pk - k).powi(2);
        }
        s.rms_cd0 = (e0 / points.len() as f64).sqrt();
        s.rms_k1 = (e1 / points.len() as f64).sqrt();
        Ok(s)
    }

    fn validate_ranges(&self) -> Result<(), String> {
        if self.lo.len() != self.vars.len() || self.hi.len() != self.vars.len() {
            return Err("lo and hi must match the variables".into());
        }
        if self.lo.iter().zip(&self.hi).any(|(l, h)| h <= l) {
            return Err("every range needs lo < hi".into());
        }
        Ok(())
    }
}

fn gauss(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Result<Vec<f64>, String> {
    let n = b.len();
    for c in 0..n {
        let piv = (c..n)
            .max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))
            .ok_or("empty system")?;
        if a[piv][c].abs() < 1e-14 {
            return Err("the CFD design points are degenerate (singular fit)".into());
        }
        a.swap(c, piv);
        b.swap(c, piv);
        for r in c + 1..n {
            let f = a[r][c] / a[c][c];
            let pivot_row = a[c].clone();
            for (k, v) in pivot_row.iter().enumerate().skip(c) {
                a[r][k] -= f * v;
            }
            b[r] -= f * b[c];
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let mut v = b[r];
        for k in r + 1..n {
            v -= a[r][k] * x[k];
        }
        x[r] = v / a[r][r];
    }
    Ok(x)
}

impl AeroCfd {
    pub fn validate(&self) -> Result<(), String> {
        if !(self.cd0 > 0.0 && self.cd0 < 1.0 && self.k1 > 0.0 && self.k1 < 2.0) {
            return Err("[aero_cfd] needs 0 < cd0 < 1 and 0 < k1 < 2".into());
        }
        if let Some(sg) = &self.surrogate {
            sg.validate()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn cfd_polar_gets_a_validation_note_and_euler_gets_a_second_one() {
        let mut c = super::AeroCfd {
            cd0: 0.02,
            k1: 0.05,
            cl_alpha_per_deg: None,
            source: "SU2 Euler, 3 angles".into(),
            surrogate: None,
        };
        let n = c.notes();
        assert_eq!(n.len(), 2);
        assert!(n[0].contains("SU2 Euler") && n[0].contains("not validated"));
        c.source = "SU2 RANS + friction".into();
        assert_eq!(c.notes().len(), 1);
    }

    use super::*;
    #[test]
    fn rejects_nonsense() {
        let a = AeroCfd {
            cd0: 0.02,
            k1: 0.05,
            cl_alpha_per_deg: None,
            source: String::new(),
            surrogate: None,
        };
        assert!(a.validate().is_ok());
        assert!(AeroCfd {
            cd0: -1.0,
            ..a.clone()
        }
        .validate()
        .is_err());
        assert!(AeroCfd { k1: 0.0, ..a }.validate().is_err());
    }

    #[test]
    fn surrogate_recovers_a_quadratic() {
        let f = |x: &[f64]| {
            (
                0.01 + 0.0004 * x[0] + 0.00002 * x[1] * x[1] + 0.05 * x[2],
                0.2 - 0.01 * x[0] + 0.0001 * x[0] * x[1],
            )
        };
        let mut pts = vec![];
        for i in 0..4 {
            for j in 0..4 {
                for k in 0..3 {
                    let x = vec![6.0 + 2.0 * i as f64, 5.0 * j as f64, 0.08 + 0.03 * k as f64];
                    let (c, kk) = f(&x);
                    pts.push((x, c, kk));
                }
            }
        }
        let s = Surrogate::fit(
            &["aspect_ratio", "sweep", "thickness"],
            &[6.0, 0.0, 0.08],
            &[12.0, 15.0, 0.14],
            &pts,
        )
        .unwrap();
        s.validate().unwrap();
        assert!(s.rms_cd0 < 1e-9 && s.rms_k1 < 1e-9);
        let (c, k) = s.eval(&[9.0, 7.0, 0.1]);
        let (ce, ke) = f(&[9.0, 7.0, 0.1]);
        assert!((c - ce).abs() < 1e-9 && (k - ke).abs() < 1e-9);
        assert!(s.inside(&[9.0, 7.0, 0.1]) && !s.inside(&[13.0, 7.0, 0.1]));
        assert!(Surrogate::fit(&["a"], &[0.0], &[1.0], &pts[..2]).is_err());
    }
}
