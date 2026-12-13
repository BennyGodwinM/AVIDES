//! Airfoil section data: lift and drag coefficients versus angle of attack, Reynolds and Mach number.
use crate::{PropError, Result};
use serde::{Deserialize, Serialize};

/// Section polar used by every blade station.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Polar {
    Parametric(ParametricPolar),
    Table(TablePolar),
}

impl Default for Polar {
    fn default() -> Self {
        Polar::Parametric(ParametricPolar::default())
    }
}

/// Analytic section model: linear lift with Prandtl-Glauert scaling, soft stall, a quadratic
/// drag bucket, Reynolds scaling `(Re/re_ref)^re_exp` of the friction drag, a drag-divergence
/// rise above `m_crit`, and a flat-plate model after stall (blended so it stays continuous).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ParametricPolar {
    /// Lift-curve slope, per radian (incompressible).
    pub a0: f64,
    /// Zero-lift angle, degrees.
    pub alpha0_deg: f64,
    pub cl_max: f64,
    pub cl_min: f64,
    pub cd0: f64,
    /// Drag-bucket curvature: `cd = cd0 + k (cl - cl_ref)^2`.
    pub k: f64,
    pub cl_ref: f64,
    pub re_ref: f64,
    pub re_exp: f64,
    /// Critical Mach number for drag divergence.
    pub m_crit: f64,
}

impl Default for ParametricPolar {
    /// A generic 10 to 12 percent thick cambered propeller section (Clark Y class) at Re ~ 5e5.
    fn default() -> Self {
        ParametricPolar {
            a0: 5.9,
            alpha0_deg: -3.0,
            cl_max: 1.35,
            cl_min: -0.9,
            cd0: 0.0095,
            k: 0.012,
            cl_ref: 0.5,
            re_ref: 5.0e5,
            re_exp: -0.2,
            m_crit: 0.72,
        }
    }
}

/// Tabulated polar at one Reynolds number (for example an XFOIL run), linear interpolation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TablePolar {
    pub alpha_deg: Vec<f64>,
    pub cl: Vec<f64>,
    pub cd: Vec<f64>,
    /// Reynolds number of the data; drag is scaled `(Re/re_ref)^-0.2` when set (> 0).
    #[serde(default)]
    pub re_ref: f64,
}

