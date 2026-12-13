//! Propeller broadband self-noise: Brooks-Pope-Marcolini (BPM) turbulent-boundary-layer
//! trailing-edge noise applied blade strip by blade strip.
//!
//! Source: T. F. Brooks, D. S. Pope, M. A. Marcolini, "Airfoil Self-Noise and Prediction",
//! NASA RP-1218 (1989). Equation and table numbers below refer to that report. All coefficients
//! were transcribed from the report text (equations 2-16, 24-50, B1, B2) and cross-checked
//! against the FORTRAN listing in its Appendix D; the test `bpm_appendix_d_case` reproduces the
//! report's Table D2 (pressure side, suction side and angle-of-attack contributions).
//!
//! # Mechanisms
//! Included: TBL-TE noise from the pressure side (eq 25), suction side (eq 26) and the
//! angle-of-attack ("separation") contribution (eq 27), switching to the stalled form (eq 28-30,
//! A-curve at 3 Rc with the low-frequency directivity) at `alpha >= gamma0` or `alpha > 12.5 deg`.
//! Boundary-layer displacement thicknesses come from the BPM curve fits (eq 2-16) for the
//! heavily tripped, untripped or lightly tripped (0.6 scaling) condition, see [`Trip`].
//!
//! Not included (not requested, and not applicable or not data-supported for propellers):
//! laminar-boundary-layer vortex shedding, trailing-edge bluntness noise, tip-vortex formation
//! noise, inflow-turbulence (leading-edge) noise, and the interaction with the tonal field.
//! Doppler frequency shift and convective amplification of the flight speed `V` are not applied
//! (the observer is in the aircraft-fixed frame, as in `tonal::Observer`); at the blade-element
//! Mach number the BPM directivity includes the element's own motion (`1 + M cos(theta)` terms).
//!
//! # Assumptions for a rotor
//! * Each strip is a BPM "segment": chord `c`, span `dr` (from the BEMT [`Element`]), velocity
//!   `U = w` (resultant at the element), Mach `w / a0`, chord Reynolds `w c / nu` with
//!   `nu = mu / rho`, and aerodynamic angle of attack `|alpha|` in degrees. The BPM `alpha_*`
//!   (tunnel-corrected effective angle) is replaced by the BEMT section angle of attack; the fits
//!   are valid to 25 deg and the angle is clamped to `[0, 25]`. A negative angle of attack is
//!   treated with the same magnitude (suction and pressure sides swap, spectrum is symmetric).
//! * Default boundary layer is [`Trip::Tripped`] (heavy trip): full-scale propeller blades have
//!   turbulent boundary layers well upstream of the trailing edge, and the untripped fits
//!   (natural transition, laminar-dominated at low Reynolds number) were measured on a NACA 0012
//!   at Rc below about 1.5e6. Pick another with [`broadband_with`].
//! * Strips radiate incoherently: mean-square pressures add over strips and over the `B` blades
//!   (blades are statistically identical and uncorrelated).
//! * **Directivity (rotating blade):** the observer is fixed in the aircraft frame at distance
//!   `s` and angle `theta` from the forward axis. The BPM directivity functions `Dh`, `Dl`
//!   (eq B1, B2; high- and low-frequency limits) depend on the angles `(Theta_e, Phi_e)` of the
//!   observer direction in the strip's own frame (x along the chord line from leading to trailing
//!   edge, y along the span). They are evaluated **per strip and per azimuth** from the true
//!   vector from the strip to the observer, then the mean-square pressure is **averaged over one
//!   revolution** of blade azimuth (`n_psi` equally spaced emission azimuths). This captures the
//!   Doppler-like amplification of the advancing side and the changing source-observer distance.
//!   The chord line is tilted from the (inflow-aligned) blade velocity by the section angle of
//!   attack `alpha`; the section velocity direction uses the BEMT inflow angle `phi`.
//! * Spectra are 1/3-octave bands (nominal centres 50 Hz to 10 kHz), as in the BPM method
//!   (the BPM spectral shapes are 1/3-octave levels; no bandwidth conversion is applied).
//! * BPM was developed at element Mach numbers below about 0.2-0.25 on 2-D NACA 0012 sections;
//!   use at higher Mach numbers and for non-NACA-0012 sections is an extrapolation.
use super::tonal::{Observer, Tonal};
use super::weighting::{a_weight_db, sum_db};
use crate::bemt::{Condition, Performance};
use crate::blade::Propeller;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Nominal 1/3-octave centre frequencies, 50 Hz to 10 kHz.
pub const THIRD_OCTAVE_CENTRES: [f64; 24] = [
    50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0, 1000.0,
    1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0, 10000.0,
];

