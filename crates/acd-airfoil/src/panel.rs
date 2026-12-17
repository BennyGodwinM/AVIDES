//! Inviscid panel method: constant-strength source panels plus one constant vortex strength over
//! the whole surface (Hess and Smith 1967; the formulation in Kuethe and Chow, *Foundations of
//! Aerodynamics*, and Moran, *An Introduction to Theory and Flight*). Flow tangency is enforced at
//! each panel midpoint and the Kutta condition equates the tangential speeds at the two
//! trailing-edge panels.
//!
//! The solution is linear in the freestream, so two solves (alpha = 0 and 90 degrees) give the
//! whole alpha range. Incompressible; no viscous effects. Lift coefficient is from circulation
//! (Kutta-Joukowski) and the moment from pressure integration.
use crate::geometry::Airfoil;
use crate::linalg::solve;
use crate::{AirfoilError, Result};

/// Moment reference point, chord fraction.
pub const X_REF: f64 = 0.25;

#[derive(Clone, Debug)]
pub struct PanelSolution {
    mid: Vec<[f64; 2]>,
    n: Vec<[f64; 2]>,
    len: Vec<f64>,
    /// Tangential speed per panel for freestream (1,0) and (0,1).
    vt0: Vec<f64>,
    vt90: Vec<f64>,
    gamma0: f64,
    gamma90: f64,
    circ_len: f64,
}

/// Result at one angle of attack.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub alpha_deg: f64,
    pub cl: f64,
    /// Moment about the quarter chord, nose-up positive.
    pub cm_c4: f64,
}

fn source_vel(p: [f64; 2], a: [f64; 2], t: [f64; 2], l: f64) -> [f64; 2] {
    // Unit-strength constant source on a panel from `a` along `t`; velocity at `p` in global axes.
    let m = [-t[1], t[0]];
    let d = [p[0] - a[0], p[1] - a[1]];
    let xi = d[0] * t[0] + d[1] * t[1];
    let eta = d[0] * m[0] + d[1] * m[1];
    let r1 = xi * xi + eta * eta;
    let r2 = (xi - l) * (xi - l) + eta * eta;
    let u = (r1 / r2).ln() / (4.0 * std::f64::consts::PI);
    let v = ((eta).atan2(xi - l) - (eta).atan2(xi)) / (2.0 * std::f64::consts::PI);
    [u * t[0] + v * m[0], u * t[1] + v * m[1]]
}

impl PanelSolution {
    pub fn solve(af: &Airfoil) -> Result<PanelSolution> {
        let np = af.x.len();
        // Panels i: node i -> node i+1 (wrapping; an open trailing edge gets a closing panel).
        let n = np;
        let mut mid = vec![];
        let mut t = vec![];
        let mut nrm = vec![];
        let mut len = vec![];
        let mut start = vec![];
        for i in 0..n {
            let j = (i + 1) % np;
            let (dx, dy) = (af.x[j] - af.x[i], af.y[j] - af.y[i]);
            let l = dx.hypot(dy);
            if l < 1e-12 {
                return Err(AirfoilError::Invalid("zero-length panel".into()));
            }
            start.push([af.x[i], af.y[i]]);
            mid.push([af.x[i] + 0.5 * dx, af.y[i] + 0.5 * dy]);
            t.push([dx / l, dy / l]);
            // Selig order runs clockwise, so the outward normal is the tangent rotated by -90 deg.
            nrm.push([dy / l, -dx / l]);
            len.push(l);
        }
        // Influence of unit source (s) and unit vortex (g) of panel j at midpoint i.
        let mut an = vec![vec![0.0; n + 1]; n + 1];
        let mut at = vec![vec![0.0; n + 1]; n]; // tangential velocity matrix (for cp)
        for i in 0..n {
            for j in 0..n {
                let (sv, gv) = if i == j {
                    // Outer-side limits on the panel itself.
                    (
                        [0.5 * nrm[i][0], 0.5 * nrm[i][1]],
                        [0.5 * t[i][0], 0.5 * t[i][1]],
                    )
                } else {
                    let s = source_vel(mid[i], start[j], t[j], len[j]);
                    (s, [-s[1], s[0]])
                };
                an[i][j] = sv[0] * nrm[i][0] + sv[1] * nrm[i][1];
                an[i][n] += gv[0] * nrm[i][0] + gv[1] * nrm[i][1];
                at[i][j] = sv[0] * t[i][0] + sv[1] * t[i][1];
                at[i][n] += gv[0] * t[i][0] + gv[1] * t[i][1];
            }
        }
        // Kutta: V.t on the first panel plus V.t on the last panel is zero.
        for j in 0..=n {
            an[n][j] = at[0][j] + at[n - 1][j];
        }
        let mut out = vec![];
        for fs in [[1.0, 0.0], [0.0, 1.0]] {
            let mut rhs: Vec<f64> = (0..n)
                .map(|i| -(fs[0] * nrm[i][0] + fs[1] * nrm[i][1]))
                .collect();
            rhs.push(
                -((fs[0] * t[0][0] + fs[1] * t[0][1])
                    + (fs[0] * t[n - 1][0] + fs[1] * t[n - 1][1])),
            );
            let sol = solve(an.clone(), rhs)
                .ok_or_else(|| AirfoilError::Invalid("singular panel system".into()))?;
            let vt: Vec<f64> = (0..n)
                .map(|i| {
                    (0..=n).map(|j| at[i][j] * sol[j]).sum::<f64>()
                        + fs[0] * t[i][0]
                        + fs[1] * t[i][1]
                })
                .collect();
            out.push((vt, sol[n]));
        }
        let circ_len: f64 = len.iter().sum();
        let (vt90, gamma90) = out.pop().unwrap();
        let (vt0, gamma0) = out.pop().unwrap();
        Ok(PanelSolution {
            mid,
            n: nrm,
            len,
            vt0,
            vt90,
            gamma0,
            gamma90,
            circ_len,
        })
    }

