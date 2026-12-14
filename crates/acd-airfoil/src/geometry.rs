//! Airfoil coordinates: NACA 4-digit and 5-digit sections and the CST parametrisation.
//!
//! References:
//! * NACA 4-digit: Jacobs, Ward and Pinkerton (1933); camber line and thickness formulas as in
//!   Sobester and Forrester, *Aircraft Aerodynamic Design: Geometry and Optimization*, Sec. 6.1
//!   (Eq. 6.4 to 6.8).
//! * NACA 5-digit: Abbott and von Doenhoff, *Theory of Wing Sections*, Sec. 6.3 (non-reflexed
//!   camber lines 210 to 250); Sobester and Forrester Sec. 6.2.
//! * CST (class/shape transformation): Kulfan (2008), Sobester and Forrester Sec. 7.3. The class
//!   function is `C(x) = x^0.5 (1 - x)` (round nose, sharp trailing edge) and the shape function a
//!   Bernstein polynomial of order `n`.
//!
//! Coordinates run in Selig order: upper surface from the trailing edge to the leading edge, then
//! the lower surface back to the trailing edge; chord is 1, leading edge at the origin.
use crate::{AirfoilError, Result};

/// A closed airfoil outline (Selig order), chord 1.
#[derive(Clone, Debug)]
pub struct Airfoil {
    pub name: String,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

/// Cosine spacing: `n` stations from 0 to 1, dense at both ends.
pub fn cosine_stations(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / (n - 1) as f64).cos()))
        .collect()
}

impl Airfoil {
    /// Build from separate upper and lower surfaces, each given leading edge to trailing edge
    /// (`xu[0] = xl[0] = 0`). The shared leading-edge point is kept once; a shared trailing-edge
    /// point (closed trailing edge) is kept once as well.
    pub fn from_surfaces(
        name: &str,
        xu: &[f64],
        yu: &[f64],
        xl: &[f64],
        yl: &[f64],
    ) -> Result<Airfoil> {
        if xu.len() < 5 || xl.len() < 5 || xu.len() != yu.len() || xl.len() != yl.len() {
            return Err(AirfoilError::Invalid(
                "each surface needs at least 5 points".into(),
            ));
        }
        let mut x: Vec<f64> = xu.iter().rev().cloned().collect();
        let mut y: Vec<f64> = yu.iter().rev().cloned().collect();
        x.extend_from_slice(&xl[1..]);
        y.extend_from_slice(&yl[1..]);
        let n = x.len();
        if (x[0] - x[n - 1]).abs() < 1e-12 && (y[0] - y[n - 1]).abs() < 1e-12 {
            x.pop();
            y.pop();
        }
        Ok(Airfoil {
            name: name.to_string(),
            x,
            y,
        })
    }

    /// Selig `.dat` text: a name line, then `x y` pairs.
    pub fn to_dat(&self) -> String {
        let mut s = format!("{}\n", self.name);
        for (x, y) in self.x.iter().zip(&self.y) {
            s += &format!("{x:.6} {y:.6}\n");
        }
        s
    }