fn smoothstep(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Flat plate beyond stall (Viterna-style): `cl = sin 2a`, `cd = 1.2 sin^2 a` plus a floor.
fn flat_plate(alpha: f64, cd0: f64) -> (f64, f64) {
    ((2.0 * alpha).sin() * 0.9, cd0 + 1.25 * alpha.sin().powi(2))
}

impl ParametricPolar {
    pub fn eval(&self, alpha: f64, re: f64, mach: f64) -> (f64, f64) {
        let beta = (1.0 - mach.min(0.85).powi(2)).sqrt();
        let a0 = self.a0 / beta;
        let al0 = self.alpha0_deg.to_radians();
        let cl_lin = a0 * (alpha - al0);
        let a_hi = al0 + self.cl_max * beta / self.a0;
        let a_lo = al0 + self.cl_min * beta / self.a0;
        let width = 6.0_f64.to_radians();
        let cl_att = cl_lin.clamp(self.cl_min, self.cl_max);
        let rs = if re > 1.0 {
            (re / self.re_ref).powf(self.re_exp)
        } else {
            1.0
        };
        let cd_att = self.cd0 * rs + self.k * (cl_att - self.cl_ref).powi(2);
        let w = if alpha > a_hi {
            smoothstep((alpha - a_hi) / width)
        } else if alpha < a_lo {
            smoothstep((a_lo - alpha) / width)
        } else {
            0.0
        };
        // Soften the cl plateau just beyond stall so the slope does not jump.
        let (cl_fp, cd_fp) = flat_plate(alpha, self.cd0);
        let mut cd = (1.0 - w) * cd_att + w * cd_fp;
        let cl = (1.0 - w) * cl_att + w * cl_fp;
        if mach > self.m_crit {
            cd += 20.0 * (mach - self.m_crit).powi(4);
        }
        (cl, cd)
    }
}

impl TablePolar {
    pub fn validate(&self) -> Result<()> {
        let n = self.alpha_deg.len();
        if n < 3 || self.cl.len() != n || self.cd.len() != n {
            return Err(PropError::Invalid(
                "polar table needs >= 3 rows with equal-length alpha, cl, cd".into(),
            ));
        }
        if self.alpha_deg.windows(2).any(|w| w[1] <= w[0]) {
            return Err(PropError::Invalid("polar table alpha must increase".into()));
        }
        Ok(())
    }

    pub fn eval(&self, alpha: f64, re: f64, mach: f64) -> (f64, f64) {
        let a = alpha.to_degrees();
        let n = self.alpha_deg.len();
        let (a_lo, a_hi) = (self.alpha_deg[0], self.alpha_deg[n - 1]);
        let rs = if self.re_ref > 0.0 && re > 1.0 {
            (re / self.re_ref).powf(-0.2)
        } else {
            1.0
        };
        let interp = |a: f64| -> (f64, f64) {
            let i = self.alpha_deg.partition_point(|&x| x <= a).clamp(1, n - 1);
            let t = (a - self.alpha_deg[i - 1]) / (self.alpha_deg[i] - self.alpha_deg[i - 1]);
            (
                self.cl[i - 1] + t * (self.cl[i] - self.cl[i - 1]),
                self.cd[i - 1] + t * (self.cd[i] - self.cd[i - 1]),
            )
        };
        let (mut cl, mut cd) = if a >= a_lo && a <= a_hi {
            interp(a)
        } else {
            // Blend to the flat plate over 8 degrees outside the table.
            let edge = if a < a_lo { a_lo } else { a_hi };
            let (cle, cde) = interp(edge);
            let w = smoothstep((a - edge).abs() / 8.0);
            let (cfl, cdf) = flat_plate(alpha, 0.02);
            ((1.0 - w) * cle + w * cfl, (1.0 - w) * cde + w * cdf)
        };
        cd *= rs;
        let beta = (1.0 - mach.min(0.85).powi(2)).sqrt();
        cl /= beta;
        if mach > 0.72 {
            cd += 20.0 * (mach - 0.72).powi(4);
        }
        (cl, cd)
    }
}

impl Polar {
    /// Lift and drag coefficients at angle of attack `alpha` (rad), Reynolds `re`, Mach `mach`.
    pub fn eval(&self, alpha: f64, re: f64, mach: f64) -> (f64, f64) {
        match self {
            Polar::Parametric(p) => p.eval(alpha, re, mach),
            Polar::Table(t) => t.eval(alpha, re, mach),
        }
    }

    /// Angle of attack (rad) giving `cl` on the attached branch (lift-curve rising part).
    pub fn alpha_for_cl(&self, cl: f64, re: f64, mach: f64) -> f64 {
        // Scan the attached range for the first crossing, then bisect.
        let lo0 = (-8.0_f64).to_radians();
        let hi0 = 18.0_f64.to_radians();
        let n = 260;
        let mut prev = lo0;
        let mut fprev = self.eval(prev, re, mach).0 - cl;
        for i in 1..=n {
            let a = lo0 + (hi0 - lo0) * i as f64 / n as f64;
            let f = self.eval(a, re, mach).0 - cl;
            if fprev <= 0.0 && f >= 0.0 {
                let (mut l, mut h) = (prev, a);
                for _ in 0..50 {
                    let m = 0.5 * (l + h);
                    if self.eval(m, re, mach).0 - cl < 0.0 {
                        l = m
                    } else {
                        h = m
                    }
                }
                return 0.5 * (l + h);
            }
            prev = a;
            fprev = f;
        }
        // cl above the section's maximum: return the angle of maximum lift.
        let mut best = (lo0, f64::MIN);
        for i in 0..=n {
            let a = lo0 + (hi0 - lo0) * i as f64 / n as f64;
            let c = self.eval(a, re, mach).0;
            if c > best.1 {
                best = (a, c);
            }
        }
        best.0
    }

    /// Attached lift-curve slope (per rad) and zero-lift angle (rad), for the stall-delay model.
    pub fn linear_lift(&self) -> (f64, f64) {
        match self {
            Polar::Parametric(p) => (p.a0, p.alpha0_deg.to_radians()),
            Polar::Table(t) => {
                let lo = self.eval((-2.0f64).to_radians(), 0.0, 0.0).0;
                let hi = self.eval(4.0f64.to_radians(), 0.0, 0.0).0;
                let _ = t;
                let a0 = (hi - lo) / 6.0f64.to_radians();
                (a0, (-2.0f64).to_radians() - lo / a0)
            }
        }
    }

    /// Minimum drag coefficient of the section (the drag the rotational drag correction relaxes to).
    pub fn cd_min(&self) -> f64 {
        match self {
            Polar::Parametric(p) => p.cd0,
            Polar::Table(t) => t.cd.iter().cloned().fold(f64::INFINITY, f64::min),
        }
    }

    /// Lift coefficient of maximum lift-to-drag ratio at this Reynolds and Mach number.
    pub fn cl_best_ld(&self, re: f64, mach: f64) -> f64 {
        let mut best = (0.0, 0.0);
        for i in 0..=200 {
            let a = (-2.0 + 14.0 * i as f64 / 200.0_f64).to_radians();
            let (cl, cd) = self.eval(a, re, mach);
            if cl > 0.05 && cl / cd > best.1 {
                best = (cl, cl / cd);
            }
        }
        best.0
    }

    pub fn validate(&self) -> Result<()> {
        match self {
            Polar::Table(t) => t.validate(),
            Polar::Parametric(p) => {
                if p.a0 <= 0.0 || p.cl_max <= 0.0 || p.cd0 <= 0.0 {
                    Err(PropError::Invalid(
                        "parametric polar needs a0, cl_max, cd0 > 0".into(),
                    ))
                } else {
                    Ok(())
                }
            }
        }
    }

    /// Read an XFOIL polar save file (`alpha CL CD CDp CM Top_Xtr Bot_Xtr` rows after the header).
    pub fn from_xfoil_text(text: &str) -> Result<Polar> {
        let mut re_ref = 0.0;
        let (mut a, mut cl, mut cd) = (vec![], vec![], vec![]);
        for line in text.lines() {
            if let Some(i) = line.find("Re =") {
                // " Re =     0.500 e 6" style
                let t: String = line[i + 4..]
                    .split("Ncrit")
                    .next()
                    .unwrap_or("")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join("");
                if let Some((m, e)) = t.split_once('e') {
                    if let (Ok(m), Ok(e)) = (m.parse::<f64>(), e.parse::<f64>()) {
                        re_ref = m * 10f64.powf(e);
                    }
                }
            }
            let f: Vec<f64> = line
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            if f.len() >= 3 && line.split_whitespace().count() == f.len() && f.len() >= 5 {
                a.push(f[0]);
                cl.push(f[1]);
                cd.push(f[2]);
            }
        }
        let t = TablePolar {
            alpha_deg: a,
            cl,
            cd,
            re_ref,
        };
        t.validate()
            .map_err(|_| PropError::Parse("no polar rows found in the XFOIL file".into()))?;
        Ok(Polar::Table(t))
    }

    /// Read `alpha_deg,cl,cd` rows (comma, space or tab separated, `#` comments allowed).
    pub fn from_csv(text: &str, re_ref: f64) -> Result<Polar> {
        let (mut a, mut cl, mut cd) = (vec![], vec![], vec![]);
        for line in text.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let f: Vec<f64> = l
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|s| !s.is_empty())
                .filter_map(|x| x.parse().ok())
                .collect();
            if f.len() >= 3 {
                a.push(f[0]);
                cl.push(f[1]);
                cd.push(f[2]);
            }
        }
        let t = TablePolar {
            alpha_deg: a,
            cl,
            cd,
            re_ref,
        };
        t.validate()?;
        Ok(Polar::Table(t))
    }
}
