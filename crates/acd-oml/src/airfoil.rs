//! NACA 4-digit airfoil generator and thin-airfoil camber selection.
//!
//! Airfoil selection here is analytic: thickness from the Korn/Mach rule (see `design`), camber
//! from the design lift coefficient by thin-airfoil theory. The chosen section is a NACA 4-digit
//! (Abbott and von Doenhoff thickness distribution, closed trailing edge). Real airfoil files and
//! XFOIL polars come from the tools tab; this gives a consistent starting geometry.

use serde::{Deserialize, Serialize};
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

/// Zero-lift angle of attack (rad) of the NACA 4-digit camber line `m`, `p`.
pub fn alpha_l0_naca(m: f64, p: f64) -> f64 {
    -cl_at_zero_alpha(m, p) / (2.0 * PI)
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

/// Stations per side of a stored [`Profile`] (cosine spaced, leading to trailing edge).
pub const PROFILE_N: usize = 81;

fn profile_xs() -> Vec<f64> {
    (0..PROFILE_N)
        .map(|i| 0.5 * (1.0 - (PI * i as f64 / (PROFILE_N - 1) as f64).cos()))
        .collect()
}

/// Bundled coordinate files (UIUC Airfoil Coordinates Database, see `assets/airfoils/README.md`):
/// display name and Selig `.dat` text.
pub const LIBRARY: &[(&str, &str)] = &[
    ("Clark Y", include_str!("../assets/airfoils/clarky.dat")),
    ("Eppler 387", include_str!("../assets/airfoils/e387.dat")),
    ("SD7037", include_str!("../assets/airfoils/sd7037.dat")),
    ("S1223", include_str!("../assets/airfoils/s1223.dat")),
    ("MH 32", include_str!("../assets/airfoils/mh32.dat")),
    (
        "NACA 64A010",
        include_str!("../assets/airfoils/naca64a010.dat"),
    ),
    ("RAE 2822", include_str!("../assets/airfoils/rae2822.dat")),
    ("GOE 795", include_str!("../assets/airfoils/goe795.dat")),
    (
        "Wortmann FX 63-137",
        include_str!("../assets/airfoils/fx63137.dat"),
    ),
    (
        "NASA NLF(1)-1015",
        include_str!("../assets/airfoils/nlf1015.dat"),
    ),
];

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Text of a bundled airfoil by name (case, spaces and dashes ignored), if there is one.
pub fn library_text(name: &str) -> Option<&'static str> {
    let k = norm(name);
    LIBRARY.iter().find(|(n, _)| norm(n) == k).map(|(_, t)| *t)
}

/// A section shape that is not the generated NACA 4-digit one: any NACA 4- or 5-digit airfoil or
/// the coordinates of a real airfoil file, stored as the upper and lower ordinates (chord units)
/// on one fixed set of stations so that two profiles can be blended point by point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    /// Upper and lower ordinates at the stations `0.5 (1 - cos(pi i / (PROFILE_N - 1)))`.
    pub yu: Vec<f64>,
    pub yl: Vec<f64>,
}

fn lin(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    if x <= xs[0] {
        return ys[0];
    }
    for i in 1..xs.len() {
        if x <= xs[i] {
            let t = (x - xs[i - 1]) / (xs[i] - xs[i - 1]).max(1e-12);
            return ys[i - 1] * (1.0 - t) + ys[i] * t;
        }
    }
    *ys.last().unwrap()
}

impl Profile {
    fn from_selig(a: &acd_airfoil::geometry::Airfoil, name: &str) -> Profile {
        let xs = profile_xs();
        Profile {
            name: name.to_string(),
            yu: xs.iter().map(|&x| a.surface_y(x, true)).collect(),
            yl: xs.iter().map(|&x| a.surface_y(x, false)).collect(),
        }
    }

    /// A NACA 4- or 5-digit section by designation ("2412", "NACA 23012"), closed trailing edge.
    pub fn naca(designation: &str) -> Result<Profile, String> {
        let code: String = designation
            .trim()
            .trim_start_matches("NACA")
            .trim_start_matches("naca")
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .collect();
        let a = acd_airfoil::geometry::naca(&code, 201, true).map_err(|e| e.to_string())?;
        Ok(Profile::from_selig(&a, &format!("NACA {code}")))
    }

    /// Coordinates from a Selig-style `.dat` file (two columns; the first line is the name).
    pub fn from_dat(text: &str) -> Result<Profile, String> {
        let a = acd_airfoil::geometry::Airfoil::from_dat(text).map_err(|e| e.to_string())?;
        let m = a.metrics();
        if !(0.005..=0.5).contains(&m.t_c) {
            return Err(format!(
                "thickness {:.3} of chord is outside 0.5 % to 50 %: is the file in chord units?",
                m.t_c
            ));
        }
        Ok(Profile::from_selig(&a, &a.name))
    }

    /// A designation or, failing that, the name of a generated profile; `None` for plain NACA 4-digit
    /// shapes the section fields already describe.
    pub fn parse(text: &str) -> Result<Profile, String> {
        Profile::naca(text)
    }

    /// Maximum thickness (chord fraction).
    pub fn thickness(&self) -> f64 {
        self.yu
            .iter()
            .zip(&self.yl)
            .map(|(u, l)| u - l)
            .fold(0.0, f64::max)
    }

