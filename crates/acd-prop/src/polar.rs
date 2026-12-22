//! Airfoil section data: lift and drag coefficients versus angle of attack, Reynolds and Mach number.
use crate::{PropError, Result};
use serde::{Deserialize, Serialize};

/// Section polar used by every blade station.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Polar {
    Parametric(ParametricPolar),
    Table(TablePolar),
    /// Several tables at different Reynolds numbers (for example XFOIL runs); the result is blended
    /// between the two bracketing tables in log Reynolds number.
    TableSet(Vec<TablePolar>),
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

impl ParametricPolar {
    /// Thin cambered section of a small model propeller (Re 3e4 to 1.5e5), as used by the UIUC
    /// validation cases. Set once from published low-Reynolds-number behaviour, not fitted to
    /// those cases.
    pub fn small_prop() -> Self {
        ParametricPolar {
            a0: 5.5,
            alpha0_deg: -4.0,
            cl_max: 1.1,
            cl_min: -0.6,
            cd0: 0.020,
            k: 0.02,
            cl_ref: 0.5,
            re_ref: 1.0e5,
            re_exp: -0.3,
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

/// Aspect ratio assumed for the post-stall drag maximum (blade aspect ratio is typically 5 to 10).
const AR_DEFAULT: f64 = 6.0;

/// Viterna-Corrigan post-stall extension from the stall point `(alpha_s, cl_s, cd_s)` (rad) to
/// +/-180 deg, for a blade of aspect ratio `ar` (cd_max = 1.11 + 0.018 AR). Valid for angles on
/// the stall side of `alpha_s`; the caller folds negative angles.
fn viterna(alpha: f64, alpha_s: f64, cl_s: f64, cd_s: f64, ar: f64) -> (f64, f64) {
    let cd_max = (1.11 + 0.018 * ar).max(1.0);
    let (ss, cs) = alpha_s.sin_cos();
    let a1 = cd_max / 2.0;
    let a2 = (cl_s - cd_max * ss * cs) * ss / (cs * cs);
    let b1 = cd_max;
    let b2 = (cd_s - cd_max * ss * ss) / cs;
    // Fold |alpha| > 90 deg (reverse flow) onto the forward branch with the lift sign flipped.
    let (a, sign) = if alpha.abs() > std::f64::consts::FRAC_PI_2 {
        (alpha.signum() * std::f64::consts::PI - alpha, -1.0)
    } else {
        (alpha, 1.0)
    };
    if a.abs() < alpha_s {
        // Reverse flow near 180 deg: the section is a thin plate at a small angle to the flow.
        return (sign * cl_s * a / alpha_s, cd_s);
    }
    let (sa, ca) = (a.sin(), a.cos());
    let cl = a1 * (2.0 * a).sin() + a2 * ca * ca / sa;
    let cd = (b1 * sa * sa + b2 * ca).max(0.0);
    (sign * cl, cd)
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
        let (cl_fp, cd_fp) = if alpha > a_hi {
            let cl_s = self.cl_max;
            let cd_s = self.cd0 + self.k * (cl_s - self.cl_ref).powi(2);
            viterna(alpha, a_hi, cl_s, cd_s, AR_DEFAULT)
        } else {
            let cl_s = self.cl_min;
            let cd_s = self.cd0 + self.k * (cl_s - self.cl_ref).powi(2);
            let (c, d) = viterna(-alpha, -a_lo, -cl_s, cd_s, AR_DEFAULT);
            (-c, d)
        };
        let mut cd = (1.0 - w) * cd_att + w * cd_fp;
        let cl = (1.0 - w) * cl_att + w * cl_fp;
        if mach > self.m_crit {
            cd += 20.0 * (mach - self.m_crit).powi(4);
        }
        (cl, cd)
    }
}

impl TablePolar {
    /// Build a table from rows in any order (XFOIL runs outward from zero in both directions);
    /// rows are sorted by angle and repeated angles dropped.
    pub fn sorted(a: Vec<f64>, cl: Vec<f64>, cd: Vec<f64>, re_ref: f64) -> TablePolar {
        let mut rows: Vec<(f64, f64, f64)> = a
            .into_iter()
            .zip(cl)
            .zip(cd)
            .map(|((a, l), d)| (a, l, d))
            .collect();
        rows.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
        rows.dedup_by(|x, y| x.0 == y.0);
        TablePolar {
            alpha_deg: rows.iter().map(|r| r.0).collect(),
            cl: rows.iter().map(|r| r.1).collect(),
            cd: rows.iter().map(|r| r.2).collect(),
            re_ref,
        }
    }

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
        // Attached data between the extreme-lift points; Viterna-Corrigan beyond them (XFOIL is not
        // reliable after stall, and rotating blades need the whole 360 degree range).
        let imax = (0..n)
            .max_by(|&i, &j| self.cl[i].partial_cmp(&self.cl[j]).unwrap())
            .unwrap();
        let imin = (0..n)
            .min_by(|&i, &j| self.cl[i].partial_cmp(&self.cl[j]).unwrap())
            .unwrap();
        let (mut cl, mut cd) = if a > self.alpha_deg[imax] {
            viterna(
                alpha,
                self.alpha_deg[imax].to_radians(),
                self.cl[imax],
                self.cd[imax],
                AR_DEFAULT,
            )
        } else if a < self.alpha_deg[imin] {
            let (c, d) = viterna(
                -alpha,
                -self.alpha_deg[imin].to_radians(),
                -self.cl[imin],
                self.cd[imin],
                AR_DEFAULT,
            );
            (-c, d)
        } else {
            interp(a)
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

/// Blend the tables bracketing `re` (log Reynolds). Outside the range the nearest table applies
/// with its own `(Re/re_ref)^-0.2` drag scaling.
fn eval_set(v: &[TablePolar], alpha: f64, re: f64, mach: f64) -> (f64, f64) {
    if v.len() == 1 || re <= 1.0 {
        return v[v.len() / 2].eval(alpha, re, mach);
    }
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by(|&i, &j| {
        v[i].re_ref
            .partial_cmp(&v[j].re_ref)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let k = idx.partition_point(|&i| v[i].re_ref <= re);
    if k == 0 {
        return v[idx[0]].eval(alpha, re, mach);
    }
    if k == idx.len() {
        return v[idx[k - 1]].eval(alpha, re, mach);
    }
    let (a, b) = (&v[idx[k - 1]], &v[idx[k]]);
    let t = ((re / a.re_ref).ln() / (b.re_ref / a.re_ref).ln()).clamp(0.0, 1.0);
    let (cla, cda) = a.eval(alpha, re, mach);
    let (clb, cdb) = b.eval(alpha, re, mach);
    (cla + t * (clb - cla), cda + t * (cdb - cda))
}

impl Polar {
    /// Lift and drag coefficients at angle of attack `alpha` (rad), Reynolds `re`, Mach `mach`.
    pub fn eval(&self, alpha: f64, re: f64, mach: f64) -> (f64, f64) {
        match self {
            Polar::Parametric(p) => p.eval(alpha, re, mach),
            Polar::Table(t) => t.eval(alpha, re, mach),
            Polar::TableSet(v) => eval_set(v, alpha, re, mach),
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
            Polar::Table(_) | Polar::TableSet(_) => {
                let lo = self.eval((-2.0f64).to_radians(), 0.0, 0.0).0;
                let hi = self.eval(4.0f64.to_radians(), 0.0, 0.0).0;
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
            Polar::TableSet(v) => v
                .iter()
                .flat_map(|t| t.cd.iter().cloned())
                .fold(f64::INFINITY, f64::min),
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
            Polar::TableSet(v) => {
                if v.is_empty() {
                    return Err(PropError::Invalid("polar set is empty".into()));
                }
                if v.len() > 1 && v.iter().any(|t| t.re_ref <= 0.0) {
                    return Err(PropError::Invalid(
                        "every polar in a set needs its Reynolds number (re_ref > 0)".into(),
                    ));
                }
                v.iter().try_for_each(|t| t.validate())
            }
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
        let t = TablePolar::sorted(a, cl, cd, re_ref);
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
        let t = TablePolar::sorted(a, cl, cd, re_ref);
        t.validate()?;
        Ok(Polar::Table(t))
    }
}