    /// Parse a Selig or Lednicer-free two-column `.dat` file (header lines that do not parse as
    /// two numbers are skipped; the first one becomes the name).
    pub fn from_dat(text: &str) -> Result<Airfoil> {
        let mut name = String::from("airfoil");
        let (mut x, mut y) = (Vec::new(), Vec::new());
        for (i, line) in text.lines().enumerate() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.len() == 2 {
                if let (Ok(a), Ok(b)) = (t[0].parse::<f64>(), t[1].parse::<f64>()) {
                    x.push(a);
                    y.push(b);
                    continue;
                }
            }
            if i == 0 && !line.trim().is_empty() {
                name = line.trim().to_string();
            }
        }
        if x.len() < 10 {
            return Err(AirfoilError::Parse("fewer than 10 coordinate rows".into()));
        }
        let n = x.len();
        if (x[0] - x[n - 1]).abs() < 1e-9 && (y[0] - y[n - 1]).abs() < 1e-9 {
            x.pop();
            y.pop();
        }
        // Require Selig order (upper surface first): the leading edge is the minimum-x point.
        let ile = (0..x.len())
            .min_by(|&a, &b| x[a].partial_cmp(&x[b]).unwrap())
            .unwrap();
        let mean_up: f64 = y[..ile].iter().sum::<f64>() / ile.max(1) as f64;
        let mean_lo: f64 = y[ile..].iter().sum::<f64>() / (x.len() - ile).max(1) as f64;
        if mean_up < mean_lo {
            x.reverse();
            y.reverse();
        }
        Ok(Airfoil { name, x, y })
    }

    fn le_index(&self) -> usize {
        (0..self.x.len())
            .min_by(|&a, &b| self.x[a].partial_cmp(&self.x[b]).unwrap())
            .unwrap()
    }

    /// Linear interpolation of the upper (`true`) or lower surface ordinate at `x`.
    pub fn surface_y(&self, x: f64, upper: bool) -> f64 {
        let i0 = self.le_index();
        let (xs, ys): (Vec<f64>, Vec<f64>) = if upper {
            (0..=i0).rev().map(|i| (self.x[i], self.y[i])).unzip()
        } else {
            (i0..self.x.len()).map(|i| (self.x[i], self.y[i])).unzip()
        };
        interp(&xs, &ys, x)
    }

    /// Maximum thickness (chord fraction), its chordwise location, and maximum camber and location,
    /// from a dense sampling of the two surfaces.
    pub fn metrics(&self) -> Metrics {
        let mut m = Metrics::default();
        for i in 0..=400 {
            let x = i as f64 / 400.0;
            let (yu, yl) = (self.surface_y(x, true), self.surface_y(x, false));
            if yu - yl > m.t_c {
                m.t_c = yu - yl;
                m.x_t = x;
            }
            if (0.5 * (yu + yl)).abs() > m.camber.abs() {
                m.camber = 0.5 * (yu + yl);
                m.x_camber = x;
            }
        }
        m
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Metrics {
    pub t_c: f64,
    pub x_t: f64,
    pub camber: f64,
    pub x_camber: f64,
}

fn interp(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    if x <= xs[0] {
        return ys[0];
    }
    for i in 1..xs.len() {
        if x <= xs[i] {
            let f = (x - xs[i - 1]) / (xs[i] - xs[i - 1]).max(1e-15);
            return ys[i - 1] + f * (ys[i] - ys[i - 1]);
        }
    }
    *ys.last().unwrap()
}

/// NACA half-thickness (chord fraction) at `x` for maximum thickness `t`.
/// `closed_te` uses the -0.1036 coefficient so the trailing edge closes exactly; the original
/// -0.1015 leaves a 0.0021 t/0.12 gap (Sobester and Forrester Eq. 6.2 and the note after it).
pub fn naca_thickness(x: f64, t: f64, closed_te: bool) -> f64 {
    let a4 = if closed_te { -0.1036 } else { -0.1015 };
    5.0 * t
        * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) + a4 * x.powi(4))
}

/// Camber line `(y_c, dy_c/dx)`.
pub trait CamberLine {
    fn eval(&self, x: f64) -> (f64, f64);
}

/// NACA 4-digit camber: two parabolas (Sobester and Forrester Eq. 6.5).
pub struct Camber4 {
    pub m: f64,
    pub p: f64,
}
impl CamberLine for Camber4 {
    fn eval(&self, x: f64) -> (f64, f64) {
        let (m, p) = (self.m, self.p);
        if m == 0.0 || p == 0.0 {
            return (0.0, 0.0);
        }
        if x < p {
            (
                m / (p * p) * (2.0 * p * x - x * x),
                2.0 * m / (p * p) * (p - x),
            )
        } else {
            (
                m / ((1.0 - p) * (1.0 - p)) * (1.0 - 2.0 * p + 2.0 * p * x - x * x),
                2.0 * m / ((1.0 - p) * (1.0 - p)) * (p - x),
            )
        }
    }
}

/// NACA 5-digit standard (non-reflexed) camber line: cubic forward of `m`, straight aft
/// (Abbott and von Doenhoff Sec. 6.3, the "210 to 250" mean lines; design cl = 0.3 for first digit 2).
pub struct Camber5 {
    pub m: f64,
    pub k1: f64,
}
impl CamberLine for Camber5 {
    fn eval(&self, x: f64) -> (f64, f64) {
        let (m, k1) = (self.m, self.k1);
        if x < m {
            (
                k1 / 6.0 * (x.powi(3) - 3.0 * m * x * x + m * m * (3.0 - m) * x),
                k1 / 6.0 * (3.0 * x * x - 6.0 * m * x + m * m * (3.0 - m)),
            )
        } else {
            (k1 / 6.0 * m.powi(3) * (1.0 - x), -k1 / 6.0 * m.powi(3))
        }
    }
}

