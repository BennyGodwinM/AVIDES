//! First-pass section aerodynamics: inviscid panel lift and moment plus empirical viscous
//! corrections.
//!
//! **Screening model.** See [`ACCURACY`]. It is meant to rank shapes and to drive the constrained
//! design step, not to replace XFOIL or CFD. Constants marked PLACEHOLDER are calibrated by hand
//! against the NACA 0012 data cited in `docs/airfoil.md` and are not from a book.
//!
//! * `cl_alpha`, `alpha_L0`, `cm_ac`: panel method ([`crate::panel`]) times a viscous lift-slope
//!   factor [`VISCOUS_LIFT_FACTOR`] (PLACEHOLDER, calibrated to NACA 0012 at Re 6e6).
//! * `cd0`: flat-plate skin friction with a laminar run to `x_tr`, times the section form factor.
//!   Laminar `Cf = 1.328/sqrt(Re)`, turbulent `Cf = 0.455/(log10 Re)^2.58` (Raymer, *Aircraft
//!   Design: A Conceptual Approach*, Eq. 12.26 and 12.27 at M = 0), form factor
//!   `FF = 1 + 0.6/(x/c)_m (t/c) + 100 (t/c)^4` (Raymer Eq. 12.30 without the Mach term; `(x/c)_m` is clamped to 0.2..0.45 so the optimizer cannot buy a lower form factor by pushing the thickness aft), two
//!   surfaces.
//! * `cd(cl) = cd0 + K (cl - cl_ideal)^2`, with `cl_ideal` approximated by the zero-alpha lift
//!   and `K = `[`CD_CL_K`] (PLACEHOLDER).
//! * `cl_max`: thickness correlation plus a camber increment and a weak Reynolds scaling
//!   (PLACEHOLDER; the least accurate output).
use crate::geometry::Airfoil;
use crate::panel::PanelSolution;
use crate::Result;

/// Stated accuracy of this model, to be shown wherever its numbers are.
pub const ACCURACY: &str = "First-pass screening model (incompressible panel method + correlations). Not validated: compared only with NACA 2412 and 23012 values read by eye from NACA Report 824 plots (alpha_L0 within 0.5 deg, cm_ac within 0.015, cd0 within 20%, cl_max within 15%). The correlation constants were tuned on similar sections, so this is a calibration check, not independent validation. Not valid for separated flow, Mach above 0.3, laminar-bucket design, or Re below 5e5.";

pub const VISCOUS_LIFT_FACTOR: f64 = 0.91;
pub const CD_CL_K: f64 = 0.008;

#[derive(Clone, Copy, Debug)]
pub struct Conditions {
    pub reynolds: f64,
    /// Fraction of the chord with laminar flow on both surfaces (0 = fully turbulent, a rough
    /// surface; 0.35 is a reasonable smooth-surface value at Re of a few million).
    pub x_transition: f64,
}

impl Default for Conditions {
    fn default() -> Self {
        Self {
            reynolds: 3.0e6,
            x_transition: 0.35,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Analysis {
    pub t_c: f64,
    pub x_t: f64,
    pub camber: f64,
    pub alpha_l0_deg: f64,
    /// Per degree, viscous-corrected.
    pub cl_alpha: f64,
    /// Per degree, inviscid panel result.
    pub cl_alpha_inviscid: f64,
    pub cl0: f64,
    pub cm_ac: f64,
    pub cd0: f64,
    pub cl_max: f64,
    /// Estimated stall angle, degrees.
    pub alpha_stall_deg: f64,
}

pub fn skin_friction(re: f64, x_tr: f64) -> f64 {
    let turb = 0.455 / re.log10().powf(2.58);
    let lam = 1.328 / re.sqrt();
    x_tr * lam + (1.0 - x_tr) * turb
}

pub fn form_factor(t_c: f64, x_t: f64) -> f64 {
    1.0 + 0.6 / x_t.clamp(0.2, 0.45) * t_c + 100.0 * t_c.powi(4)
}

pub fn cd0_estimate(t_c: f64, x_t: f64, c: &Conditions) -> f64 {
    2.0 * skin_friction(c.reynolds, c.x_transition) * form_factor(t_c, x_t)
}

/// PLACEHOLDER thickness / camber / Reynolds correlation for the maximum lift coefficient.
pub fn cl_max_estimate(t_c: f64, cl_ideal: f64, re: f64) -> f64 {
    let sym = 1.65 - 55.6 * (t_c - 0.15).powi(2);
    (sym + 0.4 * cl_ideal.max(0.0)) * (re / 6.0e6).powf(0.09)
}

/// Analyse an airfoil with a prepared panel solution.
pub fn analyse_with(af: &Airfoil, ps: &PanelSolution, c: &Conditions) -> Analysis {
    let m = af.metrics();
    let (p0, p4) = (ps.at(0.0), ps.at(4.0));
    let a_inv = (p4.cl - p0.cl) / 4.0;
    let alpha_l0 = -p0.cl / a_inv;
    let cm_ac = ps.at(alpha_l0).cm_c4;
    let cl_alpha = VISCOUS_LIFT_FACTOR * a_inv;
    let cl0 = VISCOUS_LIFT_FACTOR * p0.cl;
    let cd0 = cd0_estimate(m.t_c, m.x_t, c);
    let cl_max = cl_max_estimate(m.t_c, cl0, c.reynolds);
    Analysis {
        t_c: m.t_c,
        x_t: m.x_t,
        camber: m.camber,
        alpha_l0_deg: alpha_l0,
        cl_alpha,
        cl_alpha_inviscid: a_inv,
        cl0,
        cm_ac,
        cd0,
        cl_max,
        alpha_stall_deg: alpha_l0 + cl_max / cl_alpha,
    }
}

/// Section drag at a lift coefficient from the screening model: `cd0 + K (cl - cl0)^2`.
pub fn cd_at_cl(a: &Analysis, cl: f64) -> f64 {
    a.cd0 + CD_CL_K * (cl - a.cl0).powi(2)
}

pub fn analyse(af: &Airfoil, c: &Conditions) -> Result<Analysis> {
    let ps = PanelSolution::solve(af)?;
    Ok(analyse_with(af, &ps, c))
}

/// One row of the polar: viscous-corrected lift (linear to `cl_max`, then flat: no post-stall model).
#[derive(Clone, Copy, Debug)]
pub struct PolarRow {
    pub alpha_deg: f64,
    pub cl: f64,
    pub cd: f64,
    pub cm_c4: f64,
}

pub fn polar(af: &Airfoil, c: &Conditions, alphas: &[f64]) -> Result<(Analysis, Vec<PolarRow>)> {
    let ps = PanelSolution::solve(af)?;
    let a = analyse_with(af, &ps, c);
    let rows = alphas
        .iter()
        .map(|&al| {
            let p = ps.at(al);
            let cl = (VISCOUS_LIFT_FACTOR * p.cl).clamp(-a.cl_max, a.cl_max);
            PolarRow {
                alpha_deg: al,
                cl,
                cd: cd_at_cl(&a, cl),
                cm_c4: p.cm_c4,
            }
        })
        .collect();
    Ok((a, rows))
}