/// Level floor used by BPM for empty contributions (dB).
const FLOOR_DB: f64 = -100.0;

/// Boundary-layer condition for the thickness correlations (BPM `ITRIP`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trip {
    /// Natural transition (eq 5, 6, 14, 15).
    Untripped,
    /// Heavily tripped (eq 2, 3, 11, 12).
    Tripped,
    /// Lightly tripped: heavy-trip values with `delta0` and `delta*0` scaled by 0.6.
    Light,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Options {
    pub trip: Trip,
    /// Number of equally spaced azimuth angles averaged over one revolution.
    pub n_psi: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            trip: Trip::Tripped,
            n_psi: 24,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Band {
    pub f_hz: f64,
    pub spl: f64,
    pub spl_a: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Broadband {
    pub bands: Vec<Band>,
    pub oaspl: f64,
    pub oaspl_a: f64,
}

/// One BPM segment (strip) in its own retarded coordinate frame.
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub chord: f64,
    pub span: f64,
    /// Source-observer distance (m).
    pub r: f64,
    /// Observer angles from the chord (x) axis and span (y) axis, degrees (BPM `Theta_e`, `Phi_e`).
    pub theta_deg: f64,
    pub phi_deg: f64,
    /// Angle of attack (deg), freestream velocity (m/s), kinematic viscosity, sound speed.
    pub alpha_deg: f64,
    pub u: f64,
    pub nu: f64,
    pub c0: f64,
    pub trip: Trip,
}

/// TBL-TE sound pressure levels of one segment in one set of 1/3-octave bands.
#[derive(Clone, Debug)]
pub struct TbleSpectrum {
    pub pressure: Vec<f64>,
    pub suction: Vec<f64>,
    pub alpha: Vec<f64>,
}

fn a_min(a: f64) -> f64 {
    let x = a.abs();
    if x <= 0.204 {
        (67.552 - 886.788 * x * x).sqrt() - 8.219
    } else if x <= 0.244 {
        -32.665 * x + 3.981
    } else {
        -142.795 * x.powi(3) + 103.656 * x * x - 57.757 * x + 6.006
    }
}

fn a_max(a: f64) -> f64 {
    let x = a.abs();
    if x <= 0.13 {
        (67.552 - 886.788 * x * x).sqrt() - 8.219
    } else if x <= 0.321 {
        -15.901 * x + 1.098
    } else {
        -4.669 * x.powi(3) + 3.491 * x * x - 16.699 * x + 1.149
    }
}

fn b_min(b: f64) -> f64 {
    let x = b.abs();
    if x <= 0.13 {
        (16.888 - 886.788 * x * x).sqrt() - 4.109
    } else if x <= 0.145 {
        -83.607 * x + 8.138
    } else {
        -817.810 * x.powi(3) + 355.210 * x * x - 135.024 * x + 10.619
    }
}

/// The report prints the linear coefficient of eq 42 as -31.330; the Appendix D listing has
/// -31.313, which is the value that makes the curve continuous at b = 0.1 and 0.187. Used here.
fn b_max(b: f64) -> f64 {
    let x = b.abs();
    if x <= 0.10 {
        (16.888 - 886.788 * x * x).sqrt() - 4.109
    } else if x <= 0.187 {
        -31.313 * x + 1.854
    } else {
        -80.541 * x.powi(3) + 44.174 * x * x - 39.381 * x + 2.344
    }
}

/// `a0(Rc)` of eq 38.
fn a0_of_rc(rc: f64) -> f64 {
    if rc < 9.52e4 {
        0.57
    } else if rc < 8.57e5 {
        -9.57e-13 * (rc - 8.57e5).powi(2) + 1.13
    } else {
        1.13
    }
}

/// `b0(Rc)` of eq 44.
fn b0_of_rc(rc: f64) -> f64 {
    if rc < 9.52e4 {
        0.30
    } else if rc < 8.57e5 {
        -4.48e-13 * (rc - 8.57e5).powi(2) + 0.56
    } else {
        0.56
    }
}

/// Spectral shape A for chord Reynolds number `rc` (eq 35-40).
fn shape_a(a: f64, rc: f64) -> f64 {
    let a0 = a0_of_rc(rc);
    let ar = (-20.0 - a_min(a0)) / (a_max(a0) - a_min(a0));
    a_min(a) + ar * (a_max(a) - a_min(a))
}

/// Spectral shape B (eq 41-46).
fn shape_b(b: f64, rc: f64) -> f64 {
    let b0 = b0_of_rc(rc);
    let br = (-20.0 - b_min(b0)) / (b_max(b0) - b_min(b0));
    b_min(b) + br * (b_max(b) - b_min(b))
}

/// `K1` (eq 47).
fn k1(rc: f64) -> f64 {
    if rc < 2.47e5 {
        -4.31 * rc.log10() + 156.3
    } else if rc <= 8.0e5 {
        -9.0 * rc.log10() + 181.6
    } else {
        128.5
    }
}

/// BPM displacement thicknesses `(delta*_p, delta*_s)` in metres (eq 2-16), angle in degrees
/// (0..25).
fn displacement_thickness(c: f64, rc: f64, alpha: f64, trip: Trip) -> (f64, f64) {
    let lrc = rc.log10();
    let d0 = match trip {
        Trip::Untripped => 10f64.powf(3.0187 - 1.5397 * lrc + 0.1059 * lrc * lrc) * c,
        Trip::Tripped | Trip::Light => {
            let v = if rc <= 0.3e6 {
                0.0601 * rc.powf(-0.114) * c
            } else {
                10f64.powf(3.411 - 1.5397 * lrc + 0.1059 * lrc * lrc) * c
            };
            if trip == Trip::Light {
                0.6 * v
            } else {
                v
            }
        }
    };
    let dp = 10f64.powf(-0.0432 * alpha + 0.00113 * alpha * alpha) * d0;
    let ds = match trip {
        Trip::Tripped | Trip::Light => {
            if alpha <= 5.0 {
                10f64.powf(0.0679 * alpha) * d0
            } else if alpha <= 12.5 {
                0.381 * 10f64.powf(0.1516 * alpha) * d0
            } else {
                14.296 * 10f64.powf(0.0258 * alpha) * d0
            }
        }
        Trip::Untripped => {
            if alpha <= 7.5 {
                10f64.powf(0.0679 * alpha) * d0
            } else if alpha <= 12.5 {
                0.0162 * 10f64.powf(0.3066 * alpha) * d0
            } else {
                52.42 * 10f64.powf(0.0258 * alpha) * d0
            }
        }
    };
    (dp, ds)
}

/// BPM TBL-TE self-noise of one segment at the given frequencies (Hz).
/// Levels are 1/3-octave SPL (dB re 20 uPa) with a floor of -100 dB.
pub fn tble_segment(seg: &Segment, freqs: &[f64]) -> TbleSpectrum {
    let alpha = seg.alpha_deg.abs().min(25.0);
    let u = seg.u;
    let m = u / seg.c0;
    let rc = u * seg.chord / seg.nu;
    let (dsp, dss) = displacement_thickness(seg.chord, rc, alpha, seg.trip);
    let th = seg.theta_deg.to_radians();
    let ph = seg.phi_deg.to_radians();
    let mc = 0.8 * m;
    let d_h = 2.0 * (th / 2.0).sin().powi(2) * ph.sin().powi(2)
        / ((1.0 + m * th.cos()) * (1.0 + (m - mc) * th.cos()).powi(2));
    let d_l = (th.sin() * ph.sin()).powi(2) / (1.0 + m * th.cos()).powi(4);
    let rdsp = dsp * u / seg.nu;

    let st1 = 0.02 * m.powf(-0.6);
    let st2 = if alpha <= 1.333 {
        st1
    } else if alpha <= 12.5 {
        st1 * 10f64.powf(0.0054 * (alpha - 1.333).powi(2))
    } else {
        4.72 * st1
    };
    let st1p = 0.5 * (st1 + st2);

    let k1v = k1(rc);
    let dk1 = if rdsp <= 5000.0 {
        -alpha * (5.29 - 1.43 * rdsp.log10())
    } else {
        0.0
    };
    let gamma = 27.094 * m + 3.31;
    let beta = 72.650 * m + 10.74;
    let gamma0 = 23.430 * m + 4.651;
    let beta0 = -34.190 * m - 13.820;
    let k2 = k1v
        + if alpha <= gamma0 - gamma {
            -1000.0
        } else if alpha <= gamma0 + gamma {
            (beta * beta - (beta / gamma).powi(2) * (alpha - gamma0).powi(2)).sqrt() + beta0
        } else {
            -12.0
        };
    let stalled = alpha >= gamma0 || alpha > 12.5;

    let lev = |x: f64| x.max(FLOOR_DB);
    let n = freqs.len();
    let (mut pp, mut ps, mut pa) = (vec![FLOOR_DB; n], vec![FLOOR_DB; n], vec![FLOOR_DB; n]);
    for (i, &f) in freqs.iter().enumerate() {
        let stp = f * dsp / u;
        let sts = f * dss / u;
        if !stalled {
            let lead_p = 10.0 * (dsp * m.powi(5) * d_h * seg.span / (seg.r * seg.r)).log10();
            let lead_s = 10.0 * (dss * m.powi(5) * d_h * seg.span / (seg.r * seg.r)).log10();
            pp[i] = lev(shape_a((stp / st1).log10(), rc) + k1v - 3.0 + lead_p + dk1);
            ps[i] = lev(shape_a((sts / st1p).log10(), rc) + k1v - 3.0 + lead_s);
            pa[i] = lev(shape_b((sts / st2).log10().abs(), rc) + k2 + lead_s);
        } else {
            let lead = 10.0 * (dss * m.powi(5) * d_l * seg.span / (seg.r * seg.r)).log10();
            pa[i] = lev(shape_a((sts / st2).log10().abs(), 3.0 * rc) + k2 + lead);
        }
    }
    TbleSpectrum {
        pressure: pp,
        suction: ps,
        alpha: pa,
    }
}

/// Broadband noise with default [`Options`] (heavily tripped boundary layer, 24 azimuths).
pub fn broadband(
    prop: &Propeller,
    perf: &Performance,
    cond: &Condition,
    obs: Observer,
) -> Broadband {
    broadband_with(prop, perf, cond, obs, &Options::default())
}

type V3 = [f64; 3];
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Broadband noise at one observer; see the module docs for the model and directivity.
pub fn broadband_with(
    prop: &Propeller,
    perf: &Performance,
    cond: &Condition,
    obs: Observer,
    opts: &Options,
) -> Broadband {
    let b = prop.blade.n_blades as f64;
    let nu = cond.mu / cond.rho;
    let th = obs.theta_deg.to_radians();
    let xo: V3 = [obs.s * th.sin(), 0.0, obs.s * th.cos()];
    let n_psi = opts.n_psi.max(1);
    let freqs = THIRD_OCTAVE_CENTRES;
    let mut p2 = vec![0.0f64; freqs.len()];
    for j in 0..n_psi {
        let psi = 2.0 * PI * (j as f64 + 0.5) / n_psi as f64;
        let (sp, cp) = psi.sin_cos();
        let rhat: V3 = [cp, sp, 0.0];
        let that: V3 = [-sp, cp, 0.0];
        for e in &perf.elements {
            if !(e.w > 1.0 && e.chord > 0.0 && e.dr > 0.0) {
                continue;
            }
            let (sphi, cphi) = e.phi.sin_cos();
            // Blade velocity relative to the air and the lift direction (normal to it, in the
            // plane of axis and tangent).
            let vhat: V3 = [that[0] * cphi, that[1] * cphi, sphi];
            let lhat: V3 = [-that[0] * sphi, -that[1] * sphi, cphi];
            let (sa, ca) = e.alpha.sin_cos();
            // Chord direction leading edge -> trailing edge.
            let ex: V3 = [
                -ca * vhat[0] - sa * lhat[0],
                -ca * vhat[1] - sa * lhat[1],
                -ca * vhat[2] - sa * lhat[2],
            ];
            let pos: V3 = [e.r * cp, e.r * sp, 0.0];
            let d: V3 = [xo[0] - pos[0], xo[1] - pos[1], xo[2] - pos[2]];
            let r = dot(d, d).sqrt();
            let n: V3 = [d[0] / r, d[1] / r, d[2] / r];
            let cx = dot(n, ex).clamp(-1.0, 1.0);
            let ny = dot(n, rhat);
            let sin2_t = (1.0 - cx * cx).max(1e-12);
            let sin2_phi = ((1.0 - cx * cx - ny * ny) / sin2_t).clamp(0.0, 1.0);
            let seg = Segment {
                chord: e.chord,
                span: e.dr,
                r,
                theta_deg: cx.acos().to_degrees(),
                phi_deg: sin2_phi.sqrt().asin().to_degrees(),
                alpha_deg: e.alpha.to_degrees(),
                u: e.w,
                nu,
                c0: cond.sound_speed,
                trip: opts.trip,
            };
            let s = tble_segment(&seg, &freqs);
            for (i, acc) in p2.iter_mut().enumerate() {
                let tot = [s.pressure[i], s.suction[i], s.alpha[i]]
                    .iter()
                    .map(|l| 10f64.powf(l / 10.0))
                    .sum::<f64>();
                *acc += tot;
            }
        }
    }
    let mut bands = Vec::with_capacity(freqs.len());
    let (mut ls, mut la) = (Vec::new(), Vec::new());
    for (i, &f) in freqs.iter().enumerate() {
        let spl = 10.0 * (b * p2[i] / n_psi as f64).max(1e-30).log10();
        let spl_a = spl + a_weight_db(f);
        ls.push(spl);
        la.push(spl_a);
        bands.push(Band {
            f_hz: f,
            spl,
            spl_a,
        });
    }
    Broadband {
        bands,
        oaspl: sum_db(&ls),
        oaspl_a: sum_db(&la),
    }
}

/// Energetic sum of tonal and broadband levels: `(OASPL, OASPL(A))` in dB and dB(A).
pub fn total_with_tonal(tonal: &Tonal, bb: &Broadband) -> (f64, f64) {
    (
        sum_db(&[tonal.oaspl, bb.oaspl]),
        sum_db(&[tonal.oaspl_a, bb.oaspl_a]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d2_segment() -> Segment {
        // Report Table D2 case: c = 0.3048, L = 0.4572, r = 1.22, Theta = Phi = 90, U = 71.3,
        // alpha = 1.516, untripped, default nu = 1.4529e-5 and c0 = 340.46.
        Segment {
            chord: 0.3048,
            span: 0.4572,
            r: 1.22,
            theta_deg: 90.0,
            phi_deg: 90.0,
            alpha_deg: 1.516,
            u: 71.3,
            nu: 1.4529e-5,
            c0: 340.46,
            trip: Trip::Untripped,
        }
    }

    #[test]
    fn bpm_appendix_d_case() {
        let f = [400.0, 1000.0, 2000.0, 4000.0, 10000.0];
        let s = tble_segment(&d2_segment(), &f);
        // (pressure, suction, alpha) from Table D2.
        let table = [
            (39.577, 44.949, 6.266),
            (47.581, 52.106, 38.756),
            (52.533, 56.907, 49.334),
            (56.044, 56.082, 47.711),
            (50.638, 49.614, 30.419),
        ];
        for (i, t) in table.iter().enumerate() {
            assert!(
                (s.pressure[i] - t.0).abs() < 0.3,
                "p {} {}",
                f[i],
                s.pressure[i]
            );
            assert!(
                (s.suction[i] - t.1).abs() < 0.3,
                "s {} {}",
                f[i],
                s.suction[i]
            );
            assert!((s.alpha[i] - t.2).abs() < 0.3, "a {} {}", f[i], s.alpha[i]);
        }
    }

    fn fine_grid() -> Vec<f64> {
        (0..400)
            .map(|i| 10.0 * 10f64.powf(i as f64 / 60.0))
            .collect()
    }

    fn overall(s: &[f64]) -> f64 {
        sum_db(s)
    }

    #[test]
    fn scales_with_velocity_fifth_power_and_span() {
        let g = fine_grid();
        let mut a = d2_segment();
        a.trip = Trip::Tripped;
        a.alpha_deg = 0.0;
        let mut b = a;
        b.u = 2.0 * a.u;
        let la = overall(&tble_segment(&a, &g).pressure);
        let lb = overall(&tble_segment(&b, &g).pressure);
        // Spectrum shifts in frequency with U; integrated level goes as M^5 (15.05 dB per
        // doubling) times the weak Reynolds dependence of delta*.
        let d = lb - la;
        assert!(d > 14.0 && d < 15.2, "delta {d}");
        let mut c = a;
        c.span = 2.0 * a.span;
        let lc = overall(&tble_segment(&c, &g).pressure);
        assert!((lc - la - 3.0103).abs() < 1e-6);
    }

    #[test]
    fn peak_frequency_follows_strouhal_number() {
        let g = fine_grid();
        let mut a = d2_segment();
        a.trip = Trip::Tripped;
        a.alpha_deg = 0.0;
        let m = a.u / a.c0;
        let rc = a.u * a.chord / a.nu;
        let (dsp, _) = displacement_thickness(a.chord, rc, 0.0, a.trip);
        let f_expect = 0.02 * m.powf(-0.6) * a.u / dsp;
        let s = tble_segment(&a, &g);
        let (imax, _) =
            s.pressure.iter().enumerate().fold(
                (0, f64::MIN),
                |acc, (i, &v)| if v > acc.1 { (i, v) } else { acc },
            );
        let ratio = g[imax] / f_expect;
        assert!(
            (ratio - 1.0).abs() < 0.03,
            "peak {} expect {}",
            g[imax],
            f_expect
        );
        // f_peak = St1 U / delta* ~ U^(1 - 0.6 + 0.114) for Rc < 3e5: doubling U gives ~1.43.
        let mut b = a;
        b.u = 2.0 * a.u;
        let sb = tble_segment(&b, &g);
        let (ib, _) = sb
            .pressure
            .iter()
            .enumerate()
            .fold(
                (0, f64::MIN),
                |acc, (i, &v)| if v > acc.1 { (i, v) } else { acc },
            );
        let r = g[ib] / g[imax];
        assert!(r > 1.3 && r < 1.6, "peak ratio {r}");
    }

    #[test]
    fn a_and_b_curves_are_continuous() {
        for (f, x) in [
            (a_min as fn(f64) -> f64, [0.204, 0.244]),
            (a_max, [0.13, 0.321]),
            (b_min, [0.13, 0.145]),
            (b_max, [0.10, 0.187]),
        ] {
            for xv in x {
                assert!((f(xv - 1e-9) - f(xv + 1e-9)).abs() < 0.02, "{xv}");
            }
        }
    }
}