    /// Pressure coefficient per panel at `alpha`.
    pub fn cp(&self, alpha_deg: f64) -> Vec<f64> {
        let (s, c) = alpha_deg.to_radians().sin_cos();
        self.vt0
            .iter()
            .zip(&self.vt90)
            .map(|(a, b)| 1.0 - (c * a + s * b).powi(2))
            .collect()
    }

    pub fn at(&self, alpha_deg: f64) -> Point {
        let (s, c) = alpha_deg.to_radians().sin_cos();
        let cp = self.cp(alpha_deg);
        let mut m = 0.0;
        for (i, cpi) in cp.iter().enumerate() {
            let f = [
                -cpi * self.n[i][0] * self.len[i],
                -cpi * self.n[i][1] * self.len[i],
            ];
            m += (self.mid[i][0] - X_REF) * f[1] - self.mid[i][1] * f[0];
        }
        // The counter-clockwise moment above is nose-down, hence the sign flip in `cm_c4`.
        // Circulation lift (sign: a counter-clockwise vortex gives a downward force, and the
        // surface runs clockwise, so lift is the negative of gamma times the length).
        let gamma = c * self.gamma0 + s * self.gamma90;
        let cl_circ = -2.0 * gamma * self.circ_len;
        Point {
            alpha_deg,
            cl: cl_circ,
            cm_c4: -m,
        }
    }

    /// Pressure coefficient on each surface at `alpha`, as `(x, cp)` pairs from the leading edge to
    /// the trailing edge: `(upper, lower)`. Values are at panel midpoints; the surfaces are split
    /// at the panel whose midpoint is furthest forward (Selig order runs over the upper surface
    /// first).
    #[allow(clippy::type_complexity)]
    pub fn cp_surfaces(&self, alpha_deg: f64) -> (Vec<(f64, f64)>, Vec<(f64, f64)>) {
        let cp = self.cp(alpha_deg);
        let le = (0..cp.len())
            .min_by(|&a, &b| self.mid[a][0].partial_cmp(&self.mid[b][0]).unwrap())
            .unwrap_or(0);
        let mut upper: Vec<(f64, f64)> = (0..le).map(|i| (self.mid[i][0], cp[i])).collect();
        upper.reverse();
        let lower: Vec<(f64, f64)> = (le..cp.len()).map(|i| (self.mid[i][0], cp[i])).collect();
        (upper, lower)
    }

    /// Pressure-integrated lift, used as a cross-check of the circulation lift.
    pub fn cl_pressure(&self, alpha_deg: f64) -> f64 {
        let a = alpha_deg.to_radians();
        let cp = self.cp(alpha_deg);
        let (mut fx, mut fy) = (0.0, 0.0);
        for (i, cpi) in cp.iter().enumerate() {
            fx += -cpi * self.n[i][0] * self.len[i];
            fy += -cpi * self.n[i][1] * self.len[i];
        }
        fy * a.cos() - fx * a.sin()
    }
}