/// Standard 5-digit camber lines 210..250: `(position digit, m, k1)` for design cl = 0.3.
const FIVE_DIGIT: [(u32, f64, f64); 5] = [
    (1, 0.0580, 361.400),
    (2, 0.1260, 51.640),
    (3, 0.2025, 15.957),
    (4, 0.2900, 6.643),
    (5, 0.3910, 3.230),
];

/// Wrap a thickness distribution around a camber line (thickness normal to the camber line).
fn build(
    name: &str,
    camber: &dyn CamberLine,
    t: f64,
    n: usize,
    closed_te: bool,
) -> Result<Airfoil> {
    let xs = cosine_stations(n);
    let (mut xu, mut yu, mut xl, mut yl) = (vec![], vec![], vec![], vec![]);
    for &x in &xs {
        let (yc, dyc) = camber.eval(x);
        let yt = naca_thickness(x, t, closed_te);
        let th = dyc.atan();
        xu.push(x - yt * th.sin());
        yu.push(yc + yt * th.cos());
        xl.push(x + yt * th.sin());
        yl.push(yc - yt * th.cos());
    }
    Airfoil::from_surfaces(name, &xu, &yu, &xl, &yl)
}

/// NACA 4-digit section from its designation, e.g. `"2412"`.
pub fn naca4(code: &str, n: usize, closed_te: bool) -> Result<Airfoil> {
    let d = digits(code, 4)?;
    let m = d[0] as f64 / 100.0;
    let p = d[1] as f64 / 10.0;
    let t = (d[2] * 10 + d[3]) as f64 / 100.0;
    if t <= 0.0 {
        return Err(AirfoilError::Invalid("thickness digits are 00".into()));
    }
    if m > 0.0 && p == 0.0 {
        return Err(AirfoilError::Invalid(
            "a cambered 4-digit section needs a nonzero camber position".into(),
        ));
    }
    build(&format!("NACA {code}"), &Camber4 { m, p }, t, n, closed_te)
}

/// NACA 4-digit from continuous parameters (camber, position, thickness), chord fractions.
pub fn naca4_params(m: f64, p: f64, t: f64, n: usize, closed_te: bool) -> Result<Airfoil> {
    if !(0.0..=0.12).contains(&m) || !(0.1..=0.9).contains(&p) || !(0.01..=0.4).contains(&t) {
        return Err(AirfoilError::Invalid(
            "NACA 4-digit parameters out of range (m 0..0.12, p 0.1..0.9, t 0.01..0.4)".into(),
        ));
    }
    build("NACA 4-digit", &Camber4 { m, p }, t, n, closed_te)
}

/// NACA 5-digit standard section, e.g. `"23012"` (reflexed `x3x` lines are not supported).
pub fn naca5(code: &str, n: usize, closed_te: bool) -> Result<Airfoil> {
    let d = digits(code, 5)?;
    if d[0] != 2 || d[2] != 0 {
        return Err(AirfoilError::Invalid(
            "only the standard 5-digit family 21x..25x with third digit 0 (design cl 0.3) is supported; reflexed lines (third digit 1) are not".into(),
        ));
    }
    let &(_, m, k1) = FIVE_DIGIT
        .iter()
        .find(|r| r.0 == d[1])
        .ok_or_else(|| AirfoilError::Invalid("second digit must be 1 to 5".into()))?;
    let t = (d[3] * 10 + d[4]) as f64 / 100.0;
    if t <= 0.0 {
        return Err(AirfoilError::Invalid("thickness digits are 00".into()));
    }
    build(&format!("NACA {code}"), &Camber5 { m, k1 }, t, n, closed_te)
}

/// NACA 4- or 5-digit section by designation length.
pub fn naca(code: &str, n: usize, closed_te: bool) -> Result<Airfoil> {
    match code.trim().len() {
        4 => naca4(code.trim(), n, closed_te),
        5 => naca5(code.trim(), n, closed_te),
        _ => Err(AirfoilError::Invalid(format!(
            "NACA designation `{code}` must have 4 or 5 digits"
        ))),
    }
}

fn digits(code: &str, n: usize) -> Result<Vec<u32>> {
    let c = code.trim();
    if c.len() != n || !c.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(AirfoilError::Invalid(format!(
            "`{code}` is not a {n}-digit NACA designation"
        )));
    }
    Ok(c.chars().map(|ch| ch.to_digit(10).unwrap()).collect())
}

