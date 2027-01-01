//! The three-bar truss study: stress-ratio (fully stressed) resizing against the lightest truss.
//!
//! Two outer bars at 45 degrees (area `A1` each) and a vertical middle bar (`A2`, length `H`)
//! hold one joint, loaded by `P` at 45 degrees below horizontal, applied to either side in turn.
//! With `B = A1 + sqrt(2) A2` the stresses for one load case are (direct stiffness of the three
//! bars, each `E A / L`; `E` cancels):
//!
//! * near outer bar `s1 = (P/2) (1/A1 + 1/B)`
//! * middle bar `s2 = P / B`
//! * far outer bar `s3 = (P/2) (1/B - 1/A1)` (compression)
//!
//! The other load case mirrors bars 1 and 3, and `s1` is the largest of the three, so it sizes
//! the outer pair. Resizing is the stress-ratio rule `A_new = A s / s_allow`. Only `s1 <= s_allow` limits the lightest truss, and minimizing
//! `W = rho H (2 sqrt(2) A1 + A2)` on that curve gives, in units of `P / s_allow`,
//! `A1 = (1 + 1/sqrt(3)) / 2` and `A2 = 1 / sqrt(6)`. Resizing instead tends to `A1 = 1`,
//! `A2 = 0`, which is heavier. Report-only.
//! Stored units are kN, MPa, mm, mm2 and kg/m3.

use std::f64::consts::SQRT_2;

/// Inputs of the study. The defaults are the classic 20 kip, 20 ksi, 10 in, aluminium case.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Truss {
    pub load_kn: f64,
    pub allowable_mpa: f64,
    pub height_mm: f64,
    pub density_kg_m3: f64,
    /// Starting areas of the outer and middle bars.
    pub a1_mm2: f64,
    pub a2_mm2: f64,
    /// Resizing steps.
    pub steps: usize,
}

impl Default for Truss {
    fn default() -> Self {
        Truss {
            load_kn: 88.964_432,
            allowable_mpa: 137.895_146,
            height_mm: 254.0,
            density_kg_m3: 2_767.990_47,
            a1_mm2: 645.16,
            a2_mm2: 645.16,
            steps: 30,
        }
    }
}

/// One design: its areas, the stresses under one load case and its mass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Design {
    pub a1_mm2: f64,
    pub a2_mm2: f64,
    pub s1_mpa: f64,
    pub s2_mpa: f64,
    pub s3_mpa: f64,
    pub mass_kg: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Study {
    /// The start and every resizing step after it.
    pub path: Vec<Design>,
    pub lightest: Design,
    /// Where resizing tends: the middle bar vanishes.
    pub limit: Design,
}

/// Most resizing steps the study will take.
pub const MAX_STEPS: usize = 500;

impl Truss {
    pub fn design(&self, a1: f64, a2: f64) -> Design {
        let p = self.load_kn * 1000.0;
        let b = a1 + SQRT_2 * a2;
        Design {
            a1_mm2: a1,
            a2_mm2: a2,
            s1_mpa: 0.5 * p * (1.0 / a1 + 1.0 / b),
            s2_mpa: p / b,
            s3_mpa: 0.5 * p * (1.0 / b - 1.0 / a1),
            mass_kg: self.density_kg_m3 * 1e-9 * self.height_mm * (2.0 * SQRT_2 * a1 + a2),
        }
    }

    /// Area that carries `P` at the allowable, the scale of every answer.
    pub fn unit_area_mm2(&self) -> f64 {
        self.load_kn * 1000.0 / self.allowable_mpa
    }

    pub fn study(&self) -> Result<Study, String> {
        let inputs = [
            self.load_kn,
            self.allowable_mpa,
            self.height_mm,
            self.density_kg_m3,
            self.a1_mm2,
            self.a2_mm2,
        ];
        if !inputs.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err("every input must be above zero".into());
        }
        let mut path = vec![self.design(self.a1_mm2, self.a2_mm2)];
        for _ in 0..self.steps.min(MAX_STEPS) {
            let d = path[path.len() - 1];
            path.push(self.design(
                d.a1_mm2 * d.s1_mpa.max(d.s3_mpa.abs()) / self.allowable_mpa,
                d.a2_mm2 * d.s2_mpa / self.allowable_mpa,
            ));
        }
        let unit = self.unit_area_mm2();
        Ok(Study {
            path,
            lightest: self.design(unit * 0.5 * (1.0 + 1.0 / 3f64.sqrt()), unit / 6f64.sqrt()),
            limit: self.design(unit, 0.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LB: f64 = 0.453_592_37;
    const IN2: f64 = 645.16;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() < tol, "{a} != {b}");
    }

    #[test]
    fn matches_the_classic_case() {
        let t = Truss::default();
        let s = t.study().unwrap();
        close(s.lightest.a1_mm2 / IN2, 0.7887, 1e-4);
        close(s.lightest.a2_mm2 / IN2, 0.4082, 1e-4);
        close(s.lightest.mass_kg / LB, 2.639, 1e-3);
        close(s.lightest.s1_mpa, t.allowable_mpa, 1e-6);
        close(s.limit.mass_kg / LB, 2.828, 1e-3);
        close(
            s.path[1].a1_mm2 / IN2,
            std::f64::consts::FRAC_1_SQRT_2,
            1e-7,
        );
        close(s.path[1].a2_mm2 / IN2, 0.4142, 1e-4);
        close(s.path[30].mass_kg / LB, 2.785, 1e-3);
    }

    #[test]
    fn no_design_on_the_constraint_is_lighter() {
        let t = Truss::default();
        let best = t.study().unwrap().lightest;
        let unit = t.unit_area_mm2();
        for i in 1..=200 {
            let a = 0.5 + 0.5 * i as f64 / 200.0;
            // The middle bar that puts bar 1 exactly at its allowable.
            let d = t.design(a * unit, unit * (a / (2.0 * a - 1.0) - a) / SQRT_2);
            close(d.s1_mpa, t.allowable_mpa, 1e-6);
            assert!(d.mass_kg >= best.mass_kg - 1e-9);
        }
    }

    #[test]
    fn rejects_a_zero_bar() {
        let t = Truss {
            a2_mm2: 0.0,
            ..Truss::default()
        };
        assert!(t.study().is_err());
    }
}