    /// Maximum camber (chord fraction, signed by its largest magnitude) and its position.
    pub fn camber(&self) -> (f64, f64) {
        let xs = profile_xs();
        let mut best = (0.0f64, 0.4);
        for i in 0..xs.len() {
            let c = 0.5 * (self.yu[i] + self.yl[i]);
            if c.abs() > best.0.abs() {
                best = (c, xs[i]);
            }
        }
        best
    }

    /// Zero-lift angle of attack (rad, negative for positive camber) from thin-airfoil theory,
    /// `alpha_L0 = -(1/pi) integral dz/dx (cos(theta) - 1) dtheta`, on the camber line
    /// `(yu + yl) / 2`.
    pub fn alpha_l0(&self) -> f64 {
        let xs = profile_xs();
        let n = xs.len();
        let zc: Vec<f64> = (0..n).map(|i| 0.5 * (self.yu[i] + self.yl[i])).collect();
        let mut a = 0.0;
        for i in 0..n - 1 {
            let dx = (xs[i + 1] - xs[i]).max(1e-12);
            let slope = (zc[i + 1] - zc[i]) / dx;
            let th = std::f64::consts::PI * (i as f64 + 0.5) / (n - 1) as f64;
            a += slope * (th.cos() - 1.0) * std::f64::consts::PI / (n - 1) as f64;
        }
        -a / std::f64::consts::PI
    }

    /// Point-by-point blend: `f = 0` is `a`, `f = 1` is `b`.
    pub fn blend(a: &Profile, b: &Profile, f: f64) -> Profile {
        let mix = |p: &[f64], q: &[f64]| -> Vec<f64> {
            p.iter()
                .zip(q)
                .map(|(x, y)| x * (1.0 - f) + y * f)
                .collect()
        };
        Profile {
            name: if f <= 0.0 {
                a.name.clone()
            } else if f >= 1.0 {
                b.name.clone()
            } else {
                format!("{} / {}", a.name, b.name)
            },
            yu: mix(&a.yu, &b.yu),
            yl: mix(&a.yl, &b.yl),
        }
    }

    /// The shape as the text of a Selig `.dat` file (name line, then trailing edge over the top to
    /// the leading edge and back along the bottom).
    pub fn to_dat(&self) -> String {
        let mut t = format!("{}\n", self.name);
        for q in self.outline(50) {
            t.push_str(&format!("{:.5} {:.5}\n", q[0], q[1]));
        }
        t
    }

    /// Closed outline in the layout of [`outline`] (trailing edge upper, leading edge, trailing edge
    /// lower), `n` points per side at the cosine stations of that function.
    pub fn outline(&self, n: usize) -> Vec<[f64; 2]> {
        let xs = profile_xs();
        let cs: Vec<f64> = (0..=n)
            .map(|i| 0.5 * (1.0 - (PI * i as f64 / n as f64).cos()))
            .collect();
        let mut v: Vec<[f64; 2]> = cs
            .iter()
            .rev()
            .map(|&x| [x, lin(&xs, &self.yu, x)])
            .collect();
        v.extend(cs.iter().skip(1).map(|&x| [x, lin(&xs, &self.yl, x)]));
        v
    }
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
    fn naca_profiles_match_the_generated_shape() {
        // The 4-digit profile is the same shape the section fields generate.
        let p = Profile::naca("NACA 2412").unwrap();
        assert!((p.thickness() - 0.12).abs() < 0.002, "{}", p.thickness());
        let (m, xm) = p.camber();
        assert!(
            (m - 0.02).abs() < 0.004 && (xm - 0.4).abs() < 0.15,
            "{m} {xm}"
        );
        let a = outline(0.12, 0.02, 0.4, 30);
        let b = p.outline(30);
        assert_eq!(a.len(), b.len());
        for (u, v) in a.iter().zip(&b) {
            assert!((u[1] - v[1]).abs() < 0.004, "{u:?} {v:?}");
        }
        // 5-digit: 23012 is 12 % thick with about 1.8 % camber.
        let q = Profile::naca("23012").unwrap();
        assert!((q.thickness() - 0.12).abs() < 0.002);
        assert!(q.camber().0 > 0.01);
        assert!(Profile::naca("23").is_err());
    }
    #[test]
    fn dat_file_and_blend() {
        let a = acd_airfoil::geometry::naca("4415", 61, true).unwrap();
        let mut txt = String::from("My airfoil\n");
        for i in 0..a.x.len() {
            txt.push_str(&format!("{:.6} {:.6}\n", a.x[i], a.y[i]));
        }
        let p = Profile::from_dat(&txt).unwrap();
        assert_eq!(p.name, "My airfoil");
        assert!((p.thickness() - 0.15).abs() < 0.003);
        let thin = Profile::naca("0006").unwrap();
        let mid = Profile::blend(&p, &thin, 0.5);
        assert!(
            (mid.thickness() - 0.105).abs() < 0.004,
            "{}",
            mid.thickness()
        );
        assert!(Profile::from_dat("x\n1 2\n").is_err());
    }
    #[test]
    fn camber_roundtrip() {
        let (m, p) = camber_for_cl(0.4);
        assert!((cl_at_zero_alpha(m, p) - 0.4).abs() < 0.01);
    }
}