/// CST parametrisation (Kulfan 2008): `y(x) = C(x) S(x) + x dz_te`, with class function
/// `C = x^0.5 (1-x)` and Bernstein shape function `S = sum A_r * binom(n,r) x^r (1-x)^(n-r)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Cst {
    pub upper: Vec<f64>,
    pub lower: Vec<f64>,
    /// Trailing-edge half gap added linearly: `+dz_te` on the upper, `-dz_te` on the lower surface.
    pub dz_te: f64,
}

fn binom(n: usize, r: usize) -> f64 {
    let mut b = 1.0;
    for i in 0..r {
        b = b * (n - i) as f64 / (i + 1) as f64;
    }
    b
}

/// Bernstein basis `B_{r,n}(x)`.
pub fn bernstein(n: usize, r: usize, x: f64) -> f64 {
    binom(n, r) * x.powi(r as i32) * (1.0 - x).powi((n - r) as i32)
}

fn cst_side(a: &[f64], x: f64, dz: f64) -> f64 {
    let n = a.len() - 1;
    let s: f64 = a
        .iter()
        .enumerate()
        .map(|(r, ar)| ar * bernstein(n, r, x))
        .sum();
    x.sqrt() * (1.0 - x) * s + x * dz
}

impl Cst {
    pub fn new(upper: Vec<f64>, lower: Vec<f64>, dz_te: f64) -> Result<Cst> {
        if upper.len() < 2 || lower.len() < 2 || upper.len() > 12 || lower.len() > 12 {
            return Err(AirfoilError::Invalid(
                "CST needs 2 to 12 coefficients per surface".into(),
            ));
        }
        Ok(Cst {
            upper,
            lower,
            dz_te,
        })
    }

    pub fn y_upper(&self, x: f64) -> f64 {
        cst_side(&self.upper, x, self.dz_te)
    }
    pub fn y_lower(&self, x: f64) -> f64 {
        cst_side(&self.lower, x, -self.dz_te)
    }

    /// Maximum thickness (chord fraction) and its location, by dense sampling.
    pub fn max_thickness(&self) -> (f64, f64) {
        let mut best = (0.0, 0.0);
        for i in 1..=400 {
            let x = i as f64 / 400.0;
            let t = self.y_upper(x) - self.y_lower(x);
            if t > best.0 {
                best = (t, x);
            }
        }
        best
    }

    /// Leading-edge radius estimate. Near the nose `y ~ A0 sqrt(x)`, so the osculating radius is
    /// `A0^2 / 2` (Kulfan 2008); the mean of the two surfaces is returned.
    pub fn le_radius(&self) -> f64 {
        0.25 * (self.upper[0].powi(2) + self.lower[0].powi(2))
    }

    pub fn to_airfoil(&self, name: &str, n: usize) -> Result<Airfoil> {
        let xs = cosine_stations(n);
        let yu: Vec<f64> = xs.iter().map(|&x| self.y_upper(x)).collect();
        let yl: Vec<f64> = xs.iter().map(|&x| self.y_lower(x)).collect();
        Airfoil::from_surfaces(name, &xs, &yu, &xs, &yl)
    }

    /// Least-squares fit of `order + 1` coefficients per surface to an airfoil (a closed trailing
    /// edge is assumed, `dz_te` is the half trailing-edge gap of the data).
    pub fn fit(a: &Airfoil, order: usize) -> Result<Cst> {
        let xs: Vec<f64> = cosine_stations(80).into_iter().skip(1).collect();
        let m = order + 1;
        let dz = 0.5 * (a.surface_y(1.0, true) - a.surface_y(1.0, false));
        let mut out = [vec![], vec![]];
        for (k, upper) in [true, false].into_iter().enumerate() {
            let sgn = if upper { 1.0 } else { -1.0 };
            let mut ata = vec![vec![0.0; m]; m];
            let mut atb = vec![0.0; m];
            for &x in &xs {
                let c = x.sqrt() * (1.0 - x);
                let target = a.surface_y(x, upper) - sgn * x * dz;
                let row: Vec<f64> = (0..m).map(|r| c * bernstein(order, r, x)).collect();
                for i in 0..m {
                    atb[i] += row[i] * target;
                    for j in 0..m {
                        ata[i][j] += row[i] * row[j];
                    }
                }
            }
            out[k] = crate::linalg::solve(ata, atb)
                .ok_or_else(|| AirfoilError::Invalid("CST fit is singular".into()))?;
        }
        let [u, l] = out;
        Cst::new(u, l, dz)
    }
}
